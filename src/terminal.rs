//! Terminal capability detection.
//!
//! Detection is passive: it only looks at environment variables, the process
//! tree and `TIOCGWINSZ`. ghfetch never writes queries to the terminal and
//! waits for replies, so it cannot leave garbage in the shell's input buffer
//! or hang on terminals that do not answer.
//!
//! Image protocol support (what each terminal actually implements):
//!
//! | terminal  | kitty graphics | sixel | iTerm2 inline |
//! |-----------|----------------|-------|---------------|
//! | kitty     | yes            | no    | no            |
//! | Ghostty   | yes            | no    | no            |
//! | WezTerm   | opt-in config  | yes   | yes           |
//! | foot      | no             | yes   | no            |
//! | Konsole   | partial        | yes   | no            |
//! | iTerm2    | no             | yes   | yes           |
//! | Alacritty | no             | no    | no            |
//!
//! Auto mode picks a protocol only for terminals in this table that are known
//! to support it out of the box (Konsole from 22.04, the first release with
//! sixel). Everything else falls back to text, including terminals whose
//! newest versions gained an image protocol that cannot be confirmed
//! without querying the terminal (Windows Terminal, Termux, VTE).
//!
//! The terminal's name only seeds the defaults: the color depth also
//! follows `COLORTERM`, `TERM` and `NO_COLOR`, Windows consoles must accept
//! VT processing, sixel needs the cell size in pixels, and the character
//! set follows the locale (see [`detect_unicode`]).

use crate::platform;

use crate::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSupport {
    TrueColor,
    Color256,
    Color16,
    Ascii,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageProtocol {
    Kitty,
    Sixel,
    Iterm2,
}

impl ImageProtocol {
    pub fn name(self) -> &'static str {
        match self {
            ImageProtocol::Kitty => "kitty",
            ImageProtocol::Sixel => "sixel",
            ImageProtocol::Iterm2 => "iterm2",
        }
    }
}

/// What the user asked for (`--image-protocol` / `display.image_protocol`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolChoice {
    Auto,
    Force(ImageProtocol),
    /// Colored half-block text, never an inline image.
    Blocks,
    Ascii,
}

impl ProtocolChoice {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => ProtocolChoice::Auto,
            "kitty" => ProtocolChoice::Force(ImageProtocol::Kitty),
            "sixel" => ProtocolChoice::Force(ImageProtocol::Sixel),
            "iterm2" | "iterm" => ProtocolChoice::Force(ImageProtocol::Iterm2),
            "blocks" | "none" | "text" => ProtocolChoice::Blocks,
            "ascii" => ProtocolChoice::Ascii,
            _ => return None,
        })
    }
}

/// How the avatar will actually be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarMode {
    Image(ImageProtocol),
    Blocks(ColorSupport),
    Ascii,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKind {
    Kitty,
    Ghostty,
    WezTerm,
    Foot,
    Alacritty,
    Konsole,
    ITerm2,
    AppleTerminal,
    VsCode,
    Vte,
    Xterm,
    WindowsTerminal,
    /// The classic Windows console host (conhost), with VT processing on.
    WindowsConsole,
    ConEmu,
    Termux,
    GnomeTerminal,
    /// The Linux virtual console (TERM=linux): 16 colors, a small font.
    LinuxConsole,
    Unknown,
}

impl TerminalKind {
    pub fn name(self) -> &'static str {
        match self {
            TerminalKind::Kitty => "kitty",
            TerminalKind::Ghostty => "Ghostty",
            TerminalKind::WezTerm => "WezTerm",
            TerminalKind::Foot => "foot",
            TerminalKind::Alacritty => "Alacritty",
            TerminalKind::Konsole => "Konsole",
            TerminalKind::ITerm2 => "iTerm2",
            TerminalKind::AppleTerminal => "Terminal.app",
            TerminalKind::VsCode => "VS Code",
            TerminalKind::Vte => "VTE-based",
            TerminalKind::Xterm => "xterm",
            TerminalKind::WindowsTerminal => "Windows Terminal",
            TerminalKind::WindowsConsole => "Windows Console",
            TerminalKind::ConEmu => "ConEmu",
            TerminalKind::Termux => "Termux",
            TerminalKind::GnomeTerminal => "GNOME Terminal",
            TerminalKind::LinuxConsole => "Linux console",
            TerminalKind::Unknown => "unknown",
        }
    }

    /// The protocol this terminal family implements (see the table above);
    /// [`image_support`] also checks the version where that matters.
    pub fn native_image_protocol(self) -> Option<ImageProtocol> {
        match self {
            TerminalKind::Kitty | TerminalKind::Ghostty => Some(ImageProtocol::Kitty),
            TerminalKind::WezTerm | TerminalKind::ITerm2 => Some(ImageProtocol::Iterm2),
            TerminalKind::Foot | TerminalKind::Konsole => Some(ImageProtocol::Sixel),
            _ => None,
        }
    }
}

