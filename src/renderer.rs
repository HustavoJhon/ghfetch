use crate::avatar::AvatarArt;
use crate::config::Config;
use crate::contributions;
use crate::github::{ContributionData, GitHubProfile, RepoInfo};
use crate::system::SystemInfo;
use crate::theme::{Ansi, Gruvbox, Icons};

pub fn right_panel_height(
    system: &SystemInfo,
    contributions: Option<&ContributionData>,
    config: &Config,
    profile: Option<&GitHubProfile>,
    repos: Option<&Vec<RepoInfo>>,
) -> usize {
    let sys = build_system_lines(system, config, None).len();
    let profile_lines = if config.display.show_profile_info {
        build_profile_lines(profile, config).len()
    } else {
        0
    };
    let repo_lines = if config.display.show_top_repos {
        build_repo_lines(repos, config).len()
    } else {
        0
    };
    let contrib = if config.display.show_contributions {
        if let Some(c) = contributions {
            contributions::render_graph(c, config.display.max_contrib_weeks)
                .lines()
                .count()
        } else {
            0
        }
    } else {
        0
    };
    sys + 1
        + profile_lines
        + if profile_lines > 0 { 1 } else { 0 }
        + repo_lines
        + if repo_lines > 0 { 1 } else { 0 }
        + contrib
}

pub struct Output {
    pub lines: Vec<String>,
}

pub fn render(
    avatar: Option<&AvatarArt>,
    system: &SystemInfo,
    contributions: Option<&ContributionData>,
    config: &Config,
    profile: Option<&GitHubProfile>,
    repos: Option<&Vec<RepoInfo>>,
) -> Output {
    let term_width = terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .unwrap_or(80);

    let sys_lines = build_system_lines(system, config, None);

    let profile_lines = if config.display.show_profile_info {
        build_profile_lines(profile, config)
    } else {
        Vec::new()
    };

    let repo_lines = if config.display.show_top_repos {
        build_repo_lines(repos, config)
    } else {
        Vec::new()
    };

    let mut contrib_lines: Vec<String> = Vec::new();
    if config.display.show_contributions {
        if let Some(contrib) = contributions {
            let graph = contributions::render_graph(contrib, config.display.max_contrib_weeks);
            contrib_lines = graph.lines().map(|l| l.to_string()).collect();
        }
    }

    let mut right_lines: Vec<String> = sys_lines.clone();

    if !profile_lines.is_empty() {
        right_lines.push(String::new());
        right_lines.extend(profile_lines);
    }

    if !repo_lines.is_empty() {
        right_lines.push(String::new());
        right_lines.extend(repo_lines);
    }

    if !contrib_lines.is_empty() {
        right_lines.push(String::new());
        right_lines.extend(contrib_lines);
    }

    let av_lines = avatar.map(|a| a.lines.clone()).unwrap_or_default();

    let avatar_width = av_lines
        .first()
        .map(|l| strip_ansi(l).chars().count())
        .unwrap_or(0);
    let padding = if avatar_width > 0 { 4usize } else { 0 };
    let right_width = term_width.saturating_sub(avatar_width + padding);

    let mut lines: Vec<String> = Vec::new();
    lines.push(String::new());

    let max_height = av_lines.len().max(right_lines.len());

    for i in 0..max_height {
        let mut line = String::new();
        let av = av_lines.get(i);
        let ri = right_lines.get(i);

        if let Some(a) = av {
            line.push_str(a);
            let clean = strip_ansi(a).chars().count();
            let fill = avatar_width.saturating_sub(clean) + padding;
            line.push_str(&" ".repeat(fill));
        } else if avatar_width > 0 {
            line.push_str(&" ".repeat(avatar_width + padding));
        }

        if let Some(r) = ri {
            let truncated = truncate_to_width(r, right_width);
            line.push_str(&truncated);
        }

        lines.push(line);
    }

    lines.push(String::new());
    Output { lines }
}

fn truncate_to_width(s: &str, max_width: usize) -> String {
    if strip_ansi(s).chars().count() <= max_width {
        return s.to_string();
    }
    let mut result = String::new();
    let mut visible = 0usize;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            result.push(c);
            for n in chars.by_ref() {
                result.push(n);
                if n == 'm' {
                    break;
                }
            }
        } else {
            if visible >= max_width {
                break;
            }
            visible += 1;
            result.push(c);
        }
    }
    result.push_str("\x1b[0m");
    result
}

