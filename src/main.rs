mod avatar;
mod cache;
mod config;
mod contributions;
mod doctor;
mod fetch;
mod github;
mod greeting;
mod process;
mod renderer;
mod system;
mod terminal;
mod theme;

use clap::{Parser, ValueEnum};
use std::io::Write;
use std::time::Instant;
use terminal::{AvatarMode, ColorSupport, ProtocolChoice};

#[derive(Parser)]
#[command(
    name = "ghfetch",
    version,
    about = "A Fastfetch-style dashboard for your GitHub profile and system, in Gruvbox"
)]
struct Cli {
    /// GitHub username (detected from git/gh when omitted)
    #[arg(short, long)]
    username: Option<String>,

    /// Path to the configuration file
    #[arg(short = 'c', long)]
    config: Option<String>,

    /// Hide the avatar
    #[arg(long)]
    no_avatar: bool,

    /// Hide system information
    #[arg(long)]
    no_system: bool,

    /// Hide the identity header (username, name, bio)
    #[arg(long)]
    no_header: bool,

    /// Hide the contribution calendar
    #[arg(long)]
    no_contributions: bool,

    /// Hide GitHub statistics
    #[arg(long)]
    no_profile: bool,

    /// Hide top repositories
    #[arg(long)]
    no_repos: bool,

    /// Avatar width in cells
    #[arg(short = 'w', long)]
    avatar_width: Option<usize>,

    /// Maximum weeks in the contribution calendar
    #[arg(short, long)]
    max_weeks: Option<usize>,

    /// Prefix labels with Nerd Font icons
    #[arg(long)]
    nerd_font_icons: bool,

    /// Force an ASCII avatar (same as --image-protocol ascii)
    #[arg(long)]
    ascii_avatar: bool,

    /// Force a 256-color text avatar
    #[arg(long)]
    color_256: bool,

    /// Force a truecolor text avatar
    #[arg(long)]
    truecolor: bool,

    /// Avatar renderer: auto, kitty, sixel, iterm2, blocks or ascii
    #[arg(long, value_name = "PROTOCOL", value_parser = parse_protocol)]
    image_protocol: Option<String>,

    /// Hide optional visuals (usage bars, palette strip)
    #[arg(long)]
    no_visuals: bool,

    /// When to use colors
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto)]
    color: ColorWhen,

    /// Print how long ghfetch took (to stderr)
    #[arg(long)]
    timing: bool,

    /// Print terminal compatibility diagnostics and exit
    #[arg(long)]
    doctor: bool,

    /// Use only cached GitHub data (no network access)
    #[arg(long, conflicts_with = "refresh")]
    offline: bool,

    /// Ignore cache freshness and re-download GitHub data
    #[arg(long)]
    refresh: bool,

    /// Delete cached GitHub data and avatars, then exit
    #[arg(long)]
    clear_cache: bool,

    /// Refresh the cache silently without printing anything (used for
    /// background updates)
    #[arg(long, hide = true)]
    update_cache: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorWhen {
    Auto,
    Always,
    Never,
}

fn parse_protocol(s: &str) -> Result<String, String> {
    ProtocolChoice::parse(s)
        .map(|_| s.to_ascii_lowercase())
        .ok_or_else(|| "expected one of: auto, kitty, sixel, iterm2, blocks, ascii".to_string())
}

/// Color depth forced through `display.avatar_mode`, if any.
fn color_override(mode: &str) -> Option<ColorSupport> {
    match mode {
        "ascii" => Some(ColorSupport::Ascii),
        "16" => Some(ColorSupport::Color16),
        "256" => Some(ColorSupport::Color256),
        "truecolor" => Some(ColorSupport::TrueColor),
        _ => None,
    }
}

