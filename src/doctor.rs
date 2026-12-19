//! `ghfetch --doctor`: explains what ghfetch detected and why.

use crate::config::{self, Config};
use crate::startup::Skip;
use crate::terminal::{AvatarMode, Capabilities, ColorSupport, ProtocolChoice};

fn color_name(c: ColorSupport) -> &'static str {
    match c {
        ColorSupport::TrueColor => "truecolor (24-bit)",
        ColorSupport::Color256 => "256 colors",
        ColorSupport::Color16 => "16 colors",
        ColorSupport::Ascii => "none",
    }
}

pub fn avatar_mode_name(m: AvatarMode) -> String {
    match m {
        AvatarMode::Image(p) => format!("inline image ({})", p.name()),
        AvatarMode::Blocks(c) => format!("half-block text, {}", color_name(c)),
        AvatarMode::Ascii => "ASCII characters".to_string(),
    }
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

pub fn report(
    caps: &Capabilities,
    choice: ProtocolChoice,
    mode: AvatarMode,
    config: &Config,
    icons: &crate::icons::Decision,
    startup: Result<(), Skip>,
) -> Vec<(&'static str, String)> {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| "-".into());
    let native = caps.image.map(|p| p.name()).unwrap_or("none");
    let requested = match choice {
        ProtocolChoice::Auto => "auto".to_string(),
        ProtocolChoice::Force(p) => format!("{} (forced)", p.name()),
        ProtocolChoice::Blocks => "blocks (forced)".to_string(),
        ProtocolChoice::Ascii => "ascii (forced)".to_string(),
    };
    let cell = match caps.cell_px {
        Some((w, h)) => format!("{}x{} px", w, h),
        None => "unknown (terminal does not report pixel size)".to_string(),
    };
    let config_path = config::config_path()
        .map(|p| {
            let state = if p.exists() { "" } else { " (not created)" };
            format!("{}{}", p.display(), state)
        })
        .unwrap_or_else(|| "-".into());
    let mut notes = Vec::new();
    if !caps.is_tty {
        notes.push("stdout is not a terminal: no colors, icons or graphics are emitted");
    }
    if !caps.ansi {
        notes.push("the terminal takes no escape sequences (TERM=dumb or a legacy console)");
    } else if caps.color == ColorSupport::Ascii && choice == ProtocolChoice::Auto {
        notes.push("colors are off (NO_COLOR or TERM), so auto mode draws no images");
    }
    if caps.multiplexer.is_some() && choice == ProtocolChoice::Auto {
        notes.push("inside a multiplexer auto mode uses text (graphics need passthrough)");
    }
    if caps.cell_px.is_none() {
        notes.push("sixel needs the cell pixel size, so it is disabled here");
    }

    let mut rows = vec![
        ("version", env!("CARGO_PKG_VERSION").to_string()),
        ("stdout is a tty", yes_no(caps.is_tty).to_string()),
        ("terminal", caps.kind.name().to_string()),
        ("TERM", env("TERM")),
        ("TERM_PROGRAM", env("TERM_PROGRAM")),
        ("COLORTERM", env("COLORTERM")),
        ("size", format!("{} x {} cells", caps.cols, caps.rows)),
        ("cell size", cell),
        ("color", color_name(caps.color).to_string()),
        (
            "characters",
            if caps.unicode { "unicode" } else { "ascii" }.to_string(),
        ),
        (
            "multiplexer",
            caps.multiplexer.unwrap_or("none").to_string(),
        ),
        ("ssh session", yes_no(caps.ssh).to_string()),
        ("native protocol", native.to_string()),
        ("requested", requested),
        ("avatar renderer", avatar_mode_name(mode)),
        ("icons", icons.describe()),
        ("config", config_path),
        ("cache", config.cache.cache_dir.clone()),
        ("github token", config.token_source.to_string()),
        ("startup hooks", {
            let hooks = crate::integration::installed_shells();
            if hooks.is_empty() {
                "none installed (ghfetch --install-startup)".to_string()
            } else {
                hooks
                    .iter()
                    .map(|(s, p)| format!("{} ({})", s.name(), p))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }),
        (
            "startup enabled",
            yes_no(config.startup.enabled).to_string(),
        ),
        (
            "startup here",
            match startup {
                Ok(()) => "would run".to_string(),
                Err(skip) => format!("skipped: {}", skip.reason()),
            },
        ),
    ];
    for n in notes {
        rows.push(("note", n.to_string()));
    }
    rows
}

pub fn print(
    caps: &Capabilities,
    choice: ProtocolChoice,
    mode: AvatarMode,
    config: &Config,
    icons: &crate::icons::Decision,
    startup: Result<(), Skip>,
) {
    println!("ghfetch doctor");
    for (k, v) in report(caps, choice, mode, config, icons, startup) {
        println!("  {:<18} {}", k, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::{ImageProtocol, TerminalKind};

    #[test]
    fn report_explains_renderer_and_fallbacks() {
        let caps = Capabilities {
            is_tty: true,
            cols: 100,
            rows: 30,
            cell_px: None,
            color: ColorSupport::TrueColor,
            ansi: true,
            unicode: true,
            kind: TerminalKind::Foot,
            image: Some(ImageProtocol::Sixel),
            multiplexer: Some("tmux"),
            ssh: false,
        };
        let rows = report(
            &caps,
            ProtocolChoice::Auto,
            AvatarMode::Blocks(ColorSupport::TrueColor),
            &Config::default(),
            &crate::icons::Decision::NoFont,
            Err(Skip::Ssh),
        );
        let get = |k: &str| rows.iter().find(|(key, _)| *key == k).unwrap().1.clone();
        assert_eq!(get("terminal"), "foot");
        assert_eq!(get("native protocol"), "sixel");
        assert!(get("startup here").starts_with("skipped: SSH"));
        assert!(get("avatar renderer").starts_with("half-block"));
        assert_eq!(get("icons"), "off: no Nerd Font installed");
        assert_eq!(rows.iter().filter(|(k, _)| *k == "note").count(), 2);
        assert_eq!(
            avatar_mode_name(AvatarMode::Image(ImageProtocol::Kitty)),
            "inline image (kitty)"
        );
    }
}
