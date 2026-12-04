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

use clap::Parser;
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "ghfetch",
    version,
    about = "A Neofetch-inspired CLI for GitHub profiles"
)]
struct Cli {
    #[arg(short, long)]
    username: Option<String>,

    #[arg(short = 'c', long)]
    config: Option<String>,

    #[arg(long)]
    no_avatar: bool,

    #[arg(long)]
    no_system: bool,

    #[arg(long)]
    no_header: bool,

    #[arg(long)]
    no_contributions: bool,

    #[arg(long)]
    no_profile: bool,

    #[arg(long)]
    no_repos: bool,

    #[arg(short = 'w', long)]
    avatar_width: Option<usize>,

    #[arg(short, long)]
    max_weeks: Option<usize>,

    #[arg(long)]
    nerd_font_icons: bool,

    #[arg(long)]
    ascii_avatar: bool,

    #[arg(long)]
    color_256: bool,

    #[arg(long)]
    truecolor: bool,

    /// Avatar renderer: auto, kitty, sixel, iterm2, blocks or ascii
    #[arg(long, value_name = "PROTOCOL", value_parser = parse_protocol)]
    image_protocol: Option<String>,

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

fn parse_protocol(s: &str) -> Result<String, String> {
    terminal::ProtocolChoice::parse(s)
        .map(|_| s.to_ascii_lowercase())
        .ok_or_else(|| "expected one of: auto, kitty, sixel, iterm2, blocks, ascii".to_string())
}

/// Color depth forced through `display.avatar_mode`, if any.
fn color_override(mode: &str) -> Option<terminal::ColorSupport> {
    match mode {
        "ascii" => Some(terminal::ColorSupport::Ascii),
        "16" => Some(terminal::ColorSupport::Color16),
        "256" => Some(terminal::ColorSupport::Color256),
        "truecolor" => Some(terminal::ColorSupport::TrueColor),
        _ => None,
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
    let wanted = fetch::Wanted {
        avatar: config.display.show_avatar,
        repos: config.display.show_top_repos,
        contributions: config.display.show_contributions,
    };
    fetch::fetch_all(&client, config, &wanted);
    cache.unlock(LOCK);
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

    if let Some(ref u) = cli.username {
        config.username = u.clone();
    }

    if cli.no_avatar {
        config.display.show_avatar = false;
    }
    if cli.no_system {
        config.display.show_system_info = false;
    }
    if cli.no_header {
        config.display.show_header = false;
    }
    if cli.no_contributions {
        config.display.show_contributions = false;
    }
    if cli.no_profile {
        config.display.show_profile_info = false;
    }
    if cli.no_repos {
        config.display.show_top_repos = false;
    }
    if let Some(w) = cli.avatar_width {
        config.display.avatar_width = Some(w);
    }
    if let Some(w) = cli.max_weeks {
        config.display.max_contrib_weeks = w;
    }
    if cli.nerd_font_icons {
        config.display.nerd_font_icons = true;
    }
    if cli.ascii_avatar {
        config.display.avatar_mode = "ascii".to_string();
    }
    if cli.color_256 {
        config.display.avatar_mode = "256".to_string();
    }
    if cli.truecolor {
        config.display.avatar_mode = "truecolor".to_string();
    }
    if let Some(p) = cli.image_protocol {
        config.display.image_protocol = p;
    }

    let caps = terminal::detect();
    let choice =
        terminal::ProtocolChoice::parse(&config.display.image_protocol).unwrap_or_else(|| {
            eprintln!(
                "ghfetch: unknown image_protocol {:?}, using auto",
                config.display.image_protocol
            );
            terminal::ProtocolChoice::Auto
        });
    let avatar_mode =
        terminal::select_avatar_mode(choice, color_override(&config.display.avatar_mode), &caps);
    if cli.doctor {
        doctor::print(&caps, choice, avatar_mode, &config);
        return;
    }

    if config.username.is_empty() {
        if let Some(detected) = detect_github_user() {
            config.username = detected;
        } else {
            eprintln!("ghfetch: no se pudo detectar tu usuario de GitHub.");
            eprintln!("  Configuralo con:  ghfetch -u TU_USUARIO");
            eprintln!("  O en el archivo:  ~/.config/ghfetch/config.toml");
            eprintln!("  O ejecuta:        git config --global github.user TU_USUARIO");
            std::process::exit(1);
        }
    }

    let cache = cache::Cache::new(&config.cache.cache_dir);

    let term_width = terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .unwrap_or(80);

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
    let github_client =
        github::GitHubClient::new(config.github_token.clone(), cache.clone(), policy, false);
    let wanted = fetch::Wanted {
        avatar: config.display.show_avatar,
        repos: config.display.show_top_repos,
        contributions: config.display.show_contributions,
    };
    let (remote, system) = std::thread::scope(|s| {
        let sys = s.spawn(system::gather);
        let remote = fetch::fetch_all(&github_client, &config, &wanted);
        (remote, sys.join().unwrap_or_default())
    });
    if cli.offline && remote.needs_refresh {
        eprintln!("ghfetch: some cached data is missing or stale; run `ghfetch --refresh`");
    }
    let profile = remote.profile;
    let repos = remote.repos;
    let contributions = remote.contributions;

    let right_height = renderer::right_panel_height(
        &system,
        contributions.as_ref(),
        &config,
        profile.as_ref(),
        repos.as_ref(),
    );
    let desired_width = avatar::cols_for_rows(right_height, caps.cell_aspect());
    let max_avatar_width = term_width.saturating_sub(45);
    let avatar_width = config
        .display
        .avatar_width
        .unwrap_or_else(|| desired_width.clamp(16, max_avatar_width.max(16)));

    let color_support = match avatar_mode {
        terminal::AvatarMode::Ascii => terminal::ColorSupport::Ascii,
        terminal::AvatarMode::Blocks(c) => c,
        terminal::AvatarMode::Image(_) => caps.color,
    };

    let avatar = remote
        .avatar
        .as_deref()
        .and_then(avatar::decode)
        .map(|img| {
            let rows = avatar::rows_for_cols(avatar_width, caps.cell_aspect());
            avatar::render_text(&img, avatar_width, rows, color_support)
        });

    let output = renderer::render(
        avatar.as_ref(),
        &system,
        contributions.as_ref(),
        &config,
        profile.as_ref(),
        repos.as_ref(),
    );

    for line in &output.lines {
        println!("{}", line);
    }

    let elapsed = start.elapsed();
    eprintln!(
        "\n{}fetched in {:.0}ms{}",
        theme::Ansi::fg_gruv(theme::Gruvbox::FG4),
        elapsed.as_secs_f64() * 1000.0,
        theme::Ansi::reset(),
    );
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
}
