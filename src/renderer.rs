//! Responsive layout.
//!
//! ```text
//!  ┌────────┐   username · Name
//!  │ avatar │   bio
//!  │        │   System ─────────────   GitHub ──────────────
//!  │        │   OS      Arch Linux     Followers 12 · 8 following
//!  └────────┘   ...                    Repositories ────────
//!  Contributions ──────────────────────────────────────────────
//!  calendar
//! ```
//!
//! Width decides between two info columns, one column, or no avatar at all;
//! nothing is truncated: long values wrap under their own column instead.

use crate::avatar::{self, AvatarArt};
use crate::config::Config;
use crate::contributions;
use crate::github::{ContributionData, GitHubProfile, RepoInfo};
use crate::icons;
use crate::system::{self, SystemInfo};
use crate::theme::{display_width, pal, thousands, wrap, Line, Painter, Rgb, Style};
use chrono::NaiveDate;

const MARGIN: usize = 1;
/// Space between the avatar and the info column.
const GAP: usize = 3;
/// Space between the two info columns.
const COL_GAP: usize = 4;
/// Narrowest useful info column.
const MIN_COL: usize = 34;
/// Below this width the avatar is dropped.
const MIN_WIDTH_FOR_AVATAR: usize = MIN_COL + GAP + 14 + MARGIN * 2;
const MIN_AVATAR_ROWS: usize = 6;
const MAX_AVATAR_COLS: usize = 44;
/// Smallest avatar worth shrinking to in order to get two info columns.
const MIN_TWO_COL_AVATAR: usize = 20;

/// How the avatar ends up on screen.
pub enum AvatarBlock {
    Text(AvatarArt),
    /// Escape sequence drawing an image exactly `cols` x `rows` cells.
    Image {
        escape: String,
    },
}

pub struct Frame {
    pub cols: usize,
    pub rows: usize,
    pub painter: Painter,
    pub cell_aspect: f64,
    /// Drop optional sections that would not fit vertically (startup mode).
    pub fit_height: bool,
    pub today: NaiveDate,
}

pub struct Input<'a> {
    pub config: &'a Config,
    pub username: &'a str,
    pub system: Option<&'a SystemInfo>,
    pub profile: Option<&'a GitHubProfile>,
    pub repos: Option<&'a [RepoInfo]>,
    pub contributions: Option<&'a ContributionData>,
    /// Whether an avatar can be produced at all.
    pub has_avatar: bool,
    /// Shown when GitHub data is unavailable (e.g. first offline start).
    pub remote_note: Option<&'a str>,
}