/// Everything ghfetch knows about the output terminal.
#[derive(Debug, Clone)]
pub struct Capabilities {
    pub is_tty: bool,
    pub cols: usize,
    pub rows: usize,
    /// Size of one character cell in pixels, when the terminal reports it.
    pub cell_px: Option<(u16, u16)>,
    pub color: ColorSupport,
    /// Whether cursor movement and erase sequences are understood (false
    /// for TERM=dumb and Windows consoles without VT processing).
    pub ansi: bool,
    /// Whether non-ASCII characters (box drawing, blocks, bullets) show.
    pub unicode: bool,
    pub kind: TerminalKind,
    /// Image protocol auto mode may use here.
    pub image: Option<ImageProtocol>,
    pub multiplexer: Option<&'static str>,
    pub ssh: bool,
}

impl Capabilities {
    /// Height / width ratio of a cell (2.0 when unknown, the usual value).
    pub fn cell_aspect(&self) -> f64 {
        match self.cell_px {
            Some((w, h)) if w > 0 && h > 0 => h as f64 / w as f64,
            _ => 2.0,
        }
    }
}

pub type EnvFn<'a> = &'a dyn Fn(&str) -> Option<String>;

fn has(env: EnvFn, key: &str) -> bool {
    env(key).is_some_and(|v| !v.is_empty())
}

pub fn detect_kind(env: EnvFn, ancestors: &[String]) -> TerminalKind {
    let term = env("TERM").unwrap_or_default();
    let program = env("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();

    if has(env, "KITTY_WINDOW_ID") || term == "xterm-kitty" {
        return TerminalKind::Kitty;
    }
    if program == "ghostty" || term == "xterm-ghostty" || has(env, "GHOSTTY_RESOURCES_DIR") {
        return TerminalKind::Ghostty;
    }
    if program == "wezterm" || has(env, "WEZTERM_EXECUTABLE") {
        return TerminalKind::WezTerm;
    }
    if program == "iterm.app" || has(env, "ITERM_SESSION_ID") {
        return TerminalKind::ITerm2;
    }
    if program == "apple_terminal" {
        return TerminalKind::AppleTerminal;
    }
    if program == "vscode" {
        return TerminalKind::VsCode;
    }
    if term == "foot" || term.starts_with("foot-") {
        return TerminalKind::Foot;
    }
    if has(env, "ALACRITTY_WINDOW_ID") || has(env, "ALACRITTY_SOCKET") || term == "alacritty" {
        return TerminalKind::Alacritty;
    }
    // Inherited by everything started from Windows Terminal (and forwarded
    // into WSL), so it is checked after the terminals that set their own
    // TERM.
    if has(env, "WT_SESSION") {
        return TerminalKind::WindowsTerminal;
    }
    if has(env, "ConEmuPID") || env("ConEmuANSI").as_deref() == Some("ON") {
        return TerminalKind::ConEmu;
    }
    if has(env, "KONSOLE_VERSION") {
        return TerminalKind::Konsole;
    }
    if platform::is_termux(env) {
        return TerminalKind::Termux;
    }
    if has(env, "GNOME_TERMINAL_SCREEN") || has(env, "GNOME_TERMINAL_SERVICE") {
        return TerminalKind::GnomeTerminal;
    }
    if has(env, "VTE_VERSION") {
        return TerminalKind::Vte;
    }
    if term == "linux" {
        return TerminalKind::LinuxConsole;
    }
    // TERM may have been overridden (e.g. TERM=xterm-256color in foot.ini):
    // fall back to the process that owns the pty.
    if let Some(name) = process::terminal_ancestor(ancestors) {
        match name.as_str() {
            "kitty" => return TerminalKind::Kitty,
            "ghostty" => return TerminalKind::Ghostty,
            "foot" | "footclient" => return TerminalKind::Foot,
            "alacritty" => return TerminalKind::Alacritty,
            "wezterm-gui" | "wezterm" => return TerminalKind::WezTerm,
            "konsole" => return TerminalKind::Konsole,
            "gnome-terminal-" | "gnome-terminal-server" => return TerminalKind::GnomeTerminal,
            "com.termux" => return TerminalKind::Termux,
            "xterm" => return TerminalKind::Xterm,
            "WindowsTerminal" | "OpenConsole" => return TerminalKind::WindowsTerminal,
            _ => {}
        }
    }
    if term.starts_with("xterm") && has(env, "XTERM_VERSION") {
        return TerminalKind::Xterm;
    }
    TerminalKind::Unknown
}

/// The image protocol auto mode may use. Konsole gained sixel in 22.04
/// (KONSOLE_VERSION=220400); older versions draw nothing.
pub fn image_support(kind: TerminalKind, env: EnvFn) -> Option<ImageProtocol> {
    if kind == TerminalKind::Konsole {
        let version = env("KONSOLE_VERSION").and_then(|v| v.trim().parse::<u32>().ok());
        if !version.is_some_and(|v| v >= 220400) {
            return None;
        }
    }
    kind.native_image_protocol()
}

pub fn detect_multiplexer(env: EnvFn) -> Option<&'static str> {
    if has(env, "TMUX") {
        Some("tmux")
    } else if has(env, "ZELLIJ") {
        Some("zellij")
    } else if has(env, "STY") {
        Some("screen")
    } else {
        None
    }
}

