//! Gruvbox palette, color-depth-aware styling and width-aware text lines.

use crate::terminal::{self, ColorSupport};
use std::fmt::Write;

pub type Rgb = [u8; 3];

/// Gruvbox Dark.
pub mod pal {
    use super::Rgb;
    pub const BG1: Rgb = [0x3c, 0x38, 0x36];
    pub const BG2: Rgb = [0x50, 0x49, 0x45];
    pub const FG: Rgb = [0xeb, 0xdb, 0xb2];
    pub const GRAY: Rgb = [0x92, 0x83, 0x74];
    pub const RED: Rgb = [0xcc, 0x24, 0x1d];
    pub const GREEN: Rgb = [0x98, 0x97, 0x1a];
    pub const YELLOW: Rgb = [0xd7, 0x99, 0x21];
    pub const BLUE: Rgb = [0x45, 0x85, 0x88];
    pub const PURPLE: Rgb = [0xb1, 0x62, 0x86];
    pub const AQUA: Rgb = [0x68, 0x9d, 0x6a];
    pub const ORANGE: Rgb = [0xd6, 0x5d, 0x0e];
    /// Bright green, only used for the top contribution level.
    pub const GREEN_BRIGHT: Rgb = [0xb8, 0xbb, 0x26];

    pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub bold: bool,
}

impl Style {
    pub const PLAIN: Style = Style {
        fg: None,
        bg: None,
        bold: false,
    };

    pub const fn fg(c: Rgb) -> Style {
        Style {
            fg: Some(c),
            bg: None,
            bold: false,
        }
    }

    pub const fn bold(mut self) -> Style {
        self.bold = true;
        self
    }

    fn is_plain(&self) -> bool {
        self.fg.is_none() && self.bg.is_none() && !self.bold
    }
}

/// Decorative characters, in a Unicode and a pure ASCII variant.
#[derive(Debug, PartialEq, Eq)]
pub struct Glyphs {
    /// Section rules.
    pub rule: &'static str,
    /// Usage bar, filled and empty parts.
    pub bar_full: &'static str,
    pub bar_empty: &'static str,
    /// Between inline values ("TypeScript · Rust").
    pub sep: &'static str,
    /// Before a repository's star count.
    pub star: &'static str,
    /// Before a language name; empty to show the name alone.
    pub dot: &'static str,
    /// Contribution cell when color carries the level.
    pub cell: &'static str,
    /// Contribution cells by level when there is no color.
    pub levels: [&'static str; 5],
}

pub const UNICODE: Glyphs = Glyphs {
    rule: "─",
    bar_full: "━",
    bar_empty: "━",
    sep: "·",
    // ✶ is covered by common monospace fonts (★ often is not).
    star: "✶",
    dot: "●",
    cell: "■",
    levels: ["·", "░", "▒", "▓", "█"],
};

pub const ASCII: Glyphs = Glyphs {
    rule: "-",
    bar_full: "=",
    bar_empty: "-",
    sep: "|",
    star: "*",
    dot: "",
    cell: "#",
    levels: [".", ":", "+", "*", "#"],
};

/// Emits SGR sequences for the terminal's real color depth (or none at all)
/// and picks the character set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Painter {
    pub depth: ColorSupport,
    /// Only ASCII characters (no box drawing, blocks or bullets).
    pub ascii: bool,
}

impl Painter {
    pub fn new(depth: ColorSupport) -> Self {
        Self {
            depth,
            ascii: false,
        }
    }

    pub fn plain() -> Self {
        Self::new(ColorSupport::Ascii)
    }

    pub fn with_ascii(mut self, ascii: bool) -> Self {
        self.ascii = ascii;
        self
    }

