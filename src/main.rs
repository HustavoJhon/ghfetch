mod avatar;
mod cache;
mod config;
mod contributions;
mod doctor;
mod fetch;
mod github;
mod graphics;
mod greeting;
mod icons;
mod integration;
mod platform;
mod process;
mod renderer;
mod startup;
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
    about = "A Fastfetch-style dashboard for your GitHub profile and system, in Gruvbox",
    after_help = "Examples:\n  ghfetch                          dashboard\n  ghfetch -u torvalds              another user\n  ghfetch contributions            contribution calendar, last 12 months\n  ghfetch contributions --year 2024"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// GitHub username (detected from git/gh when omitted)
    #[arg(short, long, global = true)]
    username: Option<String>,

    /// Path to the configuration file
    #[arg(short = 'c', long, global = true)]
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

    /// No effect: the calendar moved to `ghfetch contributions` (kept so old
    /// scripts and aliases keep working)
    #[arg(long, hide = true)]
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

    /// Maximum weeks shown by `ghfetch contributions`
    #[arg(short, long, global = true)]
    max_weeks: Option<usize>,

    /// Label icons: auto (when a Nerd Font is installed), nerd or none
    #[arg(long, value_name = "MODE", value_parser = parse_icons, global = true)]
    icons: Option<String>,

    /// Same as --icons nerd
    #[arg(long, conflicts_with = "icons")]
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

    /// Use only ASCII characters: no box drawing, blocks, bullets or icons
    #[arg(long, global = true)]
    ascii: bool,

    /// Hide optional visuals (memory and disk usage bars)
    #[arg(long)]
    no_visuals: bool,

    /// When to use colors
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto, global = true)]
    color: ColorWhen,

    /// Print how long ghfetch took (to stderr)
    #[arg(long, global = true)]
    timing: bool,

    /// Run as the shell startup hook: cached data only, and silently skip
    /// non-interactive, nested, SSH or embedded terminals
    #[arg(long)]
    startup: bool,

    /// Add the startup hook to your shell: auto (default), zsh, bash, fish
    /// or all
    #[arg(
        long,
        value_name = "SHELL",
        num_args = 0..=1,
        default_missing_value = "auto"
    )]
    install_startup: Option<String>,

    /// Remove the startup hook from every shell startup file
    #[arg(long, conflicts_with = "install_startup")]
    uninstall_startup: bool,

    /// Turn the automatic startup run on in the config file
    #[arg(long)]
    enable_startup: bool,

    /// Turn the automatic startup run off in the config file (the shell
    /// hook stays, but does nothing)
    #[arg(long, conflicts_with = "enable_startup")]
    disable_startup: bool,

    /// Create a commented config file (never overwrites an existing one)
    #[arg(long)]
    init_config: bool,

    /// Print the GitHub username ghfetch would use, then exit (installer)
    #[arg(long, hide = true)]
    print_user: bool,

    /// Print the config file path for this platform, then exit (installer)
    #[arg(long, hide = true)]
    print_config_path: bool,

    /// Print terminal compatibility diagnostics and exit
    #[arg(long)]
    doctor: bool,

    /// Use only cached GitHub data (no network access)
    #[arg(long, conflicts_with = "refresh", global = true)]
    offline: bool,

    /// Ignore cache freshness and re-download GitHub data
    #[arg(long, global = true)]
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

#[derive(clap::Subcommand)]
enum Command {
    /// Show the GitHub contribution calendar with totals and streaks
    Contributions(ContributionsArgs),
}

#[derive(clap::Args)]
struct ContributionsArgs {
    /// Calendar year to show (default: the last 12 months)
    #[arg(long, value_name = "YEAR", value_parser = parse_year)]
    year: Option<i32>,
}

/// GitHub launched in 2008; years after the current one have no data.
fn parse_year(s: &str) -> Result<i32, String> {
    use chrono::Datelike;
    let current = chrono::Local::now().year();
    match s.trim().parse::<i32>() {
        Ok(y) if (2008..=current).contains(&y) => Ok(y),
        _ => Err(format!("expected a year from 2008 to {}", current)),
    }
}