pub fn detect_ssh(env: EnvFn) -> bool {
    has(env, "SSH_CONNECTION") || has(env, "SSH_CLIENT") || has(env, "SSH_TTY")
}

pub fn detect_color(env: EnvFn, kind: TerminalKind) -> ColorSupport {
    if has(env, "NO_COLOR") {
        return ColorSupport::Ascii;
    }
    let term = env("TERM").unwrap_or_default();
    if term == "dumb" {
        return ColorSupport::Ascii;
    }
    if let Some(ct) = env("COLORTERM") {
        if ct == "truecolor" || ct == "24bit" {
            return ColorSupport::TrueColor;
        }
    }
    match kind {
        TerminalKind::Kitty
        | TerminalKind::Ghostty
        | TerminalKind::WezTerm
        | TerminalKind::Foot
        | TerminalKind::Alacritty
        | TerminalKind::Konsole
        | TerminalKind::ITerm2
        | TerminalKind::VsCode
        | TerminalKind::WindowsTerminal
        | TerminalKind::WindowsConsole
        | TerminalKind::ConEmu
        | TerminalKind::Termux
        | TerminalKind::GnomeTerminal
        | TerminalKind::Vte => return ColorSupport::TrueColor,
        TerminalKind::AppleTerminal => return ColorSupport::Color256,
        _ => {}
    }
    if term.ends_with("-direct") {
        ColorSupport::TrueColor
    } else if term.contains("256color") {
        ColorSupport::Color256
    } else if term.is_empty() {
        ColorSupport::Ascii
    } else {
        ColorSupport::Color16
    }
}

/// Whether the terminal shows UTF-8 text. Terminals ghfetch recognises are
/// UTF-8 by default; for the rest the locale decides (`LC_ALL`, then
/// `LC_CTYPE`, then `LANG`, as the C library reads them). Windows consoles
/// receive UTF-16 through the console API, so they always qualify.
pub fn detect_unicode(env: EnvFn, kind: TerminalKind) -> bool {
    let term = env("TERM").unwrap_or_default();
    if matches!(term.as_str(), "dumb" | "vt100" | "vt102" | "vt220" | "ansi")
        || kind == TerminalKind::LinuxConsole
    {
        return false;
    }
    if !matches!(kind, TerminalKind::Unknown | TerminalKind::Xterm) || cfg!(windows) {
        return true;
    }
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|k| env(k).filter(|v| !v.is_empty()))
        .is_some_and(|locale| {
            let l = locale.to_ascii_lowercase();
            l.contains("utf-8") || l.contains("utf8")
        })
}