fn strip_ansi(s: &str) -> String {
    let mut result = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n == 'm' {
                    break;
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

fn build_system_lines(
    system: &SystemInfo,
    config: &Config,
    _max_width: Option<usize>,
) -> Vec<String> {
    let icon = |key: &str| -> String {
        if config.display.nerd_font_icons {
            config
                .icons
                .overrides
                .get(key)
                .cloned()
                .unwrap_or_else(|| Icons::get(key).to_string())
        } else {
            config.icons.ghost.clone()
        }
    };

    let fmt_val = |v: &str, c: u8| format!("{}{}{}", Ansi::fg_gruv(c), v, Ansi::reset());
    let fmt_lbl = |l: &str, c: u8| format!("{}{}{}", Ansi::fg_gruv(c), l, Ansi::reset());
    let fmt_icon = |icon_key: &str, c: u8| -> String {
        let i = icon(icon_key);
        format!("{}{}{}", Ansi::fg_gruv(c), i, Ansi::reset())
    };

    let items: Vec<(&str, String, String, u8)> = vec![
        ("os", system.os_pretty.clone(), "OS".into(), Gruvbox::GREEN),
        (
            "kernel",
            system.kernel.clone(),
            "Kernel".into(),
            Gruvbox::YELLOW,
        ),
        (
            "hostname",
            system.hostname.clone(),
            "Host".into(),
            Gruvbox::BLUE,
        ),
        ("cpu", system.cpu.clone(), "CPU".into(), Gruvbox::ORANGE),
        ("gpu", system.gpu.clone(), "GPU".into(), Gruvbox::PURPLE),
        (
            "ram",
            format!("{} / {}", system.ram_used_str(), system.ram_total_str()),
            "RAM".into(),
            Gruvbox::AQUA,
        ),
        (
            "disk",
            if system.disk_total > 0 {
                format!("{} / {}", system.disk_used_str(), system.disk_total_str())
            } else {
                "N/A".into()
            },
            "Disk".into(),
            Gruvbox::FG0,
        ),
        (
            "packages",
            system.packages.clone(),
            "Packages".into(),
            Gruvbox::GREEN,
        ),
        (
            "shell",
            system.shell.clone(),
            "Shell".into(),
            Gruvbox::YELLOW,
        ),
        (
            "terminal",
            system.terminal.clone(),
            "Terminal".into(),
            Gruvbox::BLUE,
        ),
        (
            "de",
            system.desktop_env.clone(),
            "DE".into(),
            Gruvbox::ORANGE,
        ),
        ("wm", system.wm.clone(), "WM".into(), Gruvbox::PURPLE),
        (
            "resolution",
            system.resolution.clone(),
            "Res".into(),
            Gruvbox::AQUA,
        ),
        (
            "uptime",
            system.uptime.clone(),
            "Uptime".into(),
            Gruvbox::FG0,
        ),
        ("arch", system.arch.clone(), "Arch".into(), Gruvbox::GREEN),
    ];

    let mut lines = Vec::new();
    for (key, value_str, label_str, color) in &items {
        let icon_str = fmt_icon(key, *color);
        let full = format!(
            "{} {}  {}",
            icon_str,
            fmt_lbl(label_str, *color),
            fmt_val(value_str, *color)
        );
        lines.push(full);
    }

    lines
}

fn build_profile_lines(profile: Option<&GitHubProfile>, config: &Config) -> Vec<String> {
    let mut lines = Vec::new();
    let profile = match profile {
        Some(p) => p,
        None => return lines,
    };

    let icon = |key: &str| -> String {
        if config.display.nerd_font_icons {
            config
                .icons
                .overrides
                .get(key)
                .cloned()
                .unwrap_or_else(|| Icons::get(key).to_string())
        } else {
            config.icons.ghost.clone()
        }
    };

    let fmt_val = |v: &str, c: u8| format!("{}{}{}", Ansi::fg_gruv(c), v, Ansi::reset());
    let fmt_icon = |icon_key: &str, c: u8| -> String {
        let i = icon(icon_key);
        format!("{}{}{}", Ansi::fg_gruv(c), i, Ansi::reset())
    };

    let header = format!(
        "{}{} {}{}{}",
        Ansi::fg_gruv(Gruvbox::YELLOW),
        icon("user"),
        Ansi::bold(),
        profile.name.as_deref().unwrap_or(&profile.login),
        Ansi::reset()
    );
    lines.push(header);

    if profile.login != profile.name.as_deref().unwrap_or("") {
        let user_line = format!(
            "  {}@{}{}",
            Ansi::fg_gruv(Gruvbox::FG3),
            profile.login,
            Ansi::reset()
        );
        lines.push(user_line);
    }

    if config.profile.show_bio {
        if let Some(ref bio) = profile.bio {
            if !bio.is_empty() {
                let bio_line = format!("  {}{}{}", Ansi::fg_gruv(Gruvbox::FG2), bio, Ansi::reset());
                lines.push(bio_line);
            }
        }
    }

    let mut info_items: Vec<(String, String, u8)> = Vec::new();

    if config.profile.show_location {
        if let Some(ref loc) = profile.location {
            if !loc.is_empty() {
                info_items.push((
                    fmt_icon("location", Gruvbox::BLUE),
                    fmt_val(loc, Gruvbox::FG1),
                    Gruvbox::BLUE,
                ));
            }
        }
    }

    if config.profile.show_company {
        if let Some(ref company) = profile.company {
            if !company.is_empty() {
                info_items.push((
                    fmt_icon("company", Gruvbox::PURPLE),
                    fmt_val(company, Gruvbox::FG1),
                    Gruvbox::PURPLE,
                ));
            }
        }
    }

    if config.profile.show_blog {
        if let Some(ref blog) = profile.blog {
            if !blog.is_empty() {
                info_items.push((
                    fmt_icon("blog", Gruvbox::AQUA),
                    fmt_val(blog, Gruvbox::FG1),
                    Gruvbox::AQUA,
                ));
            }
        }
    }

    if config.profile.show_twitter {
        if let Some(ref twitter) = profile.twitter_username {
            if !twitter.is_empty() {
                info_items.push((
                    fmt_icon("twitter", Gruvbox::BLUE),
                    fmt_val(&format!("@{}", twitter), Gruvbox::FG1),
                    Gruvbox::BLUE,
                ));
            }
        }
    }

    if config.profile.show_hireable && profile.hireable == Some(true) {
        info_items.push((
            fmt_icon("hireable", Gruvbox::GREEN),
            fmt_val("Available for hire", Gruvbox::GREEN),
            Gruvbox::GREEN,
        ));
    }

    let mut stats = Vec::new();

    if config.profile.show_followers {
        stats.push(format!("{} followers", profile.followers));
    }
    if config.profile.show_following {
        stats.push(format!("{} following", profile.following));
    }
    if config.profile.show_public_repos {
        stats.push(format!("{} repos", profile.public_repos));
    }
    if config.profile.show_public_gists && profile.public_gists > 0 {
        stats.push(format!("{} gists", profile.public_gists));
    }

    if !stats.is_empty() {
        let stats_line = format!(
            "  {}{}{}",
            Ansi::fg_gruv(Gruvbox::FG3),
            stats.join("  "),
            Ansi::reset()
        );
        lines.push(stats_line);
    }

    for (icon_str, val_str, _) in &info_items {
        lines.push(format!("  {} {}", icon_str, val_str));
    }

    if config.profile.show_created_at {
        if let Some(ref created) = profile.created_at {
            if let Some(date) = created.split('T').next() {
                let created_line = format!(
                    "  {}Joined {}{}",
                    Ansi::fg_gruv(Gruvbox::FG3),
                    date,
                    Ansi::reset()
                );
                lines.push(created_line);
            }
        }
    }

    lines
}

fn build_repo_lines(repos: Option<&Vec<RepoInfo>>, config: &Config) -> Vec<String> {
    let mut lines = Vec::new();
    let repos = match repos {
        Some(r) if !r.is_empty() => r,
        _ => return lines,
    };

    let icon = |key: &str| -> String {
        if config.display.nerd_font_icons {
            config
                .icons
                .overrides
                .get(key)
                .cloned()
                .unwrap_or_else(|| Icons::get(key).to_string())
        } else {
            config.icons.ghost.clone()
        }
    };

    let header = format!(
        "{}{} Top Repositories{}",
        Ansi::fg_gruv(Gruvbox::YELLOW),
        icon("repo"),
        Ansi::reset()
    );
    lines.push(header);

    for repo in repos.iter().take(5) {
        let stars = format!(
            "{}* {}{}",
            Ansi::fg_gruv(Gruvbox::YELLOW),
            repo.stargazers_count,
            Ansi::reset()
        );

        let lang = if let Some(ref lang) = repo.language {
            format!(
                " {}({}){}",
                Ansi::fg_gruv(Gruvbox::AQUA),
                lang,
                Ansi::reset()
            )
        } else {
            String::new()
        };

        let name = format!(
            "{}{}{}",
            Ansi::fg_gruv(Gruvbox::FG1),
            repo.name,
            Ansi::reset()
        );

        lines.push(format!("  {} {} {}", name, stars, lang));

        if let Some(ref desc) = repo.description {
            if !desc.is_empty() {
                let short_desc = if desc.chars().count() > 50 {
                    format!("{}...", desc.chars().take(47).collect::<String>())
                } else {
                    desc.clone()
                };
                lines.push(format!(
                    "    {}{}{}",
                    Ansi::fg_gruv(Gruvbox::FG3),
                    short_desc,
                    Ansi::reset()
                ));
            }
        }
    }

    lines
}