/// Lays everything out and returns the final text. `make_avatar(cols, rows)`
/// is called once the avatar box is known.
pub fn render(
    input: &Input,
    frame: &Frame,
    make_avatar: &mut dyn FnMut(usize, usize) -> Option<AvatarBlock>,
) -> String {
    let p = &frame.painter;
    let width = frame.cols.max(20);
    let cfg = &input.config.display;

    // --- avatar box + info column ------------------------------------
    let mut avatar_box: Option<(usize, usize)> = None;
    let mut info = build_info(input, frame, width.saturating_sub(MARGIN * 2));

    if input.has_avatar && cfg.show_avatar && width >= MIN_WIDTH_FOR_AVATAR {
        // Prefer a slightly smaller avatar if that buys two info columns,
        // which keeps the whole block shorter.
        let room = width - MARGIN * 2 - GAP;
        let two_col_room = room.saturating_sub(MIN_COL * 2 + COL_GAP);
        let max_cols = if two_col_room >= MIN_TWO_COL_AVATAR {
            two_col_room
        } else {
            room - MIN_COL
        }
        .min(MAX_AVATAR_COLS);
        let max_rows = frame.rows.saturating_sub(2).max(MIN_AVATAR_ROWS);
        let (cols, rows) = match cfg.avatar_width {
            Some(w) => {
                let cols = w.clamp(4, max_cols);
                (cols, avatar::rows_for_cols(cols, frame.cell_aspect))
            }
            None => {
                // First guess at the widest box, then match the info height.
                let guess = build_info(input, frame, width - MARGIN * 2 - GAP - max_cols);
                let rows_cap = avatar::rows_for_cols(max_cols, frame.cell_aspect);
                let rows = guess
                    .len()
                    .clamp(MIN_AVATAR_ROWS, rows_cap.min(max_rows).max(MIN_AVATAR_ROWS));
                let cols = avatar::cols_for_rows(rows, frame.cell_aspect).min(max_cols);
                (cols, rows)
            }
        };
        if cols >= 4 && rows >= 2 {
            avatar_box = Some((cols, rows));
            info = build_info(input, frame, width - MARGIN * 2 - GAP - cols);
        }
    }

    let avatar = avatar_box.and_then(|(c, r)| make_avatar(c, r).map(|a| (a, c, r)));
    if avatar_box.is_some() && avatar.is_none() {
        info = build_info(input, frame, width.saturating_sub(MARGIN * 2));
    }

    // --- contributions ------------------------------------------------
    let mut contrib = match (cfg.show_contributions, input.contributions) {
        (true, Some(c)) => {
            build_contributions(c, p, width - MARGIN * 2, cfg.max_contrib_weeks, frame.today)
        }
        _ => Vec::new(),
    };

    let avatar_rows = avatar.as_ref().map(|a| a.2).unwrap_or(0);
    let block_rows = avatar_rows.max(info.len());
    if frame.fit_height && block_rows + 1 + contrib.len() + 2 > frame.rows {
        contrib.clear();
    }

    // --- compose ------------------------------------------------------
    let mut out = String::with_capacity(4096 + block_rows * 256);
    out.push('\n');
    let margin = " ".repeat(MARGIN);
    match &avatar {
        Some((AvatarBlock::Image { escape }, cols, _)) => {
            // Reserve the rows first so drawing never scrolls the screen
            // under the image, then draw it from a saved cursor position.
            for _ in 0..block_rows {
                out.push('\n');
            }
            out.push_str(&format!("\x1b[{}A", block_rows));
            out.push_str("\x1b7");
            if MARGIN > 0 {
                out.push_str(&format!("\x1b[{}C", MARGIN));
            }
            out.push_str(escape);
            out.push_str("\x1b8");
            let skip = MARGIN + cols + GAP;
            for r in 0..block_rows {
                if let Some(line) = info.get(r) {
                    out.push_str(&format!("\x1b[{}C", skip));
                    out.push_str(&line.text);
                }
                out.push('\n');
            }
        }
        Some((AvatarBlock::Text(art), cols, _)) => {
            for r in 0..block_rows {
                out.push_str(&margin);
                match art.lines.get(r) {
                    Some(l) => out.push_str(l),
                    None => out.push_str(&" ".repeat(*cols)),
                }
                if let Some(line) = info.get(r) {
                    out.push_str(&" ".repeat(GAP));
                    out.push_str(&line.text);
                }
                out.push('\n');
            }
        }
        None => {
            for line in &info {
                out.push_str(&margin);
                out.push_str(&line.text);
                out.push('\n');
            }
        }
    }
    if !contrib.is_empty() {
        out.push('\n');
        for line in &contrib {
            out.push_str(&margin);
            out.push_str(&line.text);
            out.push('\n');
        }
    }
    out.push('\n');
    out
}

// ====================================================================
// Info column
// ====================================================================

fn build_info(input: &Input, frame: &Frame, width: usize) -> Vec<Line> {
    let p = &frame.painter;
    let cfg = &input.config.display;
    let width = width.max(16);
    let mut lines = Vec::new();

    if cfg.show_header {
        lines.extend(identity(input, p, width));
    }

    let system = match (cfg.show_system_info, input.system) {
        (true, Some(s)) => system_section(s, input.config),
        _ => Vec::new(),
    };
    let mut right = Vec::new();
    if cfg.show_profile_info {
        if let Some(profile) = input.profile {
            right.push(github_section(profile, input, frame.today));
        } else if let Some(note) = input.remote_note {
            right.push(Section {
                title: "GitHub",
                accent: pal::ORANGE,
                rows: vec![Row::text(note, Style::fg(pal::GRAY))],
            });
        }
    }
    if cfg.show_top_repos {
        if let Some(repos) = input.repos.filter(|r| !r.is_empty()) {
            right.push(repos_section(repos, input.config));
        }
    }

    let two_cols = width >= MIN_COL * 2 + COL_GAP && !system.is_empty() && !right.is_empty();
    if !lines.is_empty() && (!system.is_empty() || !right.is_empty()) {
        lines.push(Line::new());
    }
    if two_cols {
        let col_w = (width - COL_GAP) / 2;
        let left = render_sections(&system, p, col_w, input.config);
        let rightl = render_sections(&right, p, col_w, input.config);
        for i in 0..left.len().max(rightl.len()) {
            let mut l = left.get(i).cloned().unwrap_or_default();
            if let Some(r) = rightl.get(i) {
                l.pad_to(col_w + COL_GAP);
                l.append(r);
            }
            lines.push(l);
        }
    } else {
        let mut all = system;
        all.extend(right);
        lines.extend(render_sections(&all, p, width, input.config));
    }
    lines
}