/// Picks the avatar renderer.
///
/// Graphics are never emitted when stdout is not a terminal or cannot take
/// escape sequences. Auto mode stays on text inside multiplexers (which
/// need passthrough configuration) and when colors are off (`NO_COLOR`).
/// A forced sixel needs the cell pixel size to scale correctly; when the
/// terminal does not report it, ghfetch falls back to text instead of drawing
/// a distorted image.
pub fn select_avatar_mode(
    choice: ProtocolChoice,
    color_override: Option<ColorSupport>,
    caps: &Capabilities,
) -> AvatarMode {
    if !caps.is_tty || !caps.ansi {
        return AvatarMode::Ascii;
    }
    let color = color_override.unwrap_or(caps.color);
    // Half blocks need Unicode; without it the avatar is drawn in ASCII.
    let text = if color == ColorSupport::Ascii || !caps.unicode {
        AvatarMode::Ascii
    } else {
        AvatarMode::Blocks(color)
    };
    let image_ok = |p: ImageProtocol| p != ImageProtocol::Sixel || caps.cell_px.is_some();
    match choice {
        ProtocolChoice::Ascii => AvatarMode::Ascii,
        ProtocolChoice::Blocks => text,
        ProtocolChoice::Force(p) if image_ok(p) => AvatarMode::Image(p),
        ProtocolChoice::Force(_) => text,
        ProtocolChoice::Auto => {
            if caps.multiplexer.is_some()
                || color_override.is_some()
                || caps.color == ColorSupport::Ascii
            {
                return text;
            }
            match caps.image {
                Some(p) if image_ok(p) => AvatarMode::Image(p),
                _ => text,
            }
        }
    }
}

pub fn stdout_is_tty() -> bool {
    use std::io::IsTerminal;
    std::io::stdout().is_terminal()
}

/// Columns, rows and (when reported) cell width/height in pixels.
pub type WindowSize = (usize, usize, Option<(u16, u16)>);

/// Terminal size in cells plus the cell size in pixels, from `TIOCGWINSZ`.
#[cfg(unix)]
pub fn window_size() -> Option<WindowSize> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: TIOCGWINSZ writes a `winsize` into the provided pointer; the
    // struct is zero-initialised and lives for the duration of the call.
    let ok = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) } == 0;
    if !ok || ws.ws_col == 0 || ws.ws_row == 0 {
        return None;
    }
    let cell = if ws.ws_xpixel > 0 && ws.ws_ypixel > 0 {
        Some((ws.ws_xpixel / ws.ws_col, ws.ws_ypixel / ws.ws_row))
    } else {
        None
    };
    Some((ws.ws_col as usize, ws.ws_row as usize, cell))
}

#[cfg(not(unix))]
pub fn window_size() -> Option<WindowSize> {
    terminal_size::terminal_size().map(|(w, h)| (w.0 as usize, h.0 as usize, None))
}

/// What the Windows console allows on stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Console {
    /// A console with VT processing on: escape sequences work.
    Vt,
    /// A console that refused VT processing (before Windows 10): escape
    /// sequences would be printed literally.
    Legacy,
    /// Not a Windows console: a pipe, a file, or a Unix-style pty such as
    /// mintty's (Git Bash, MSYS2), which understands escape sequences.
    Other,
}

/// Turns on VT processing for stdout and stderr. Windows 10+ consoles
/// support it but leave it off for programs that do not ask.
#[cfg(windows)]
pub fn prepare_console() -> Console {
    use std::ffi::c_void;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut c_void, mode: u32) -> i32;
    }
    let enable = |which: u32| -> Console {
        // SAFETY: plain Win32 calls on the process's own standard handles;
        // `mode` is a valid out-pointer. Invalid handles make them fail.
        unsafe {
            let handle = GetStdHandle(which);
            if handle.is_null() || handle as isize == -1 {
                return Console::Other;
            }
            let mut mode = 0u32;
            if GetConsoleMode(handle, &mut mode) == 0 {
                return Console::Other;
            }
            if mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                || SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
            {
                Console::Vt
            } else {
                Console::Legacy
            }
        }
    };
    enable(STD_ERROR_HANDLE);
    enable(STD_OUTPUT_HANDLE)
}

