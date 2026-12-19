//! Label icons.
//!
//! Icons are Nerd Font glyphs. Whether the terminal can draw them cannot be
//! asked, so `auto` uses a passive heuristic: a Nerd Font must be installed
//! (terminals fall back to it through fontconfig even when it is not the
//! main font), and the session must be local and able to draw Unicode.
//! Without icons the labels are simply shown on their own.
//!
//! Termux is different: it draws everything with one font,
//! `~/.termux/font.ttf`, and has no fallback, so only that file counts.

use std::path::{Path, PathBuf};

/// `icons` setting: auto, nerd or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconMode {
    Auto,
    Nerd,
    None,
}

impl IconMode {
    pub fn parse(s: &str) -> Option<IconMode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Some(IconMode::Auto),
            "nerd" | "nerd-font" | "nerdfont" | "on" | "true" => Some(IconMode::Nerd),
            "none" | "off" | "false" | "no" => Some(IconMode::None),
            _ => None,
        }
    }
}

/// Why icons are on or off (for `--doctor`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Forced(bool),
    Font(PathBuf),
    NoFont,
    Unsupported(&'static str),
}

impl Decision {
    pub fn enabled(&self) -> bool {
        matches!(self, Decision::Forced(true) | Decision::Font(_))
    }

    pub fn describe(&self) -> String {
        match self {
            Decision::Forced(true) => "nerd font (forced)".into(),
            Decision::Forced(false) => "off (icons = \"none\")".into(),
            Decision::Font(p) => format!(
                "nerd font ({})",
                p.file_name().map_or_else(
                    || p.display().to_string(),
                    |f| f.to_string_lossy().into_owned()
                )
            ),
            Decision::NoFont => "off: no Nerd Font installed".into(),
            Decision::Unsupported(why) => format!("off: {}", why),
        }
    }
}

/// Decides whether to draw icons. `find_font` is only called when needed.
pub fn resolve(
    mode: IconMode,
    term: Option<&str>,
    ssh: bool,
    find_font: impl FnOnce() -> Option<PathBuf>,
) -> Decision {
    match mode {
        IconMode::Nerd => return Decision::Forced(true),
        IconMode::None => return Decision::Forced(false),
        IconMode::Auto => {}
    }
    match term {
        Some("dumb") => return Decision::Unsupported("dumb terminal"),
        // Windows consoles have no TERM.
        None | Some("") if !cfg!(windows) => return Decision::Unsupported("dumb terminal"),
        Some("linux") => return Decision::Unsupported("Linux console"),
        _ => {}
    }
    if ssh {
        // The fonts that matter are on the client, not on this machine.
        return Decision::Unsupported("SSH session");
    }
    if cfg!(windows) {
        // Windows terminals do not fall back to any installed font for
        // missing glyphs, so an installed Nerd Font proves nothing.
        return Decision::Unsupported("console font unknown on Windows (set icons = \"nerd\")");
    }
    match find_font() {
        Some(p) => Decision::Font(p),
        None => Decision::NoFont,
    }
}

/// Applies the configuration (`icons`, or the older `nerd_font_icons`) to
/// the current terminal.
pub fn decide(
    display: &crate::config::DisplayConfig,
    ssh: bool,
    unicode: bool,
    tty: bool,
) -> Decision {
    let mode = match IconMode::parse(&display.icons) {
        Some(IconMode::Auto) | None if display.nerd_font_icons => IconMode::Nerd,
        Some(m) => m,
        None => IconMode::Auto,
    };
    if mode == IconMode::Auto && !unicode {
        return Decision::Unsupported("ASCII-only output");
    }
    if mode == IconMode::Auto && !tty {
        // Piped or redirected: whatever reads it may lack the font.
        return Decision::Unsupported("output is not a terminal");
    }
    let env = |k: &str| std::env::var(k).ok();
    let home = dirs::home_dir();
    resolve(mode, env("TERM").as_deref(), ssh, || {
        if crate::platform::is_termux(&env) {
            let font = home?.join(".termux/font.ttf");
            return font_is_nerd(&font).then_some(font);
        }
        find_nerd_font(&font_dirs(&env, home.as_deref()))
    })
}

/// Whether a TrueType/OpenType font names itself a Nerd Font. Only the
/// table directory and the `name` table are read, not the glyphs.
pub fn font_is_nerd(path: &Path) -> bool {
    name_table(path).is_some_and(|t| {
        let ascii = t.windows(4).any(|w| w.eq_ignore_ascii_case(b"nerd"));
        // Windows-platform names are UTF-16BE.
        let utf16 = t
            .windows(8)
            .any(|w| w.eq_ignore_ascii_case(b"\0N\0e\0r\0d"));
        ascii || utf16
    })
}