fn identity(input: &Input, p: &Painter, width: usize) -> Vec<Line> {
    let cfg = &input.config;
    let mut lines = Vec::new();
    let login = input
        .profile
        .map(|pr| pr.login.as_str())
        .unwrap_or(input.username);
    let name = input
        .profile
        .and_then(|pr| pr.name.as_deref())
        .filter(|n| !n.is_empty() && *n != login);

    if cfg.display.show_greeting {
        let first = name
            .unwrap_or(login)
            .split_whitespace()
            .next()
            .unwrap_or(login);
        let g = crate::greeting::generate(first);
        lines.push(Line::styled(p, Style::fg(pal::GRAY), &g.text));
    }

    // "username · Full Name", wrapping rather than cutting long values.
    let login_style = Style::fg(pal::YELLOW).bold();
    let name_style = Style::fg(pal::FG).bold();
    let sep = " · ";
    match name {
        Some(name) if display_width(login) + display_width(sep) + display_width(name) <= width => {
            let mut head = Line::styled(p, login_style, login);
            head.push(p, Style::fg(pal::GRAY), sep);
            head.push(p, name_style, name);
            lines.push(head);
        }
        _ => {
            for part in wrap(login, width) {
                lines.push(Line::styled(p, login_style, &part));
            }
            if let Some(name) = name {
                for part in wrap(name, width) {
                    lines.push(Line::styled(p, name_style, &part));
                }
            }
        }
    }

    let Some(profile) = input.profile else {
        return lines;
    };
    if cfg.profile.show_bio {
        if let Some(bio) = profile.bio.as_deref().filter(|b| !b.trim().is_empty()) {
            for part in wrap(bio, width) {
                lines.push(Line::styled(p, Style::fg(pal::FG), &part));
            }
        }
    }
    let mut meta: Vec<String> = Vec::new();
    let mut add = |enabled: bool, v: Option<&str>| {
        if let Some(v) = v.filter(|v| enabled && !v.trim().is_empty()) {
            meta.push(v.trim().to_string());
        }
    };
    add(cfg.profile.show_location, profile.location.as_deref());
    add(cfg.profile.show_company, profile.company.as_deref());
    add(cfg.profile.show_blog, profile.blog.as_deref());
    let twitter = profile.twitter_username.as_ref().map(|t| format!("@{}", t));
    add(cfg.profile.show_twitter, twitter.as_deref());
    if cfg.profile.show_hireable && profile.hireable == Some(true) {
        meta.push("open to work".into());
    }
    if !meta.is_empty() {
        for part in wrap(&meta.join(" · "), width) {
            lines.push(Line::styled(p, Style::fg(pal::GRAY), &part));
        }
    }
    lines
}

// ====================================================================
// Sections: title + aligned label/value rows
// ====================================================================

struct Section {
    title: &'static str,
    accent: Rgb,
    rows: Vec<Row>,
}

enum Row {
    /// Label, icon key and value segments.
    Kv {
        label: &'static str,
        icon: &'static str,
        value: Vec<(String, Style)>,
        /// Optional usage bar (percent) appended when there is room.
        bar: Option<u8>,
    },
    /// Free text spanning the section width.
    Text(String, Style),
    /// Repository entry: name, stars, language.
    Repo {
        name: String,
        stars: u64,
        language: Option<String>,
        description: Option<String>,
    },
}

impl Row {
    fn kv(label: &'static str, icon: &'static str, value: impl Into<String>) -> Row {
        Row::Kv {
            label,
            icon,
            value: vec![(value.into(), Style::fg(pal::FG))],
            bar: None,
        }
    }

    fn text(s: &str, style: Style) -> Row {
        Row::Text(s.to_string(), style)
    }
}

fn heading(title: &str, accent: Rgb, p: &Painter, width: usize) -> Line {
    let mut l = Line::styled(p, Style::fg(accent).bold(), title);
    let rule = width.saturating_sub(l.width + 1);
    if rule > 0 {
        l.pad(1);
        l.push(p, Style::fg(pal::BG2), &"─".repeat(rule));
    }
    l
}

fn render_sections(sections: &[Section], p: &Painter, width: usize, config: &Config) -> Vec<Line> {
    let mut lines = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        if i > 0 {
            lines.push(Line::new());
        }
        lines.push(heading(s.title, s.accent, p, width));
        render_rows(s, p, width, config, &mut lines);
    }
    lines
}