#[cfg(not(windows))]
pub fn prepare_console() -> Console {
    Console::Other
}

/// Windows consoles have no TERM; with VT processing they are capable
/// terminals. Elsewhere an unknown terminal stays unknown.
pub fn console_kind(kind: TerminalKind, term_set: bool, console: Console) -> TerminalKind {
    if kind == TerminalKind::Unknown && !term_set && console == Console::Vt {
        TerminalKind::WindowsConsole
    } else {
        kind
    }
}

pub fn detect() -> Capabilities {
    let env = |k: &str| std::env::var(k).ok();
    let console = prepare_console();
    let ancestors = process::ancestors();
    let term_set = has(&env, "TERM");
    let kind = console_kind(detect_kind(&env, ancestors), term_set, console);
    let is_tty = stdout_is_tty();
    let (cols, rows, cell_px) = if is_tty {
        window_size().unwrap_or((80, 24, None))
    } else {
        let cols = env("COLUMNS").and_then(|c| c.parse().ok()).unwrap_or(80);
        (cols, 24, None)
    };
    Capabilities {
        is_tty,
        cols,
        rows,
        cell_px: cell_px.filter(|&(w, h)| w > 0 && h > 0),
        unicode: detect_unicode(&env, kind),
        ansi: console != Console::Legacy && env("TERM").as_deref() != Some("dumb"),
        color: if console == Console::Legacy {
            ColorSupport::Ascii
        } else {
            detect_color(&env, kind)
        },
        kind,
        image: image_support(kind, &env),
        multiplexer: detect_multiplexer(&env),
        ssh: detect_ssh(&env),
    }
}

pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    if r == g && g == b {
        if r < 8 {
            return 16;
        }
        if r > 248 {
            return 231;
        }
        return (((r as f32 - 8.0) / 247.0 * 24.0).round() + 232.0) as u8;
    }

    let ri = (r as f32 / 255.0 * 5.0).round() as u8;
    let gi = (g as f32 / 255.0 * 5.0).round() as u8;
    let bi = (b as f32 / 255.0 * 5.0).round() as u8;

    16 + 36 * ri + 6 * gi + bi
}

pub fn rgb_to_ansi16(r: u8, g: u8, b: u8) -> u8 {
    const ANSI: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];

    let mut best = 0u8;
    let mut best_dist = u32::MAX;
    for (i, &(cr, cg, cb)) in ANSI.iter().enumerate() {
        let dr = r as i32 - cr as i32;
        let dg = g as i32 - cg as i32;
        let db = b as i32 - cb as i32;
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best = i as u8;
        }
    }
    best
}

pub fn luminance(r: u8, g: u8, b: u8) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

