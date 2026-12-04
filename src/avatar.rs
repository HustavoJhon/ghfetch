//! Avatar decoding and text rendering (half blocks / ASCII).

use crate::terminal::{self, ColorSupport};
use crate::theme::Gruvbox;
use image::{imageops::FilterType, RgbImage};
use std::fmt::Write;
use std::io::Cursor;

/// A text-rendered avatar: `lines.len()` rows, each `width` cells wide.
pub struct AvatarArt {
    pub lines: Vec<String>,
    pub width: usize,
}

/// Decodes the cached avatar and flattens transparency onto the Gruvbox
/// background, so every renderer sees the same opaque RGB image.
pub fn decode(bytes: &[u8]) -> Option<RgbImage> {
    let img = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?
        .into_rgba8();
    let [br, bg, bb] = Gruvbox::COLORS[Gruvbox::BG as usize];
    let (w, h) = img.dimensions();
    let mut out = RgbImage::new(w, h);
    for (src, dst) in img.pixels().zip(out.pixels_mut()) {
        let [r, g, b, a] = src.0;
        let a = a as u32;
        let mix = |c: u8, bgc: u8| ((c as u32 * a + bgc as u32 * (255 - a)) / 255) as u8;
        dst.0 = [mix(r, br), mix(g, bg), mix(b, bb)];
    }
    Some(out)
}

/// Columns needed for a visually square avatar `rows` cells tall.
pub fn cols_for_rows(rows: usize, cell_aspect: f64) -> usize {
    ((rows as f64 * cell_aspect).round() as usize).max(1)
}

/// Rows needed for a visually square avatar `cols` cells wide.
pub fn rows_for_cols(cols: usize, cell_aspect: f64) -> usize {
    ((cols as f64 / cell_aspect).round() as usize).max(1)
}

/// Renders the avatar as text in a `cols` x `rows` cell box.
///
/// With colors, each cell is an upper half block whose foreground is the top
/// pixel and background the bottom pixel, doubling vertical resolution.
pub fn render_text(img: &RgbImage, cols: usize, rows: usize, color: ColorSupport) -> AvatarArt {
    let lines = match color {
        ColorSupport::Ascii => {
            let small =
                image::imageops::resize(img, cols as u32, rows as u32, FilterType::Triangle);
            (0..rows as u32)
                .map(|y| {
                    (0..cols as u32)
                        .map(|x| {
                            let [r, g, b] = small.get_pixel(x, y).0;
                            terminal::ascii_char_for_luminance(terminal::luminance(r, g, b))
                        })
                        .collect()
                })
                .collect()
        }
        _ => {
            let small =
                image::imageops::resize(img, cols as u32, rows as u32 * 2, FilterType::Triangle);
            (0..rows as u32)
                .map(|y| half_block_row(&small, y, color))
                .collect()
        }
    };
    AvatarArt { lines, width: cols }
}

fn half_block_row(img: &RgbImage, row: u32, color: ColorSupport) -> String {
    let mut line = String::with_capacity(img.width() as usize * 24);
    let mut last: Option<([u8; 3], [u8; 3])> = None;
    for x in 0..img.width() {
        let top = img.get_pixel(x, row * 2).0;
        let bottom = img.get_pixel(x, row * 2 + 1).0;
        let (top, bottom) = quantize_pair(top, bottom, color);
        if last != Some((top, bottom)) {
            push_sgr(&mut line, top, bottom, color);
            last = Some((top, bottom));
        }
        line.push('▀');
    }
    line.push_str("\x1b[0m");
    line
}

/// Maps both colors to what the terminal will actually show, so runs of
/// equal cells after quantization share a single escape sequence.
fn quantize_pair(top: [u8; 3], bottom: [u8; 3], color: ColorSupport) -> ([u8; 3], [u8; 3]) {
    match color {
        ColorSupport::Color256 => (
            [terminal::rgb_to_ansi256(top[0], top[1], top[2]), 0, 0],
            [
                terminal::rgb_to_ansi256(bottom[0], bottom[1], bottom[2]),
                0,
                0,
            ],
        ),
        ColorSupport::Color16 => (
            [terminal::rgb_to_ansi16(top[0], top[1], top[2]), 0, 0],
            [
                terminal::rgb_to_ansi16(bottom[0], bottom[1], bottom[2]),
                0,
                0,
            ],
        ),
        _ => (top, bottom),
    }
}

fn push_sgr(out: &mut String, fg: [u8; 3], bg: [u8; 3], color: ColorSupport) {
    let _ = match color {
        ColorSupport::Color256 => write!(out, "\x1b[38;5;{};48;5;{}m", fg[0], bg[0]),
        ColorSupport::Color16 => {
            let f = if fg[0] < 8 { 30 + fg[0] } else { 82 + fg[0] };
            let b = if bg[0] < 8 { 40 + bg[0] } else { 92 + bg[0] };
            write!(out, "\x1b[{};{}m", f, b)
        }
        _ => write!(
            out,
            "\x1b[38;2;{};{};{};48;2;{};{};{}m",
            fg[0], fg[1], fg[2], bg[0], bg[1], bg[2]
        ),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        })
    }

    fn visible_width(s: &str) -> usize {
        crate::theme::display_width(s)
    }

    #[test]
    fn half_blocks_have_exact_box_size() {
        let img = checker(64, 64);
        for color in [
            ColorSupport::TrueColor,
            ColorSupport::Color256,
            ColorSupport::Color16,
        ] {
            let art = render_text(&img, 20, 10, color);
            assert_eq!(art.lines.len(), 10);
            assert!(art.lines.iter().all(|l| visible_width(l) == 20));
            assert!(art.lines.iter().all(|l| l.ends_with("\x1b[0m")));
        }
    }

    #[test]
    fn ascii_has_no_escape_sequences() {
        let art = render_text(&checker(32, 32), 12, 6, ColorSupport::Ascii);
        assert_eq!(art.lines.len(), 6);
        assert!(art
            .lines
            .iter()
            .all(|l| !l.contains('\x1b') && l.chars().count() == 12));
    }

    #[test]
    fn uniform_rows_emit_a_single_color_sequence() {
        let img = RgbImage::from_pixel(10, 10, image::Rgb([10, 20, 30]));
        let art = render_text(&img, 10, 5, ColorSupport::TrueColor);
        assert_eq!(art.lines[0].matches("\x1b[38;2").count(), 1);
    }

    #[test]
    fn square_geometry_follows_cell_aspect() {
        assert_eq!(cols_for_rows(10, 2.0), 20);
        assert_eq!(cols_for_rows(10, 2.2), 22);
        assert_eq!(rows_for_cols(20, 2.0), 10);
    }

    #[test]
    fn transparency_is_flattened_onto_background() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 255, 255, 0]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let out = decode(&png).unwrap();
        assert_eq!(out.get_pixel(0, 0).0, Gruvbox::COLORS[Gruvbox::BG as usize]);
    }
}