fn render_rows(s: &Section, p: &Painter, width: usize, config: &Config, out: &mut Vec<Line>) {
    let icons = config.display.nerd_font_icons;
    let icon_for = |key: &str| -> String {
        config
            .icons
            .overrides
            .get(key)
            .cloned()
            .unwrap_or_else(|| icons::glyph(key).to_string())
    };
    let label_w = s
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Kv { label, .. } => Some(display_width(label)),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        + if icons { 2 } else { 0 }
        + 2;
    let value_w = width.saturating_sub(label_w).max(8);
    let label_style = Style::fg(s.accent);

    let name_w = s
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Repo { name, .. } => Some(display_width(name)),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let stars_w = s
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Repo { stars, .. } => Some(stars.to_string().len()),
            _ => None,
        })
        .max()
        .unwrap_or(1);

    for row in &s.rows {
        match row {
            Row::Kv {
                label,
                icon,
                value,
                bar,
            } => {
                let mut first = Line::new();
                if icons {
                    first.push(p, label_style, &icon_for(icon));
                    first.pad(1);
                }
                first.push(p, label_style, label);
                first.pad_to(label_w);
                // Keep segment styles when the value fits on one line (the
                // common case); otherwise wrap it under its own column.
                let plain: String = value.iter().map(|(t, _)| t.as_str()).collect();
                let plain_w = display_width(&plain);
                if plain_w <= value_w {
                    for (t, st) in value {
                        first.push(p, *st, t);
                    }
                    if let Some(pct) = bar {
                        append_bar(
                            &mut first,
                            p,
                            *pct,
                            value_w - plain_w,
                            config.display.visuals,
                        );
                    }
                    out.push(first);
                } else {
                    let style = value.first().map(|v| v.1).unwrap_or(Style::PLAIN);
                    for (i, part) in wrap(&plain, value_w).iter().enumerate() {
                        if i == 0 {
                            first.push(p, style, part);
                            out.push(std::mem::take(&mut first));
                        } else {
                            let mut l = Line::new();
                            l.pad(label_w);
                            l.push(p, style, part);
                            out.push(l);
                        }
                    }
                }
            }
            Row::Text(t, st) => {
                for part in wrap(t, width) {
                    out.push(Line::styled(p, *st, &part));
                }
            }
            Row::Repo {
                name,
                stars,
                language,
                description,
            } => {
                let mut meta = Line::new();
                // ✶ is covered by common monospace fonts (★ often is not).
                let star = if icons { "\u{f005} " } else { "✶ " };
                meta.push(p, Style::fg(pal::YELLOW), star);
                meta.push(
                    p,
                    Style::fg(pal::FG),
                    &format!("{:>w$}", stars, w = stars_w),
                );
                if let Some(lang) = language {
                    meta.pad(2);
                    meta.push(p, Style::fg(language_color(lang)), "● ");
                    meta.push(p, Style::fg(pal::GRAY), lang);
                }
                let name_style = Style::fg(pal::FG).bold();
                if name_w + 2 + meta.width <= width {
                    let mut l = Line::styled(p, name_style, name);
                    l.pad_to(name_w + 2);
                    l.append(&meta);
                    out.push(l);
                } else {
                    for part in wrap(name, width) {
                        out.push(Line::styled(p, name_style, &part));
                    }
                    let mut l = Line::new();
                    l.pad(2);
                    l.append(&meta);
                    out.push(l);
                }
                if let Some(desc) = description {
                    for part in wrap(desc, width.saturating_sub(2)) {
                        let mut l = Line::new();
                        l.pad(2);
                        l.push(p, Style::fg(pal::GRAY), &part);
                        out.push(l);
                    }
                }
            }
        }
    }
}

/// Appends "  ━━━━━━──── 49%" when `room` allows, or " (49%)" otherwise.
fn append_bar(line: &mut Line, p: &Painter, pct: u8, room: usize, visuals: bool) {
    const BAR: usize = 10;
    let label = format!(" {}%", pct);
    if visuals && p.has_color() && room >= 2 + BAR + label.len() {
        let filled = (pct as usize * BAR + 50) / 100;
        let color = match pct {
            0..=59 => pal::GREEN,
            60..=84 => pal::YELLOW,
            _ => pal::RED,
        };
        line.pad(2);
        line.push(p, Style::fg(color), &"━".repeat(filled));
        line.push(p, Style::fg(pal::BG2), &"━".repeat(BAR - filled));
        line.push(p, Style::fg(pal::GRAY), &label);
    } else if room >= label.len() + 2 {
        line.push(p, Style::fg(pal::GRAY), &format!(" ({}%)", pct));
    }
}