    pub fn glyphs(&self) -> &'static Glyphs {
        if self.ascii {
            &ASCII
        } else {
            &UNICODE
        }
    }

    pub fn has_color(&self) -> bool {
        self.depth != ColorSupport::Ascii
    }

    fn push_color(&self, out: &mut String, c: Rgb, background: bool) {
        let _ = match self.depth {
            ColorSupport::TrueColor => write!(
                out,
                ";{};2;{};{};{}",
                if background { 48 } else { 38 },
                c[0],
                c[1],
                c[2]
            ),
            ColorSupport::Color256 => write!(
                out,
                ";{};5;{}",
                if background { 48 } else { 38 },
                terminal::rgb_to_ansi256(c[0], c[1], c[2])
            ),
            ColorSupport::Color16 => {
                let i = terminal::rgb_to_ansi16(c[0], c[1], c[2]);
                let base = if background { 40 } else { 30 };
                let code = if i < 8 { base + i } else { base + 60 + i - 8 };
                write!(out, ";{}", code)
            }
            ColorSupport::Ascii => Ok(()),
        };
    }

    /// Appends `text` wrapped in the escape codes for `style`.
    pub fn paint(&self, out: &mut String, style: Style, text: &str) {
        if !self.has_color() || style.is_plain() || text.is_empty() {
            out.push_str(text);
            return;
        }
        out.push_str("\x1b[0");
        if style.bold {
            out.push_str(";1");
        }
        if let Some(c) = style.fg {
            self.push_color(out, c, false);
        }
        if let Some(c) = style.bg {
            self.push_color(out, c, true);
        }
        out.push('m');
        out.push_str(text);
        out.push_str("\x1b[0m");
    }
}

/// A rendered line that tracks its own visible width.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub text: String,
    pub width: usize,
}

impl Line {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn styled(p: &Painter, style: Style, s: &str) -> Self {
        let mut l = Self::new();
        l.push(p, style, s);
        l
    }

    pub fn push(&mut self, p: &Painter, style: Style, s: &str) -> &mut Self {
        p.paint(&mut self.text, style, s);
        self.width += display_width(s);
        self
    }

    pub fn pad(&mut self, n: usize) -> &mut Self {
        self.text.extend(std::iter::repeat_n(' ', n));
        self.width += n;
        self
    }

    pub fn pad_to(&mut self, width: usize) -> &mut Self {
        let n = width.saturating_sub(self.width);
        self.pad(n)
    }

    pub fn append(&mut self, other: &Line) -> &mut Self {
        self.text.push_str(&other.text);
        self.width += other.width;
        self
    }
}

