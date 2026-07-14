#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSupport {
    TrueColor,
    Color256,
    Color16,
    Ascii,
}

pub fn detect_color_support() -> ColorSupport {
    if let Ok(colorterm) = std::env::var("COLORTERM") {
        if colorterm == "truecolor" || colorterm == "24bit" {
            return ColorSupport::TrueColor;
        }
    }

    if let Ok(term) = std::env::var("TERM") {
        if term.contains("kitty") || term.contains("alacritty") || term.contains("wezterm") {
            return ColorSupport::TrueColor;
        }
        if term.contains("256color") || term == "xterm-256color" {
            return ColorSupport::Color256;
        }
    }

    if std::env::var("TERM_PROGRAM").is_ok() {
        return ColorSupport::TrueColor;
    }

    ColorSupport::Color256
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
    let ansi_colors: [(u8, u8, u8); 16] = [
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
    for (i, &(cr, cg, cb)) in ansi_colors.iter().enumerate() {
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
    let chars = [' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
    let idx = ((lum / 255.0) * (chars.len() - 1) as f32).round() as usize;
    chars[idx.min(chars.len() - 1)]
}

#[allow(dead_code)]
pub fn half_block_char() -> char {
    '\u{2584}'
}