pub const DEFAULT_SYSTEM_FIELDS: &[&str] = &[
    "os", "kernel", "uptime", "packages", "shell", "terminal", "wm", "cpu", "gpu", "memory", "disk",
];

fn system_section(s: &SystemInfo, config: &Config) -> Vec<Section> {
    let known = |v: &str| !v.is_empty() && v != "Unknown";
    let mut rows = Vec::new();
    let fields: Vec<&str> = match &config.display.system_fields {
        Some(f) => f.iter().map(String::as_str).collect(),
        None => DEFAULT_SYSTEM_FIELDS.to_vec(),
    };
    for field in fields {
        match field {
            "os" if known(&s.os_pretty) => {
                rows.push(Row::kv("OS", "os", format!("{} {}", s.os_pretty, s.arch)))
            }
            "host" | "hostname" if known(&s.hostname) => {
                rows.push(Row::kv("Host", "host", s.hostname.clone()))
            }
            "kernel" if known(&s.kernel) => {
                rows.push(Row::kv("Kernel", "kernel", s.kernel.clone()))
            }
            "uptime" if known(&s.uptime) => {
                rows.push(Row::kv("Uptime", "uptime", s.uptime.clone()))
            }
            "packages" if known(&s.packages) => {
                rows.push(Row::kv("Packages", "packages", s.packages.clone()))
            }
            "shell" if known(&s.shell) => rows.push(Row::kv("Shell", "shell", s.shell.clone())),
            "terminal" if known(&s.terminal) => {
                rows.push(Row::kv("Terminal", "terminal", s.terminal.clone()))
            }
            "wm" if known(&s.wm) => rows.push(Row::kv("WM", "wm", s.wm.clone())),
            "de" if known(&s.desktop_env) && s.desktop_env != s.wm => {
                rows.push(Row::kv("DE", "de", s.desktop_env.clone()))
            }
            "cpu" if known(&s.cpu) => rows.push(Row::kv("CPU", "cpu", s.cpu.clone())),
            "gpu" if known(&s.gpu) => rows.push(Row::kv("GPU", "gpu", s.gpu.clone())),
            "memory" | "ram" if s.ram_total > 0 => rows.push(Row::Kv {
                label: "Memory",
                icon: "memory",
                value: vec![(
                    format!("{} / {}", s.ram_used_str(), s.ram_total_str()),
                    Style::fg(pal::FG),
                )],
                bar: Some(system::percent(s.ram_used, s.ram_total)),
            }),
            "disk" if s.disk_total > 0 => rows.push(Row::Kv {
                label: "Disk (/)",
                icon: "disk",
                value: vec![(
                    format!("{} / {}", s.disk_used_str(), s.disk_total_str()),
                    Style::fg(pal::FG),
                )],
                bar: Some(system::percent(s.disk_used, s.disk_total)),
            }),
            "display" | "resolution" if known(&s.resolution) => {
                rows.push(Row::kv("Display", "display", s.resolution.clone()))
            }
            _ => {}
        }
    }
    if rows.is_empty() {
        return Vec::new();
    }
    vec![Section {
        title: "System",
        accent: pal::BLUE,
        rows,
    }]
}

fn github_section(profile: &GitHubProfile, input: &Input, today: NaiveDate) -> Section {
    let cfg = &input.config.profile;
    let fg = Style::fg(pal::FG);
    let gray = Style::fg(pal::GRAY);
    let mut rows = Vec::new();

    if cfg.show_followers || cfg.show_following {
        let mut value = Vec::new();
        if cfg.show_followers {
            value.push((thousands(profile.followers), fg));
        }
        if cfg.show_following {
            let text = format!("{} following", thousands(profile.following));
            if value.is_empty() {
                value.push((text, fg));
            } else {
                value.push((format!(" · {}", text), gray));
            }
        }
        rows.push(Row::Kv {
            label: "Followers",
            icon: "followers",
            value,
            bar: None,
        });
    }
    if cfg.show_public_repos {
        let mut value = vec![(thousands(profile.public_repos), fg)];
        if cfg.show_public_gists && profile.public_gists > 0 {
            value.push((
                format!(" · {} gists", thousands(profile.public_gists)),
                gray,
            ));
        }
        rows.push(Row::Kv {
            label: "Repos",
            icon: "repos",
            value,
            bar: None,
        });
    }
    if let Some(repos) = input.repos {
        let stars: u64 = repos.iter().map(|r| r.stargazers_count).sum();
        // One request returns at most 100 repos: mark the sum as partial.
        let partial = profile.public_repos as usize > repos.len() && repos.len() >= 100;
        let text = format!("{}{}", thousands(stars), if partial { "+" } else { "" });
        rows.push(Row::kv("Stars", "stars", text));
        let langs = top_languages(repos, 3);
        if !langs.is_empty() {
            let mut value = Vec::new();
            for (i, l) in langs.iter().enumerate() {
                if i > 0 {
                    value.push((" · ".to_string(), gray));
                }
                value.push((l.clone(), Style::fg(language_color(l))));
            }
            rows.push(Row::Kv {
                label: "Languages",
                icon: "languages",
                value,
                bar: None,
            });
        }
    }
    if let Some(c) = input.contributions {
        let (current, longest) = contributions::streaks(c, today);
        rows.push(Row::Kv {
            label: "Streak",
            icon: "streak",
            value: vec![
                (format!("{} days", current), fg),
                (format!(" · best {}", longest), gray),
            ],
            bar: None,
        });
    }
    if cfg.show_created_at {
        if let Some(joined) = profile.created_at.as_deref().and_then(format_joined) {
            rows.push(Row::kv("Joined", "joined", joined));
        }
    }
    Section {
        title: "GitHub",
        accent: pal::ORANGE,
        rows,
    }
}