/// Word-wraps `text` to `width` cells. Words longer than a line are split
/// on character boundaries; nothing is dropped.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0;
    for word in text.split_whitespace() {
        let w = display_width(word);
        if cur_w > 0 && cur_w + 1 + w <= width {
            cur.push(' ');
            cur.push_str(word);
            cur_w += 1 + w;
            continue;
        }
        if cur_w > 0 {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        if w <= width {
            cur.push_str(word);
            cur_w = w;
            continue;
        }
        for c in word.chars() {
            let cw = char_width(c);
            if cur_w + cw > width && cur_w > 0 {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
            }
            cur.push(c);
            cur_w += cw;
        }
    }
    if cur_w > 0 || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// "3052" -> "3,052".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Width of one character in terminal cells (0, 1 or 2).
pub fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7f..0xa0).contains(&cp) {
        return 0;
    }
    const ZERO: &[(u32, u32)] = &[
        (0x0300, 0x036F),
        (0x0483, 0x0489),
        (0x0591, 0x05BD),
        (0x200B, 0x200F),
        (0x2028, 0x202E),
        (0x2060, 0x2064),
        (0x20D0, 0x20FF),
        (0xFE00, 0xFE0F),
        (0xFE20, 0xFE2F),
        (0xFEFF, 0xFEFF),
        (0x1F3FB, 0x1F3FF),
        (0xE0000, 0xE0FFF),
    ];
    const WIDE: &[(u32, u32)] = &[
        (0x1100, 0x115F),
        (0x231A, 0x231B),
        (0x23E9, 0x23EC),
        (0x23F0, 0x23F0),
        (0x23F3, 0x23F3),
        (0x25FD, 0x25FE),
        (0x2614, 0x2615),
        (0x2648, 0x2653),
        (0x267F, 0x267F),
        (0x2693, 0x2693),
        (0x26A1, 0x26A1),
        (0x26AA, 0x26AB),
        (0x26BD, 0x26BE),
        (0x26C4, 0x26C5),
        (0x26CE, 0x26CE),
        (0x26D4, 0x26D4),
        (0x26EA, 0x26EA),
        (0x26F2, 0x26F3),
        (0x26F5, 0x26F5),
        (0x26FA, 0x26FA),
        (0x26FD, 0x26FD),
        (0x2705, 0x2705),
        (0x270A, 0x270B),
        (0x2728, 0x2728),
        (0x274C, 0x274C),
        (0x274E, 0x274E),
        (0x2753, 0x2755),
        (0x2757, 0x2757),
        (0x2795, 0x2797),
        (0x27B0, 0x27B0),
        (0x27BF, 0x27BF),
        (0x2B1B, 0x2B1C),
        (0x2B50, 0x2B50),
        (0x2B55, 0x2B55),
        (0x2E80, 0x303E),
        (0x3041, 0x33FF),
        (0x3400, 0x4DBF),
        (0x4E00, 0x9FFF),
        (0xA000, 0xA4CF),
        (0xA960, 0xA97F),
        (0xAC00, 0xD7A3),
        (0xF900, 0xFAFF),
        (0xFE10, 0xFE19),
        (0xFE30, 0xFE6F),
        (0xFF00, 0xFF60),
        (0xFFE0, 0xFFE6),
        (0x16FE0, 0x18CFF),
        (0x1B000, 0x1B2FF),
        (0x1F004, 0x1F004),
        (0x1F0CF, 0x1F0CF),
        (0x1F18E, 0x1F18E),
        (0x1F191, 0x1F19A),
        (0x1F200, 0x1F2FF),
        (0x1F300, 0x1F64F),
        (0x1F680, 0x1F6FF),
        (0x1F7E0, 0x1F7EB),
        (0x1F90C, 0x1F9FF),
        (0x1FA70, 0x1FAFF),
        (0x20000, 0x3FFFD),
    ];
    let within = |table: &[(u32, u32)]| {
        table
            .binary_search_by(|&(lo, hi)| {
                if cp < lo {
                    std::cmp::Ordering::Greater
                } else if cp > hi {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    };
    if cp == 0x200D || within(ZERO) {
        0
    } else if within(WIDE) {
        2
    } else {
        1
    }
}

/// Visible width of a string in terminal cells, ignoring escape sequences
/// (CSI, OSC, DCS and APC, which also covers inline-image payloads).
pub fn display_width(s: &str) -> usize {
    let mut width = 0;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            width += char_width(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for n in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&n) {
                        break;
                    }
                }
            }
            Some(']' | 'P' | '_' | '^') => {
                while let Some(n) = chars.next() {
                    if n == '\x07' {
                        break;
                    }
                    if n == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    width
}

#[cfg(test)]
mod width_tests {
    use super::*;

    #[test]
    fn ascii_glyphs_are_ascii_and_single_cell() {
        let g = &ASCII;
        let all = [
            g.rule,
            g.bar_full,
            g.bar_empty,
            g.sep,
            g.star,
            g.dot,
            g.cell,
        ]
        .into_iter()
        .chain(g.levels);
        for s in all {
            assert!(s.is_ascii(), "{:?}", s);
            assert!(display_width(s) <= 1, "{:?}", s);
        }
        for s in [UNICODE.rule, UNICODE.star, UNICODE.cell] {
            assert_eq!(display_width(s), 1);
        }
        assert!(Painter::plain().with_ascii(true).glyphs() == &ASCII);
        assert!(Painter::plain().glyphs() == &UNICODE);
    }

    #[test]
    fn widths_ignore_escapes_and_count_wide_chars() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("\x1b[38;2;1;2;3mabc\x1b[0m"), 3);
        assert_eq!(display_width("👻 OS"), 5);
        assert_eq!(display_width("日本"), 4);
        assert_eq!(display_width("é"), 1);
        assert_eq!(display_width("e\u{301}"), 1);
        assert_eq!(display_width("\x1b_Ga=T;AAAA\x1b\\x"), 1);
        assert_eq!(display_width("\x1b]1337;File=:AAAA\x07x"), 1);
        assert_eq!(display_width("★ ■ ─"), 5);
    }
}