fn parse_icons(s: &str) -> Result<String, String> {
    icons::IconMode::parse(s)
        .map(|_| s.to_ascii_lowercase())
        .ok_or_else(|| "expected one of: auto, nerd, none".to_string())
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
        d.icons = "nerd".to_string();
    }
    if let Some(ref i) = cli.icons {
        d.icons = i.clone();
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
    if cli.ascii {
        d.charset = "ascii".to_string();
        if cli.icons.is_none() && !cli.nerd_font_icons {
            d.icons = "none".to_string();
        }
    }
}

/// `display.charset`: `Some(true)` forces Unicode, `Some(false)` ASCII.
fn charset_override(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "unicode" | "utf-8" | "utf8" => Some(true),
        "ascii" => Some(false),
        "auto" | "" => None,
        other => {
            eprintln!("ghfetch: unknown charset {:?}, using auto", other);
            None
        }
    }
}

/// `--init-config`, `--enable-startup`, `--disable-startup`.
fn config_command(cli: &Cli) -> Result<(), String> {
    let path = config::config_path().ok_or("cannot determine the config directory")?;
    let user = cli
        .username
        .clone()
        .or_else(detect_github_user)
        .unwrap_or_default();
    let created =
        config::init_at(&path, &user).map_err(|e| format!("{}: {}", path.display(), e))?;
    if cli.init_config {
        if created {
            println!("ghfetch: created {}", path.display());
        } else {
            println!("ghfetch: {} already exists; left untouched", path.display());
        }
    }
    if cli.enable_startup || cli.disable_startup {
        let enabled = cli.enable_startup;
        let current =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let next = config::set_startup_enabled(&current, enabled)
            .map_err(|e| format!("{}: {}", path.display(), e))?;
        if next != current {
            std::fs::write(&path, next).map_err(|e| format!("{}: {}", path.display(), e))?;
        }
        println!(
            "ghfetch: startup {} in {}",
            if enabled { "enabled" } else { "disabled" },
            path.display()
        );
        if enabled && integration::installed_shells().is_empty() {
            println!("ghfetch: no shell hook yet; run `ghfetch --install-startup`");
        }
    }
    Ok(())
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
///
/// While an inline image is being written, interrupt/suspend signals are
/// held back: a half-written graphics sequence would leave the terminal
/// swallowing everything after it. Pending signals fire right after.
fn write_out(s: &str, graphics: bool) {
    #[cfg(unix)]
    let _guard = graphics.then(SignalBlock::new);
    #[cfg(not(unix))]
    let _ = graphics;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(s.as_bytes()).and_then(|_| out.flush());
}

#[cfg(unix)]
struct SignalBlock(libc::sigset_t);

#[cfg(unix)]
impl SignalBlock {
    fn new() -> Self {
        // SAFETY: plain libc signal-mask manipulation on initialised sets.
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            let mut old: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            for sig in [libc::SIGINT, libc::SIGQUIT, libc::SIGTSTP, libc::SIGTERM] {
                libc::sigaddset(&mut set, sig);
            }
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, &mut old);
            SignalBlock(old)
        }
    }
}

#[cfg(unix)]
impl Drop for SignalBlock {
    fn drop(&mut self) {
        // SAFETY: restores the mask saved in `new`.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &self.0, std::ptr::null_mut());
        }
    }
}

fn painter_for(when: ColorWhen, caps: &terminal::Capabilities) -> theme::Painter {
    let painter = match when {
        ColorWhen::Never => theme::Painter::plain(),
        ColorWhen::Always if caps.color == ColorSupport::Ascii => {
            theme::Painter::new(ColorSupport::TrueColor)
        }
        ColorWhen::Always => theme::Painter::new(caps.color),
        ColorWhen::Auto if caps.is_tty => theme::Painter::new(caps.color),
        ColorWhen::Auto => theme::Painter::plain(),
    };
    painter.with_ascii(!caps.unicode)
}