pub fn ascii_char_for_luminance(lum: f32) -> char {
    const CHARS: [char; 10] = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
    let idx = ((lum / 255.0) * (CHARS.len() - 1) as f32).round() as usize;
    CHARS[idx.min(CHARS.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    fn kind(pairs: &[(&str, &str)]) -> TerminalKind {
        detect_kind(&env_of(pairs), &[])
    }

    fn caps(kind: TerminalKind) -> Capabilities {
        Capabilities {
            is_tty: true,
            cols: 120,
            rows: 40,
            cell_px: Some((10, 20)),
            color: ColorSupport::TrueColor,
            ansi: true,
            unicode: true,
            kind,
            image: kind.native_image_protocol(),
            multiplexer: None,
            ssh: false,
        }
    }

    #[test]
    fn detects_terminals_from_environment() {
        assert_eq!(kind(&[("TERM", "xterm-kitty")]), TerminalKind::Kitty);
        assert_eq!(kind(&[("KITTY_WINDOW_ID", "3")]), TerminalKind::Kitty);
        assert_eq!(kind(&[("TERM_PROGRAM", "ghostty")]), TerminalKind::Ghostty);
        assert_eq!(kind(&[("TERM", "foot")]), TerminalKind::Foot);
        assert_eq!(kind(&[("TERM", "foot-extra")]), TerminalKind::Foot);
        assert_eq!(kind(&[("TERM", "alacritty")]), TerminalKind::Alacritty);
        assert_eq!(
            kind(&[("ALACRITTY_WINDOW_ID", "1"), ("TERM", "xterm-256color")]),
            TerminalKind::Alacritty
        );
        assert_eq!(kind(&[("TERM_PROGRAM", "WezTerm")]), TerminalKind::WezTerm);
        assert_eq!(kind(&[("TERM_PROGRAM", "iTerm.app")]), TerminalKind::ITerm2);
        assert_eq!(
            kind(&[("KONSOLE_VERSION", "230804")]),
            TerminalKind::Konsole
        );
        assert_eq!(
            kind(&[("KONSOLE_VERSION", "210800")]),
            TerminalKind::Konsole
        );
        assert_eq!(
            kind(&[("TERMUX_VERSION", "0.118.1"), ("TERM", "xterm-256color")]),
            TerminalKind::Termux
        );
        assert_eq!(
            kind(&[("GNOME_TERMINAL_SCREEN", "/org/x"), ("VTE_VERSION", "7600")]),
            TerminalKind::GnomeTerminal
        );
        assert_eq!(kind(&[("VTE_VERSION", "7600")]), TerminalKind::Vte);
        assert_eq!(kind(&[("TERM", "linux")]), TerminalKind::LinuxConsole);
        assert_eq!(kind(&[("TERM", "xterm-256color")]), TerminalKind::Unknown);
    }

    #[test]
    fn detects_windows_terminals() {
        assert_eq!(
            kind(&[("WT_SESSION", "f0e1-42")]),
            TerminalKind::WindowsTerminal
        );
        // WSL inside Windows Terminal: TERM is set, WT_SESSION is forwarded.
        assert_eq!(
            kind(&[("WT_SESSION", "x"), ("TERM", "xterm-256color")]),
            TerminalKind::WindowsTerminal
        );
        assert_eq!(kind(&[("ConEmuANSI", "ON")]), TerminalKind::ConEmu);
        // VS Code's terminal on Windows also sets TERM_PROGRAM.
        assert_eq!(
            kind(&[("TERM_PROGRAM", "vscode"), ("WT_SESSION", "x")]),
            TerminalKind::VsCode
        );
        assert_eq!(TerminalKind::WindowsTerminal.native_image_protocol(), None);
    }

    #[test]
    fn windows_console_needs_vt_processing() {
        let k = TerminalKind::Unknown;
        assert_eq!(
            console_kind(k, false, Console::Vt),
            TerminalKind::WindowsConsole
        );
        assert_eq!(console_kind(k, false, Console::Legacy), k);
        // A TERM, or a pipe, says nothing about the Windows console.
        assert_eq!(console_kind(k, true, Console::Vt), k);
        assert_eq!(console_kind(k, false, Console::Other), k);
        assert_eq!(
            console_kind(TerminalKind::Kitty, false, Console::Vt),
            TerminalKind::Kitty
        );
        assert_eq!(
            detect_color(&env_of(&[]), TerminalKind::WindowsConsole),
            ColorSupport::TrueColor
        );
        assert_eq!(
            detect_color(&env_of(&[("NO_COLOR", "1")]), TerminalKind::WindowsConsole),
            ColorSupport::Ascii
        );
    }

    #[test]
    fn falls_back_to_process_tree_when_term_is_generic() {
        let env = env_of(&[("TERM", "xterm-256color")]);
        let tree = vec!["zsh".to_string(), "foot".to_string()];
        assert_eq!(detect_kind(&env, &tree), TerminalKind::Foot);
    }

    #[test]
    fn images_only_where_the_version_supports_them() {
        let konsole =
            |v: &str| image_support(TerminalKind::Konsole, &env_of(&[("KONSOLE_VERSION", v)]));
        assert_eq!(konsole("230804"), Some(ImageProtocol::Sixel));
        assert_eq!(konsole("220400"), Some(ImageProtocol::Sixel));
        assert_eq!(konsole("210800"), None);
        assert_eq!(konsole("garbage"), None);
        let none = env_of(&[]);
        for k in [
            TerminalKind::Termux,
            TerminalKind::WindowsTerminal,
            TerminalKind::WindowsConsole,
            TerminalKind::GnomeTerminal,
            TerminalKind::Vte,
            TerminalKind::LinuxConsole,
            TerminalKind::AppleTerminal,
            TerminalKind::Unknown,
        ] {
            assert_eq!(image_support(k, &none), None, "{:?}", k);
        }
        let mut c = caps(TerminalKind::Konsole);
        c.image = None;
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &c),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
    }

    #[test]
    fn protocols_match_real_terminal_support() {
        // kitty and foot do not share a protocol; Alacritty has none.
        assert_eq!(
            TerminalKind::Kitty.native_image_protocol(),
            Some(ImageProtocol::Kitty)
        );
        assert_eq!(
            TerminalKind::Foot.native_image_protocol(),
            Some(ImageProtocol::Sixel)
        );
        assert_eq!(TerminalKind::Alacritty.native_image_protocol(), None);
        assert_eq!(
            TerminalKind::Ghostty.native_image_protocol(),
            Some(ImageProtocol::Kitty)
        );
    }

    #[test]
    fn color_detection() {
        let k = TerminalKind::Unknown;
        assert_eq!(
            detect_color(&env_of(&[("COLORTERM", "truecolor")]), k),
            ColorSupport::TrueColor
        );
        assert_eq!(
            detect_color(&env_of(&[("TERM", "xterm-256color")]), k),
            ColorSupport::Color256
        );
        assert_eq!(
            detect_color(&env_of(&[("TERM", "vt100")]), k),
            ColorSupport::Color16
        );
        assert_eq!(
            detect_color(&env_of(&[("TERM", "dumb")]), k),
            ColorSupport::Ascii
        );
        assert_eq!(
            detect_color(&env_of(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")]), k),
            ColorSupport::Ascii
        );
        // Termux and VTE terminals do 24-bit color without COLORTERM; the
        // Linux console has 16 colors.
        for k in [
            TerminalKind::Termux,
            TerminalKind::Vte,
            TerminalKind::GnomeTerminal,
        ] {
            assert_eq!(
                detect_color(&env_of(&[("TERM", "xterm-256color")]), k),
                ColorSupport::TrueColor
            );
        }
        assert_eq!(
            detect_color(&env_of(&[("TERM", "linux")]), TerminalKind::LinuxConsole),
            ColorSupport::Color16
        );
        // Terminal.app advertises TERM_PROGRAM but has no truecolor.
        assert_eq!(
            detect_color(
                &env_of(&[("TERM", "xterm-256color")]),
                TerminalKind::AppleTerminal
            ),
            ColorSupport::Color256
        );
    }

    #[test]
    fn unicode_follows_terminal_and_locale() {
        let u = |pairs: &[(&str, &str)], k| detect_unicode(&env_of(pairs), k);
        let unknown = TerminalKind::Unknown;
        assert!(u(&[], TerminalKind::Kitty));
        assert!(u(&[("TERMUX_VERSION", "1")], TerminalKind::Termux));
        assert!(!u(&[("TERM", "linux")], TerminalKind::LinuxConsole));
        assert!(!u(&[("TERM", "dumb"), ("LANG", "en_US.UTF-8")], unknown));
        assert!(!u(&[("TERM", "vt100")], unknown));
        if !cfg!(windows) {
            assert!(u(&[("LANG", "en_US.UTF-8")], unknown));
            assert!(u(&[("LC_CTYPE", "es_ES.utf8")], unknown));
            // LC_ALL overrides LANG, empty values are skipped.
            assert!(!u(&[("LC_ALL", "C"), ("LANG", "en_US.UTF-8")], unknown));
            assert!(u(&[("LC_ALL", ""), ("LANG", "C.UTF-8")], unknown));
            assert!(!u(&[("LANG", "POSIX")], unknown));
            assert!(!u(&[], unknown));
            assert!(!u(&[("LANG", "en_US.ISO-8859-1")], TerminalKind::Xterm));
        }
    }

    #[test]
    fn ascii_terminals_get_an_ascii_avatar() {
        let mut c = caps(TerminalKind::Unknown);
        c.unicode = false;
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &c),
            AvatarMode::Ascii
        );
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Blocks, None, &c),
            AvatarMode::Ascii
        );
        // Images do not depend on the character set.
        let mut k = caps(TerminalKind::Kitty);
        k.unicode = false;
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &k),
            AvatarMode::Image(ImageProtocol::Kitty)
        );
    }

    #[test]
    fn auto_selection_per_terminal() {
        let auto = ProtocolChoice::Auto;
        assert_eq!(
            select_avatar_mode(auto, None, &caps(TerminalKind::Kitty)),
            AvatarMode::Image(ImageProtocol::Kitty)
        );
        assert_eq!(
            select_avatar_mode(auto, None, &caps(TerminalKind::Foot)),
            AvatarMode::Image(ImageProtocol::Sixel)
        );
        assert_eq!(
            select_avatar_mode(auto, None, &caps(TerminalKind::Alacritty)),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
    }

    #[test]
    fn fallback_chain() {
        let auto = ProtocolChoice::Auto;
        let mut c = caps(TerminalKind::Unknown);
        assert_eq!(
            select_avatar_mode(auto, None, &c),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
        c.color = ColorSupport::Color256;
        assert_eq!(
            select_avatar_mode(auto, None, &c),
            AvatarMode::Blocks(ColorSupport::Color256)
        );
        c.color = ColorSupport::Ascii;
        assert_eq!(select_avatar_mode(auto, None, &c), AvatarMode::Ascii);
    }

    #[test]
    fn never_emits_graphics_without_a_tty() {
        let mut c = caps(TerminalKind::Kitty);
        c.is_tty = false;
        let forced = ProtocolChoice::Force(ImageProtocol::Kitty);
        assert_eq!(select_avatar_mode(forced, None, &c), AvatarMode::Ascii);
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &c),
            AvatarMode::Ascii
        );
    }

    #[test]
    fn no_color_and_dumb_terminals_get_no_images() {
        // NO_COLOR: auto mode keeps to plain text, an explicit choice wins.
        let mut c = caps(TerminalKind::Kitty);
        c.color = ColorSupport::Ascii;
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &c),
            AvatarMode::Ascii
        );
        let forced = ProtocolChoice::Force(ImageProtocol::Kitty);
        assert_eq!(
            select_avatar_mode(forced, None, &c),
            AvatarMode::Image(ImageProtocol::Kitty)
        );
        // TERM=dumb or a legacy console: no escape sequences at all.
        let mut d = caps(TerminalKind::Kitty);
        d.ansi = false;
        assert_eq!(select_avatar_mode(forced, None, &d), AvatarMode::Ascii);
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Blocks, None, &d),
            AvatarMode::Ascii
        );
    }

    #[test]
    fn multiplexers_and_unknown_cell_size_fall_back() {
        let mut c = caps(TerminalKind::Kitty);
        c.multiplexer = Some("tmux");
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &c),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
        let mut f = caps(TerminalKind::Foot);
        f.cell_px = None;
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, None, &f),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Force(ImageProtocol::Sixel), None, &f),
            AvatarMode::Blocks(ColorSupport::TrueColor)
        );
    }

    #[test]
    fn forced_protocols_and_overrides() {
        let c = caps(TerminalKind::Alacritty);
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Force(ImageProtocol::Iterm2), None, &c),
            AvatarMode::Image(ImageProtocol::Iterm2)
        );
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Ascii, None, &c),
            AvatarMode::Ascii
        );
        let k = caps(TerminalKind::Kitty);
        // An explicit color depth (e.g. --color-256) means "text avatar".
        assert_eq!(
            select_avatar_mode(ProtocolChoice::Auto, Some(ColorSupport::Color256), &k),
            AvatarMode::Blocks(ColorSupport::Color256)
        );
    }

    #[test]
    fn parses_protocol_choice() {
        assert_eq!(ProtocolChoice::parse("auto"), Some(ProtocolChoice::Auto));
        assert_eq!(
            ProtocolChoice::parse("Kitty"),
            Some(ProtocolChoice::Force(ImageProtocol::Kitty))
        );
        assert_eq!(ProtocolChoice::parse("none"), Some(ProtocolChoice::Blocks));
        assert_eq!(ProtocolChoice::parse("ascii"), Some(ProtocolChoice::Ascii));
        assert_eq!(ProtocolChoice::parse("png"), None);
    }
}