fn name_table(path: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    f.read_exact(&mut head).ok()?;
    let tables = u16::from_be_bytes([head[4], head[5]]) as usize;
    if tables == 0 || tables > 256 {
        return None; // not an sfnt font (or a collection)
    }
    let mut dir = vec![0u8; tables * 16];
    f.read_exact(&mut dir).ok()?;
    let rec = dir.chunks(16).find(|r| &r[..4] == b"name")?;
    let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
    let (offset, len) = (be32(&rec[8..12]), be32(&rec[12..16]));
    if len > 1 << 20 {
        return None;
    }
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut table = vec![0u8; len as usize];
    f.read_exact(&mut table).ok()?;
    Some(table)
}

/// Font directories to search, most specific first.
pub fn font_dirs(env: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match env("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(d) => dirs.push(PathBuf::from(d).join("fonts")),
        None => {
            if let Some(h) = home {
                dirs.push(h.join(".local/share/fonts"));
            }
        }
    }
    if let Some(h) = home {
        dirs.push(h.join(".fonts"));
        dirs.push(h.join("Library/Fonts"));
    }
    let data_dirs = env("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for d in data_dirs.split(':').filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(d).join("fonts"));
    }
    dirs.push(PathBuf::from("/Library/Fonts"));
    dirs.dedup();
    dirs
}

/// First font file whose name marks it as a Nerd Font. Only reads
/// directory listings (a few hundred entries, well under a millisecond).
pub fn find_nerd_font(dirs: &[PathBuf]) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize) -> Option<PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let name = entry.file_name();
            let lower = name.to_string_lossy().to_ascii_lowercase();
            let ty = entry.file_type().ok()?;
            if ty.is_dir() {
                if depth > 0 {
                    if let Some(found) = walk(&entry.path(), depth - 1) {
                        return Some(found);
                    }
                }
            } else if lower.contains("nerd")
                && [".ttf", ".otf", ".ttc", ".woff2"]
                    .iter()
                    .any(|ext| lower.ends_with(ext))
            {
                return Some(entry.path());
            }
        }
        None
    }
    dirs.iter().find_map(|d| walk(d, 3))
}