fn apply_flags(cli: &Cli, config: &mut config::Config) {
    let d = &mut config.display;
    if let Some(ref u) = cli.username {
        config.username = u.clone();
    }
    if cli.no_avatar {
        d.show_avatar = false;
    }
    if cli.no_system {
        d.show_system_info = false;
    }
    if cli.no_header {
        d.show_header = false;
    }
    if cli.no_contributions {
        d.show_contributions = false;
    }
    if cli.no_profile {
        d.show_profile_info = false;
    }
    if cli.no_repos {
        d.show_top_repos = false;
    }
    if let Some(w) = cli.avatar_width {
        d.avatar_width = Some(w);
    }
    if let Some(w) = cli.max_weeks {
        d.max_contrib_weeks = w;
    }
    if cli.nerd_font_icons {
        d.nerd_font_icons = true;
    }
    if cli.ascii_avatar {
        d.avatar_mode = "ascii".to_string();
        d.image_protocol = "ascii".to_string();
    }
    if cli.color_256 {
        d.avatar_mode = "256".to_string();
    }
    if cli.truecolor {
        d.avatar_mode = "truecolor".to_string();
    }
    if let Some(ref p) = cli.image_protocol {
        d.image_protocol = p.clone();
    }
    if cli.no_visuals {
        d.visuals = false;
    }
}

/// Re-downloads every GitHub resource quietly. A lock file keeps several
/// terminals from refreshing at the same time.
fn update_cache(config: &config::Config, cache: cache::Cache) {
    const LOCK: &str = "refresh";
    if !cache.try_lock(LOCK, std::time::Duration::from_secs(120)) {
        return;
    }
    let client = github::GitHubClient::new(
        config.github_token.clone(),
        cache.clone(),
        github::FetchPolicy::Refresh,
        true,
    );
    fetch::fetch_all(&client, config, &wanted(config));
    cache.unlock(LOCK);
}

fn wanted(config: &config::Config) -> fetch::Wanted {
    let d = &config.display;
    fetch::Wanted {
        avatar: d.show_avatar,
        repos: d.show_top_repos || d.show_profile_info,
        contributions: d.show_contributions || d.show_profile_info,
    }
}