/// `ghfetch contributions`: the full calendar, independent of the dashboard.
fn contributions_command(
    cli: &Cli,
    args: &ContributionsArgs,
    config: &config::Config,
    caps: &terminal::Capabilities,
    cache: cache::Cache,
) -> Result<String, String> {
    use std::io::IsTerminal;
    let today = chrono::Local::now().date_naive();
    let (period, label) = match args.year {
        Some(year) => (github::Period::Year { year, today }, year.to_string()),
        None => (github::Period::LastYear, "last 12 months".to_string()),
    };
    let ends_today = period.range().is_none_or(|(_, to)| to == today);
    // A finished year never changes: keep it for a month.
    let ttl = if ends_today {
        config.cache.contributions_ttl_hours
    } else {
        24 * 30
    };
    let policy = if cli.offline {
        github::FetchPolicy::CacheOnly
    } else if cli.refresh {
        github::FetchPolicy::Refresh
    } else {
        github::FetchPolicy::Normal
    };
    let client = github::GitHubClient::new(config.github_token.clone(), cache, policy, true);
    let user = &config.username;
    // A transient progress line, erased once the data is in: only where
    // the erase sequence works.
    let loading =
        std::io::stderr().is_terminal() && caps.ansi && policy != github::FetchPolicy::CacheOnly;
    if loading {
        eprint!("ghfetch: loading contributions for {}...", user);
    }
    let fetched = client.fetch_contributions(user, period, ttl);
    if loading {
        eprint!("\r\x1b[K");
    }
    let data = match (fetched.value, fetched.error) {
        (Some(data), err) => {
            if let Some(e) = err {
                eprintln!("ghfetch: {} (showing cached data)", e);
            }
            data
        }
        (None, Some(e)) => return Err(format!("could not load contributions: {}", e)),
        (None, None) => {
            return Err(format!(
                "no cached contributions for {}; run without --offline",
                user
            ))
        }
    };
    let width = caps.cols.max(1).saturating_sub(2);
    let icons = config.display.nerd_font_icons.then(|| {
        config
            .icons
            .overrides
            .get("contributions")
            .cloned()
            .unwrap_or_else(|| icons::glyph("contributions").to_string())
    });
    let opts = contributions::ViewOptions {
        login: user,
        period: &label,
        ends_today,
        today,
        max_weeks: config.display.max_contrib_weeks,
        icon: icons,
    };
    let painter = painter_for(cli.color, caps);
    let lines = contributions::view(&data, &painter, width, &opts).ok_or_else(|| {
        format!(
            "the terminal is too narrow for the calendar (needs {} columns)",
            contributions::min_view_width() + 2
        )
    })?;
    let mut out = String::from("\n");
    for l in lines {
        if l.width > 0 {
            out.push(' ');
            out.push_str(&l.text);
        }
        out.push('\n');
    }
    out.push('\n');
    Ok(out)
}

/// FNV-1a: a cheap content hash for cache keys (not for security).
fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

const ART_VERSION: u32 = 3;

/// Builds the avatar for a `cols` x `rows` box, reusing a pre-rendered copy
/// when the same avatar was already drawn at that size.
fn build_avatar(
    bytes: &[u8],
    mode: AvatarMode,
    caps: &terminal::Capabilities,
    cache: &cache::Cache,
    cols: usize,
    rows: usize,
) -> Option<renderer::AvatarBlock> {
    use renderer::AvatarBlock;
    let tag = match mode {
        AvatarMode::Image(p) => {
            let (w, h) = caps.cell_px.unwrap_or(graphics::FALLBACK_CELL);
            format!("{}_{}x{}", p.name(), w, h)
        }
        AvatarMode::Blocks(c) => format!("{:?}", c).to_ascii_lowercase(),
        AvatarMode::Ascii => "ascii".to_string(),
    };
    // Bump ART_VERSION whenever the encoders' output changes, so stale
    // renderings are not reused (the "art_" prefix still prunes them).
    let key = format!(
        "art_v{}_{}_{}x{}_{:016x}",
        ART_VERSION,
        tag,
        cols,
        rows,
        fnv1a(bytes)
    );
    let as_block = |data: String| match mode {
        AvatarMode::Image(_) => AvatarBlock::Image { escape: data },
        _ => AvatarBlock::Text(avatar::AvatarArt {
            lines: data.split('\n').map(str::to_string).collect(),
        }),
    };
    if let Some(hit) = cache.read_raw(&key, u64::MAX) {
        if let Ok(data) = String::from_utf8(hit.value) {
            return Some(as_block(data));
        }
    }

    let img = avatar::decode(bytes)?;
    let text = |color| {
        avatar::render_text(&img, cols, rows, color)
            .lines
            .join("\n")
    };
    let data = match mode {
        AvatarMode::Image(p) => graphics::encode(p, &img, cols, rows, caps.cell_px)?,
        AvatarMode::Blocks(c) => text(c),
        AvatarMode::Ascii => text(ColorSupport::Ascii),
    };
    cache.remove_prefix("art_");
    cache.set_raw(&key, data.as_bytes());
    Some(as_block(data))
}