/// Nerd Font glyph for a label key. Font Awesome and Octicons code points
/// are the same in Nerd Fonts v2 and v3; the GPU and memory glyphs need v3.
pub fn glyph(key: &str) -> &'static str {
    match key {
        "os" => "\u{f17c}",
        "host" => "\u{f109}",
        "kernel" => "\u{f013}",
        "uptime" => "\u{f017}",
        "packages" => "\u{f187}",
        "shell" => "\u{f120}",
        "terminal" => "\u{e795}",
        "wm" | "de" => "\u{f2d2}",
        "cpu" => "\u{f2db}",
        "gpu" => "\u{f08ae}",
        "memory" => "\u{f035b}",
        "disk" => "\u{f0a0}",
        "display" => "\u{f26c}",
        "followers" => "\u{f0c0}",
        "repos" => "\u{f401}",
        "stars" => "\u{f005}",
        "languages" => "\u{f121}",
        "streak" => "\u{f06d}",
        "joined" => "\u{f073}",
        "system" => "\u{f108}",
        "github" => "\u{f09b}",
        "repositories" => "\u{f02d}",
        "contributions" => "\u{f080}",
        _ => "\u{f111}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse() {
        assert_eq!(IconMode::parse("auto"), Some(IconMode::Auto));
        assert_eq!(IconMode::parse("Nerd"), Some(IconMode::Nerd));
        assert_eq!(IconMode::parse("none"), Some(IconMode::None));
        assert_eq!(IconMode::parse("emoji"), None);
    }

    #[test]
    fn auto_needs_a_local_capable_terminal_and_a_font() {
        let font = || Some(PathBuf::from("/f/JetBrainsMonoNerdFont-Regular.ttf"));
        let none = || None;
        // Windows never guesses from installed fonts.
        assert_eq!(
            resolve(IconMode::Auto, Some("xterm-kitty"), false, font).enabled(),
            !cfg!(windows)
        );
        if !cfg!(windows) {
            assert_eq!(
                resolve(IconMode::Auto, Some("foot"), false, none),
                Decision::NoFont
            );
        }
        for (term, ssh) in [(Some("linux"), false), (Some("dumb"), false), (None, false)] {
            assert!(!resolve(IconMode::Auto, term, ssh, font).enabled());
        }
        assert!(!resolve(IconMode::Auto, Some("xterm-256color"), true, font).enabled());
        // Explicit settings win, without scanning fonts.
        let panics = || -> Option<PathBuf> { panic!("must not scan") };
        assert!(resolve(IconMode::Nerd, Some("linux"), true, panics).enabled());
        assert!(!resolve(IconMode::None, Some("kitty"), false, panics).enabled());
    }

    #[test]
    fn legacy_flag_and_explicit_setting() {
        let mut d = crate::config::DisplayConfig {
            icons: "none".into(),
            nerd_font_icons: true,
            ..Default::default()
        };
        assert_eq!(decide(&d, false, true, true), Decision::Forced(false));
        d.icons = "auto".into();
        assert_eq!(decide(&d, true, true, true), Decision::Forced(true));
        assert_eq!(decide(&d, false, true, false), Decision::Forced(true));
        // ASCII output turns auto icons off, an explicit choice still wins.
        d.nerd_font_icons = false;
        assert_eq!(
            decide(&d, false, false, true),
            Decision::Unsupported("ASCII-only output")
        );
        assert_eq!(
            decide(&d, false, true, false),
            Decision::Unsupported("output is not a terminal")
        );
        d.icons = "nerd".into();
        assert_eq!(decide(&d, false, false, false), Decision::Forced(true));
    }

    #[test]
    fn finds_nerd_fonts_in_nested_dirs() {
        let root = std::env::temp_dir().join(format!("ghfetch-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/TTF")).unwrap();
        std::fs::write(root.join("a/TTF/DejaVuSansMono.ttf"), b"").unwrap();
        assert_eq!(find_nerd_font(std::slice::from_ref(&root)), None);
        std::fs::write(root.join("a/TTF/JetBrainsMonoNerdFont-Regular.ttf"), b"").unwrap();
        std::fs::write(root.join("a/TTF/nerd-notes.txt"), b"").unwrap();
        let found = find_nerd_font(&[PathBuf::from("/nonexistent"), root.clone()]).unwrap();
        assert!(found.ends_with("JetBrainsMonoNerdFont-Regular.ttf"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A minimal sfnt file: one `name` table holding `name` as UTF-16BE.
    fn fake_font(path: &Path, name: &str) {
        let table: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        let mut f = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
        f.extend_from_slice(b"name");
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&(28u32).to_be_bytes());
        f.extend_from_slice(&(table.len() as u32).to_be_bytes());
        f.extend_from_slice(&table);
        std::fs::write(path, f).unwrap();
    }

    #[test]
    fn reads_the_font_name_from_the_name_table() {
        let dir = std::env::temp_dir().join(format!("ghfetch-ttf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let nerd = dir.join("font.ttf");
        fake_font(&nerd, "JetBrainsMono Nerd Font");
        assert!(font_is_nerd(&nerd));
        let plain = dir.join("plain.ttf");
        fake_font(&plain, "DejaVu Sans Mono");
        assert!(!font_is_nerd(&plain));
        // Missing, empty or garbage files are simply "not a Nerd Font".
        std::fs::write(dir.join("junk.ttf"), b"nerd, but not a font").unwrap();
        assert!(!font_is_nerd(&dir.join("junk.ttf")));
        assert!(!font_is_nerd(&dir.join("missing.ttf")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn font_dirs_follow_xdg() {
        let env = |k: &str| match k {
            "XDG_DATA_HOME" => Some("/x/data".to_string()),
            "XDG_DATA_DIRS" => Some("/nix/share:/usr/share".to_string()),
            _ => None,
        };
        let dirs = font_dirs(&env, Some(Path::new("/home/u")));
        assert_eq!(dirs[0], PathBuf::from("/x/data/fonts"));
        assert!(dirs.contains(&PathBuf::from("/nix/share/fonts")));
        assert!(dirs.contains(&PathBuf::from("/home/u/.fonts")));
        let defaults = font_dirs(&|_| None, Some(Path::new("/home/u")));
        assert_eq!(defaults[0], PathBuf::from("/home/u/.local/share/fonts"));
        assert!(defaults.contains(&PathBuf::from("/usr/share/fonts")));
    }

    #[test]
    fn every_glyph_is_a_single_cell() {
        for key in ["os", "cpu", "gpu", "memory", "github", "unknown"] {
            assert_eq!(crate::theme::display_width(glyph(key)), 1, "{}", key);
        }
    }
}