fn repos_section(repos: &[RepoInfo], config: &Config) -> Section {
    let rows = repos
        .iter()
        .take(config.display.max_repos)
        .map(|r| Row::Repo {
            name: r.name.clone(),
            stars: r.stargazers_count,
            language: r.language.clone(),
            description: r
                .description
                .clone()
                .filter(|d| config.display.repo_descriptions && !d.trim().is_empty()),
        })
        .collect();
    Section {
        title: "Repositories",
        accent: pal::PURPLE,
        rows,
    }
}

fn build_contributions(
    data: &ContributionData,
    p: &Painter,
    width: usize,
    max_weeks: usize,
    today: NaiveDate,
) -> Vec<Line> {
    let grid = contributions::render_grid(data, p, width, max_weeks);
    if grid.is_empty() {
        return grid;
    }
    // "Contributions  3,052 in the last year · streak 4d · best 9d" on one
    // line when it fits; the summary wraps below the title otherwise.
    let mut head = Line::styled(p, Style::fg(pal::GREEN).bold(), "Contributions");
    let room = width.saturating_sub(head.width + 2);
    let inline = contributions::summary(data, p, room, today);
    let mut lines = Vec::with_capacity(grid.len() + 2);
    if inline.len() == 1 && inline[0].text.contains("in the last year") {
        head.pad(2);
        head.append(&inline[0]);
        lines.push(head);
    } else {
        lines.push(head);
        lines.extend(contributions::summary(data, p, width, today));
    }
    lines.extend(grid);
    lines
}