fn main() {
    let start = Instant::now();
    let cli = Cli::parse();

    if let Some(ref p) = cli.config {
        std::env::set_var("GHFETCH_CONFIG", p);
    }
    let mut config = config::load();

    if cli.install_startup.is_some() || cli.uninstall_startup {
        let result = match cli.install_startup.as_deref() {
            Some(which) => integration::install_cmd(which),
            None => integration::uninstall_cmd(),
        };
        match result {
            Ok(lines) => lines.iter().for_each(|l| println!("ghfetch: {}", l)),
            Err(e) => {
                eprintln!("ghfetch: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    if cli.print_config_path {
        match config::config_path() {
            Some(p) => println!("{}", p.display()),
            None => std::process::exit(1),
        }
        return;
    }

    if cli.init_config || cli.enable_startup || cli.disable_startup {
        if let Err(e) = config_command(&cli) {
            eprintln!("ghfetch: {}", e);
            std::process::exit(1);
        }
        return;
    }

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

    let mut caps = terminal::detect();
    if let Some(unicode) = charset_override(&config.display.charset) {
        caps.unicode = unicode;
    }
    let icon_decision = icons::decide(&config.display, caps.ssh, caps.unicode, caps.is_tty);
    config.display.nerd_font_icons = icon_decision.enabled();
    let startup_decision = || {
        let env = |k: &str| std::env::var(k).ok();
        let ctx = startup::Context {
            env: &env,
            stdin_tty: startup::stdin_is_tty(),
            stdout_tty: caps.is_tty,
            cols: caps.cols,
            rows: caps.rows,
            tty: startup::stdin_tty_name(),
        };
        startup::should_run(&config.startup, &ctx)
    };
    if cli.startup && startup_decision().is_err() {
        return;
    }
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
        doctor::print(
            &caps,
            choice,
            avatar_mode,
            &config,
            &icon_decision,
            startup_decision(),
        );
        return;
    }

    if cli.print_user {
        let user = Some(config.username.clone())
            .filter(|u| !u.is_empty())
            .or_else(detect_github_user);
        match user {
            Some(u) => println!("{}", u),
            None => std::process::exit(1),
        }
        return;
    }

    if config.username.is_empty() {
        match detect_github_user() {
            Some(user) => config.username = user,
            // Never nag from a shell startup file; `--doctor` explains it.
            None if cli.startup => return,
            None => {
                eprintln!("ghfetch: could not detect your GitHub username.");
                eprintln!("  Pass it once:      ghfetch -u YOUR_USER");
                if let Some(path) = config::config_path() {
                    eprintln!("  Or set it in:      {}", path.display());
                }
                eprintln!("  Or run:            git config --global github.user YOUR_USER");
                std::process::exit(1);
            }
        }
    }

    let cache = cache::Cache::new(&config.cache.cache_dir);
    if let Some(Command::Contributions(ref args)) = cli.command {
        match contributions_command(&cli, args, &config, &caps, cache) {
            Ok(out) => write_out(&out, false),
            Err(e) => {
                eprintln!("ghfetch: {}", e);
                std::process::exit(1);
            }
        }
        if cli.timing {
            eprintln!(
                "ghfetch: rendered in {:.1} ms",
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
        return;
    }
    if cli.update_cache {
        update_cache(&config, cache);
        return;
    }

    // At startup the network never delays the prompt: show what is cached
    // and refresh it in the background for the next terminal.
    let policy = if cli.offline || cli.startup {
        github::FetchPolicy::CacheOnly
    } else if cli.refresh {
        github::FetchPolicy::Refresh
    } else {
        github::FetchPolicy::Normal
    };
    let client = github::GitHubClient::new(
        config.github_token.clone(),
        cache.clone(),
        policy,
        cli.startup,
    );
    let wanted = wanted(&config);
    let (remote, system) = std::thread::scope(|s| {
        let sys = config
            .display
            .show_system_info
            .then(|| s.spawn(system::gather));
        let remote = fetch::fetch_all(&client, &config, &wanted);
        (remote, sys.and_then(|h| h.join().ok()))
    });
    if cli.startup && remote.needs_refresh {
        startup::spawn_background_refresh(cli.config.as_deref());
    }
    if cli.offline && remote.needs_refresh {
        eprintln!("ghfetch: some cached data is missing or stale; run `ghfetch --refresh`");
    }

    let painter = painter_for(cli.color, &caps);

    let mut drew_image = false;
    let mut make_avatar = |cols: usize, rows: usize| -> Option<renderer::AvatarBlock> {
        let bytes = remote.avatar.as_deref()?;
        let block = build_avatar(bytes, avatar_mode, &caps, &cache, cols, rows).or_else(|| {
            // An image that cannot be encoded falls back to text.
            let fallback = match caps.color {
                ColorSupport::Ascii => AvatarMode::Ascii,
                c => AvatarMode::Blocks(c),
            };
            build_avatar(bytes, fallback, &caps, &cache, cols, rows)
        })?;
        drew_image = matches!(block, renderer::AvatarBlock::Image { .. });
        Some(block)
    };

    let input = renderer::Input {
        config: &config,
        username: &config.username,
        system: system.as_ref(),
        profile: remote.profile.as_ref(),
        repos: remote.repos.as_deref(),
        has_avatar: remote.avatar.is_some(),
        remote_note: remote.profile.is_none().then_some(if cli.startup {
            "Fetching GitHub data in the background; it will show up in your next terminal."
        } else {
            "GitHub data unavailable; showing local information only."
        }),
    };
    let frame = renderer::Frame {
        cols: caps.cols,
        rows: caps.rows,
        painter,
        cell_aspect: caps.cell_aspect(),
        fit_height: cli.startup,
    };
    let output = renderer::render(&input, &frame, &mut make_avatar);
    write_out(&output, drew_image);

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
    fn fnv_hash_is_stable() {
        assert_eq!(fnv1a(b""), 0xcbf29ce484222325);
        assert_ne!(fnv1a(b"a"), fnv1a(b"b"));
    }

    #[test]
    fn contributions_subcommand_parses_with_global_flags() {
        let cli = Cli::try_parse_from([
            "ghfetch",
            "contributions",
            "--year",
            "2024",
            "-u",
            "octocat",
            "--offline",
        ])
        .unwrap();
        let Some(Command::Contributions(args)) = cli.command else {
            panic!("expected the contributions subcommand");
        };
        assert_eq!(args.year, Some(2024));
        assert_eq!(cli.username.as_deref(), Some("octocat"));
        assert!(cli.offline);
        // Flags before the subcommand work too.
        let cli = Cli::try_parse_from(["ghfetch", "-u", "x", "contributions"]).unwrap();
        assert!(cli.command.is_some() && cli.username.as_deref() == Some("x"));
        // Plain `ghfetch` is still the dashboard, with every old flag.
        let cli = Cli::try_parse_from(["ghfetch", "--no-avatar", "-w", "20", "--refresh"]).unwrap();
        assert!(cli.command.is_none() && cli.no_avatar && cli.refresh);
        for bad in ["2007", "3000", "last", ""] {
            assert!(
                Cli::try_parse_from(["ghfetch", "contributions", "--year", bad]).is_err(),
                "{}",
                bad
            );
        }
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
