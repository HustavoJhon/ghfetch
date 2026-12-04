pub struct Gruvbox;

#[allow(dead_code)]
impl Gruvbox {
    pub const BG: u8 = 0;
    pub const BG0_H: u8 = 1;
    pub const BG0: u8 = 2;
    pub const BG1: u8 = 3;
    pub const BG2: u8 = 4;
    pub const BG3: u8 = 5;
    pub const BG4: u8 = 6;
    pub const FG: u8 = 7;
    pub const FG0: u8 = 8;
    pub const FG1: u8 = 9;
    pub const FG2: u8 = 10;
    pub const FG3: u8 = 11;
    pub const FG4: u8 = 12;
    pub const RED: u8 = 13;
    pub const GREEN: u8 = 14;
    pub const YELLOW: u8 = 15;
    pub const BLUE: u8 = 16;
    pub const PURPLE: u8 = 17;
    pub const AQUA: u8 = 18;
    pub const ORANGE: u8 = 19;

    pub const COLORS: [[u8; 3]; 20] = [
        [0x28, 0x28, 0x28], // bg
        [0x1d, 0x20, 0x21], // bg0_h
        [0x28, 0x28, 0x28], // bg0
        [0x3c, 0x38, 0x36], // bg1
        [0x50, 0x49, 0x45], // bg2
        [0x66, 0x5c, 0x54], // bg3
        [0x7c, 0x6f, 0x64], // bg4
        [0xfb, 0xf1, 0xc7], // fg
        [0xeb, 0xdb, 0xb2], // fg0
        [0xd5, 0xc4, 0xa1], // fg1
        [0xbd, 0xae, 0x93], // fg2
        [0xa8, 0x99, 0x84], // fg3
        [0x92, 0x83, 0x74], // fg4
        [0xcc, 0x24, 0x1d], // red
        [0x98, 0x97, 0x1a], // green
        [0xd7, 0x99, 0x21], // yellow
        [0x45, 0x85, 0x88], // blue
        [0xb1, 0x62, 0x86], // purple
        [0x68, 0x9d, 0x6a], // aqua
        [0xd6, 0x5d, 0x0e], // orange
    ];

    pub fn rgb(idx: u8) -> (u8, u8, u8) {
        let c = Self::COLORS[idx as usize];
        (c[0], c[1], c[2])
    }

    pub fn nearest(r: u8, g: u8, b: u8) -> u8 {
        let mut best = 0u8;
        let mut best_dist = u32::MAX;
        for (i, color) in Self::COLORS.iter().enumerate() {
            let dr = r as i32 - color[0] as i32;
            let dg = g as i32 - color[1] as i32;
            let db = b as i32 - color[2] as i32;
            let dist = (dr * dr + dg * dg + db * db) as u32;
            if dist < best_dist {
                best_dist = dist;
                best = i as u8;
            }
        }
        best
    }
}

pub struct Ansi;

impl Ansi {
    pub fn reset() -> String {
        "\x1b[0m".to_string()
    }

    pub fn bold() -> String {
        "\x1b[1m".to_string()
    }

    pub fn fg_rgb(r: u8, g: u8, b: u8) -> String {
        format!("\x1b[38;2;{};{};{}m", r, g, b)
    }

    pub fn bg_rgb(r: u8, g: u8, b: u8) -> String {
        format!("\x1b[48;2;{};{};{}m", r, g, b)
    }

    pub fn fg_gruv(idx: u8) -> String {
        let (r, g, b) = Gruvbox::rgb(idx);
        Self::fg_rgb(r, g, b)
    }

    #[allow(dead_code)]
    pub fn bg_gruv(idx: u8) -> String {
        let (r, g, b) = Gruvbox::rgb(idx);
        Self::bg_rgb(r, g, b)
    }

    #[allow(dead_code)]
    pub fn colored(text: &str, color_idx: u8) -> String {
        format!("{}{}{}", Self::fg_gruv(color_idx), text, Self::reset())
    }

    #[allow(dead_code)]
    pub fn colored_bold(text: &str, color_idx: u8) -> String {
        format!(
            "{}{}{}{}",
            Self::bold(),
            Self::fg_gruv(color_idx),
            text,
            Self::reset()
        )
    }
}

pub struct Icons;

impl Icons {
    pub const GHOST: &str = "\u{1F47B}";

    pub const SYSTEM_ICONS: &[(&str, &str)] = &[
        ("os", "\u{1F47B}"),
        ("kernel", "\u{1F47B}"),
        ("hostname", "\u{1F47B}"),
        ("cpu", "\u{1F47B}"),
        ("gpu", "\u{1F47B}"),
        ("ram", "\u{1F47B}"),
        ("disk", "\u{1F47B}"),
        ("packages", "\u{1F4E6}"),
        ("shell", "\u{1F47B}"),
        ("terminal", "\u{1F47B}"),
        ("de", "\u{1F5A5}\u{FE0F}"),
        ("wm", "\u{1FA9F}"),
        ("resolution", "\u{1F47B}"),
        ("uptime", "\u{1F47B}"),
        ("arch", "\u{1F47B}"),
        ("user", "\u{1F464}"),
        ("location", "\u{1F4CD}"),
        ("company", "\u{1F3E2}"),
        ("blog", "\u{1F310}"),
        ("twitter", "\u{1F426}"),
        ("hireable", "\u{2705}"),
        ("repo", "\u{1F4C1}"),
    ];

    pub fn get(key: &str) -> &str {
        Self::SYSTEM_ICONS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .unwrap_or(Self::GHOST)
    }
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