/// Most common primary languages across the user's own repositories.
pub fn top_languages(repos: &[RepoInfo], n: usize) -> Vec<String> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for lang in repos.iter().filter_map(|r| r.language.as_deref()) {
        match counts.iter_mut().find(|(l, _)| *l == lang) {
            Some(entry) => entry.1 += 1,
            None => counts.push((lang, 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    counts
        .into_iter()
        .take(n)
        .map(|(l, _)| l.to_string())
        .collect()
}

/// GitHub's language colors, mapped onto the closest Gruvbox accent.
pub fn language_color(lang: &str) -> Rgb {
    match lang {
        "Rust" | "Java" | "Swift" | "Astro" | "HTML" => pal::ORANGE,
        "Python" | "TypeScript" | "Lua" | "Nix" | "Dockerfile" | "PowerShell" => pal::BLUE,
        "Shell" | "Vim Script" | "Vue" | "Makefile" => pal::GREEN,
        "JavaScript" | "Zig" | "Svelte" => pal::YELLOW,
        "Go" | "Dart" | "Kotlin" | "CMake" => pal::AQUA,
        "C#" | "C++" | "CSS" | "PHP" | "Elixir" | "Haskell" | "SCSS" => pal::PURPLE,
        "Ruby" | "Scala" | "Jupyter Notebook" => pal::RED,
        _ => pal::GRAY,
    }
}

fn format_joined(created_at: &str) -> Option<String> {
    let date = NaiveDate::parse_from_str(created_at.get(..10)?, "%Y-%m-%d").ok()?;
    Some(date.format("%b %Y").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{ContributionDay, ContributionWeek};
    use crate::terminal::ColorSupport;

    fn profile() -> GitHubProfile {
        GitHubProfile {
            login: "averyveryveryverylongusername-on-github".into(),
            name: Some("Someone With An Extremely Long Display Name Indeed".into()),
            bio: Some(
                "Building small, fast tools for the terminal. Rust, Linux and shell scripts."
                    .into(),
            ),
            avatar_url: String::new(),
            followers: 1234,
            following: 56,
            public_repos: 42,
            location: Some("Lima, Peru".into()),
            company: None,
            blog: Some("https://example.com".into()),
            twitter_username: None,
            created_at: Some("2021-03-14T10:00:00Z".into()),
            public_gists: 3,
            hireable: None,
        }
    }

    fn repos() -> Vec<RepoInfo> {
        vec![
            RepoInfo {
                name: "a-repository-with-a-really-long-name-for-testing".into(),
                stargazers_count: 1021,
                language: Some("Rust".into()),
                description: Some("desc".into()),
                fork: false,
                archived: false,
            },
            RepoInfo {
                name: "dotfiles".into(),
                stargazers_count: 12,
                language: Some("Shell".into()),
                description: None,
                fork: false,
                archived: false,
            },
        ]
    }

    fn system() -> SystemInfo {
        SystemInfo {
            os_pretty: "Arch Linux".into(),
            arch: "x86_64".into(),
            kernel: "6.12.10-arch1-1".into(),
            hostname: "box".into(),
            cpu: "AMD Ryzen 9 7950X3D With A Very Long Brand String Used For Wrapping (32)".into(),
            gpu: "NVIDIA GeForce RTX 4090".into(),
            ram_used: 8 << 30,
            ram_total: 32 << 30,
            disk_used: 100 << 30,
            disk_total: 500 << 30,
            shell: "zsh".into(),
            terminal: "kitty".into(),
            desktop_env: "Hyprland".into(),
            wm: "Hyprland".into(),
            resolution: "2560x1440".into(),
            uptime: "1h 2m".into(),
            packages: "1200 (pacman)".into(),
        }
    }

    fn contributions() -> ContributionData {
        let start = NaiveDate::from_ymd_opt(2024, 12, 1).unwrap();
        let mut weeks = Vec::new();
        for w in 0..53 {
            let days = (0..7)
                .map(|d| {
                    let date = start + chrono::Duration::days(w * 7 + d);
                    ContributionDay {
                        date: date.format("%Y-%m-%d").to_string(),
                        count: ((w + d) % 5) as u32,
                        level: ((w + d) % 5) as u8,
                    }
                })
                .collect();
            weeks.push(ContributionWeek { days });
        }
        ContributionData { weeks, total: 777 }
    }

    fn frame(cols: usize, rows: usize, painter: Painter) -> Frame {
        Frame {
            cols,
            rows,
            painter,
            cell_aspect: 2.0,
            fit_height: false,
            today: NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
        }
    }

    fn render_at(cols: usize, rows: usize, painter: Painter, with_avatar: bool) -> String {
        let cfg = Config::default();
        let (prof, rep, sys, con) = (profile(), repos(), system(), contributions());
        let input = Input {
            config: &cfg,
            username: "fallback",
            system: Some(&sys),
            profile: Some(&prof),
            repos: Some(&rep),
            contributions: Some(&con),
            has_avatar: with_avatar,
            remote_note: None,
        };
        render(&input, &frame(cols, rows, painter), &mut |c, r| {
            Some(AvatarBlock::Text(AvatarArt {
                lines: vec!["#".repeat(c); r],
            }))
        })
    }

    #[test]
    fn no_line_exceeds_terminal_width() {
        for painter in [Painter::new(ColorSupport::TrueColor), Painter::plain()] {
            for cols in [20, 30, 40, 50, 60, 70, 80, 100, 120, 160, 220] {
                let out = render_at(cols, 50, painter, true);
                for line in out.lines() {
                    assert!(
                        display_width(line) <= cols,
                        "cols={} width={} line={:?}",
                        cols,
                        display_width(line),
                        line
                    );
                }
            }
        }
    }

    #[test]
    fn long_names_are_never_truncated() {
        for (cols, avatar) in [(30, true), (60, true), (80, true), (140, false)] {
            let out = render_at(cols, 50, Painter::plain(), avatar);
            // Drop the fake '#' avatar so wrapped names join back up.
            let squashed: String = out
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '#')
                .collect();
            for needle in [
                "averyveryveryverylongusername-on-github",
                "a-repository-with-a-really-long-name-for-testing",
                "SomeoneWithAnExtremelyLongDisplayNameIndeed",
            ] {
                assert!(
                    squashed.contains(needle),
                    "cols={} missing {}",
                    cols,
                    needle
                );
            }
            assert!(!out.contains("..."), "cols={}", cols);
        }
    }

    #[test]
    fn layout_adapts_to_width() {
        // Wide: avatar + two info columns side by side.
        let wide = render_at(160, 50, Painter::plain(), true);
        let sys_line = wide.lines().find(|l| l.contains("System")).unwrap();
        assert!(sys_line.contains("GitHub"), "{}", sys_line);
        assert!(sys_line.starts_with(" #"));
        // Medium: avatar + one column.
        let mid = render_at(90, 50, Painter::plain(), true);
        assert!(mid.lines().any(|l| l.starts_with(" #")));
        assert!(!mid
            .lines()
            .any(|l| l.contains("System") && l.contains("GitHub")));
        // Narrow: no avatar at all.
        let narrow = render_at(50, 50, Painter::plain(), true);
        assert!(!narrow.contains('#'));
        assert!(narrow.contains("System"));
    }

    #[test]
    fn prefers_two_columns_over_a_wider_avatar() {
        let out = render_at(120, 50, Painter::plain(), true);
        let sys_line = out.lines().find(|l| l.contains("System")).unwrap();
        assert!(sys_line.contains("GitHub"), "{}", sys_line);
        assert!(sys_line.starts_with(" #"));
    }

    #[test]
    fn avatar_never_exceeds_terminal_height() {
        let out = render_at(200, 12, Painter::plain(), true);
        let avatar_rows = out.lines().filter(|l| l.starts_with(" #")).count();
        assert!(avatar_rows <= 12 - 2 || avatar_rows == MIN_AVATAR_ROWS);
    }

    #[test]
    fn plain_painter_emits_no_escapes() {
        let out = render_at(120, 50, Painter::plain(), true);
        assert!(!out.contains('\x1b'));
        assert!(out.contains("Contributions"));
        assert!(out.contains("777 contributions in the last year"));
    }

    #[test]
    fn fit_height_drops_contributions_on_short_terminals() {
        let cfg = Config::default();
        let (sys, con) = (system(), contributions());
        let input = Input {
            config: &cfg,
            username: "u",
            system: Some(&sys),
            profile: None,
            repos: None,
            contributions: Some(&con),
            has_avatar: false,
            remote_note: Some("loading"),
        };
        let mut f = frame(100, 18, Painter::plain());
        f.fit_height = true;
        let out = render(&input, &f, &mut |_, _| None);
        assert!(!out.contains("Contributions"));
        assert!(out.contains("loading"));
        f.rows = 60;
        let out = render(&input, &f, &mut |_, _| None);
        assert!(out.contains("Contributions"));
    }

    #[test]
    fn image_avatar_reserves_rows_and_uses_cursor_movement() {
        let cfg = Config::default();
        let sys = system();
        let input = Input {
            config: &cfg,
            username: "u",
            system: Some(&sys),
            profile: None,
            repos: None,
            contributions: None,
            has_avatar: true,
            remote_note: None,
        };
        let mut boxed = (0, 0);
        let out = render(
            &input,
            &frame(120, 40, Painter::new(ColorSupport::TrueColor)),
            &mut |c, r| {
                boxed = (c, r);
                Some(AvatarBlock::Image {
                    escape: "<IMG>".into(),
                })
            },
        );
        let (c, r) = boxed;
        assert!(c >= 4 && r >= MIN_AVATAR_ROWS);
        // N rows are reserved, the cursor goes up N, the image is drawn from
        // a saved position, and exactly N rows (+ trailing blank) follow.
        let (before, after) = out.split_once("\x1b[").unwrap();
        let up: usize = after.split_once('A').unwrap().0.parse().unwrap();
        assert!(up >= r);
        assert_eq!(before.matches('\n').count(), 1 + up);
        assert!(out.contains(&format!("\x1b[{}A\x1b7\x1b[1C<IMG>\x1b8", up)));
        let tail = out.split_once("<IMG>\x1b8").unwrap().1;
        assert_eq!(tail.matches('\n').count(), up + 1);
        assert!(out.contains(&format!("\x1b[{}C", MARGIN + c + GAP)));
        // The image area is skipped with cursor movement, never overwritten.
        assert!(!out.contains(&" ".repeat(c)));
    }

    #[test]
    fn language_stats_are_counted() {
        let mut r = repos();
        r.push(RepoInfo {
            name: "x".into(),
            stargazers_count: 0,
            language: Some("Shell".into()),
            description: None,
            fork: false,
            archived: false,
        });
        assert_eq!(top_languages(&r, 3), vec!["Shell", "Rust"]);
        assert_eq!(
            format_joined("2021-03-14T10:00:00Z").as_deref(),
            Some("Mar 2021")
        );
    }
}