/// Finds the GitHub login without network access: `git config github.user`
/// first, then the GitHub CLI's own hosts file.
fn detect_github_user() -> Option<String> {
    if let Ok(out) = std::process::Command::new("git")
        .args(["config", "--global", "github.user"])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let hosts = std::env::var_os("GH_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::config_dir().map(|d| d.join("gh")))?
        .join("hosts.yml");
    parse_gh_hosts_user(&std::fs::read_to_string(hosts).ok()?)
}

/// Extracts `github.com: user: NAME` from gh's hosts.yml without a YAML parser.
fn parse_gh_hosts_user(yaml: &str) -> Option<String> {
    let mut in_github = false;
    for line in yaml.lines() {
        if !line.starts_with(' ') && !line.starts_with('\t') {
            in_github = line.trim_end() == "github.com:";
            continue;
        }
        if in_github {
            let t = line.trim();
            if let Some(user) = t.strip_prefix("user:") {
                let user = user.trim().trim_matches('"');
                if !user.is_empty() {
                    return Some(user.to_string());
                }
            }
        }
    }
    None
}

/// Writes the whole frame in one call; a closed pipe (`ghfetch | head`) is
/// not an error worth reporting.
fn write_out(s: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(s.as_bytes()).and_then(|_| out.flush());
}

fn main() {
    let start = Instant::now();
    let cli = Cli::parse();

    if let Some(ref p) = cli.config {
        std::env::set_var("GHFETCH_CONFIG", p);
    }
    let mut config = config::load();

    if cli.clear_cache {
        let cache = cache::Cache::new(&config.cache.cache_dir);
        match cache.clear() {
            Ok(n) => println!(
                "ghfetch: removed {} cache file(s) from {}",
                n,
                cache.dir().display()
            ),
            Err(e) => {
                eprintln!("ghfetch: could not clear {}: {}", cache.dir().display(), e);
                std::process::exit(1);
            }
        }
        return;
    }

    apply_flags(&cli, &mut config);

    let caps = terminal::detect();
    let choice = ProtocolChoice::parse(&config.display.image_protocol).unwrap_or_else(|| {
        eprintln!(
            "ghfetch: unknown image_protocol {:?}, using auto",
            config.display.image_protocol
        );
        ProtocolChoice::Auto
    });
    let avatar_mode =
        terminal::select_avatar_mode(choice, color_override(&config.display.avatar_mode), &caps);
    if cli.doctor {
        doctor::print(&caps, choice, avatar_mode, &config);
        return;
    }

    if config.username.is_empty() {
        match detect_github_user() {
            Some(user) => config.username = user,
            None => {
                eprintln!("ghfetch: could not detect your GitHub username.");
                eprintln!("  Pass it once:      ghfetch -u YOUR_USER");
                eprintln!("  Or set it in:      ~/.config/ghfetch/config.toml");
                eprintln!("  Or run:            git config --global github.user YOUR_USER");
                std::process::exit(1);
            }
        }
    }

    let cache = cache::Cache::new(&config.cache.cache_dir);
    if cli.update_cache {
        update_cache(&config, cache);
        return;
    }

    let policy = if cli.offline {
        github::FetchPolicy::CacheOnly
    } else if cli.refresh {
        github::FetchPolicy::Refresh
    } else {
        github::FetchPolicy::Normal
    };
    let client = github::GitHubClient::new(config.github_token.clone(), cache, policy, false);
    let wanted = wanted(&config);
    let (remote, system) = std::thread::scope(|s| {
        let sys = config
            .display
            .show_system_info
            .then(|| s.spawn(system::gather));
        let remote = fetch::fetch_all(&client, &config, &wanted);
        (remote, sys.and_then(|h| h.join().ok()))
    });
    if cli.offline && remote.needs_refresh {
        eprintln!("ghfetch: some cached data is missing or stale; run `ghfetch --refresh`");
    }

    let painter = match cli.color {
        ColorWhen::Never => theme::Painter::plain(),
        ColorWhen::Always if caps.color == ColorSupport::Ascii => {
            theme::Painter::new(ColorSupport::TrueColor)
        }
        ColorWhen::Always => theme::Painter::new(caps.color),
        ColorWhen::Auto if caps.is_tty => theme::Painter::new(caps.color),
        ColorWhen::Auto => theme::Painter::plain(),
    };

    let decoded = remote.avatar.as_deref().and_then(avatar::decode);
    let mut make_avatar = |cols: usize, rows: usize| -> Option<renderer::AvatarBlock> {
        let img = decoded.as_ref()?;
        let color = match avatar_mode {
            AvatarMode::Ascii => ColorSupport::Ascii,
            AvatarMode::Blocks(c) => c,
            AvatarMode::Image(_) => caps.color,
        };
        Some(renderer::AvatarBlock::Text(avatar::render_text(
            img, cols, rows, color,
        )))
    };

    let input = renderer::Input {
        config: &config,
        username: &config.username,
        system: system.as_ref(),
        profile: remote.profile.as_ref(),
        repos: remote.repos.as_deref(),
        contributions: remote.contributions.as_ref(),
        has_avatar: decoded.is_some(),
        remote_note: remote
            .profile
            .is_none()
            .then_some("GitHub data unavailable; showing local information only."),
    };
    let frame = renderer::Frame {
        cols: caps.cols,
        rows: caps.rows,
        painter,
        cell_aspect: caps.cell_aspect(),
        fit_height: false,
        today: chrono::Local::now().date_naive(),
    };
    let output = renderer::render(&input, &frame, &mut make_avatar);
    write_out(&output);

    if cli.timing {
        eprintln!(
            "ghfetch: rendered in {:.1} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_user_from_gh_hosts() {
        let yaml = "github.com:\n    git_protocol: ssh\n    users:\n        Someone:\n    user: Someone\nghe.corp:\n    user: other\n";
        assert_eq!(parse_gh_hosts_user(yaml).as_deref(), Some("Someone"));
        assert_eq!(parse_gh_hosts_user("ghe.corp:\n    user: x\n"), None);
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
