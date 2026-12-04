//! Avatar decoding and text rendering (half blocks / ASCII).

use crate::terminal::{self, ColorSupport};
use image::{imageops::FilterType, RgbaImage};
use std::fmt::Write;
use std::io::Cursor;

/// A text-rendered avatar, one string per terminal row.
pub struct AvatarArt {
    pub lines: Vec<String>,
}

/// Pixels below this alpha are treated as fully transparent by the text and
/// sixel renderers, which have no partial transparency.
pub const ALPHA_CUTOFF: u8 = 128;

/// Decodes the cached avatar, keeping its transparency so it blends with
/// whatever background the terminal uses.
pub fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    Some(
        image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?
            .into_rgba8(),
    )
}

/// Resizes with premultiplied alpha, so fully transparent pixels (often
/// stored as transparent black) do not darken the edges they touch.
pub fn resize(img: &RgbaImage, w: u32, h: u32, filter: FilterType) -> RgbaImage {
    if img.pixels().all(|p| p[3] == 255) {
        return image::imageops::resize(img, w, h, filter);
    }
    let mut pre = img.clone();
    for p in pre.pixels_mut() {
        let a = p[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(&pre, w, h, filter);
    for p in out.pixels_mut() {
        let a = p[3] as u32;
        for c in &mut p.0[..3] {
            if let Some(v) = (*c as u32 * 255 + a / 2).checked_div(a) {
                *c = v.min(255) as u8;
            }
        }
    }
    out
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
/// Transparent pixels keep the terminal's own background.
pub fn render_text(img: &RgbaImage, cols: usize, rows: usize, color: ColorSupport) -> AvatarArt {
    let lines = match color {
        ColorSupport::Ascii => {
            let small = resize(img, cols as u32, rows as u32, FilterType::Triangle);
            (0..rows as u32)
                .map(|y| {
                    (0..cols as u32)
                        .map(|x| {
                            let [r, g, b, a] = small.get_pixel(x, y).0;
                            if a < ALPHA_CUTOFF {
                                ' '
                            } else {
                                terminal::ascii_char_for_luminance(terminal::luminance(r, g, b))
                            }
                        })
                        .collect()
                })
                .collect()
        }
        _ => {
            let small = resize(img, cols as u32, rows as u32 * 2, FilterType::Triangle);
            (0..rows as u32)
                .map(|y| half_block_row(&small, y, color))
                .collect()
        }
    };
    AvatarArt { lines }
}

fn half_block_row(img: &RgbaImage, row: u32, color: ColorSupport) -> String {
    let mut line = String::with_capacity(img.width() as usize * 24);
    let mut last: Option<Cell> = None;
    let opaque = |x: u32, y: u32| {
        let [r, g, b, a] = img.get_pixel(x, y).0;
        (a >= ALPHA_CUTOFF).then_some([r, g, b])
    };
    for x in 0..img.width() {
        let cell = match (opaque(x, row * 2), opaque(x, row * 2 + 1)) {
            (Some(t), Some(b)) => {
                let (t, b) = quantize_pair(t, b, color);
                Cell::Both(t, b)
            }
            (Some(t), None) => Cell::Top(quantize_pair(t, t, color).0),
            (None, Some(b)) => Cell::Bottom(quantize_pair(b, b, color).0),
            (None, None) => Cell::Empty,
        };
        if last != Some(cell) {
            match cell {
                Cell::Both(t, b) => push_sgr(&mut line, t, Some(b), color),
                Cell::Top(c) | Cell::Bottom(c) => push_sgr(&mut line, c, None, color),
                Cell::Empty => line.push_str("\x1b[0m"),
            }
            last = Some(cell);
        }
        line.push(match cell {
            Cell::Both(..) | Cell::Top(_) => '▀',
            Cell::Bottom(_) => '▄',
            Cell::Empty => ' ',
        });
    }
    line.push_str("\x1b[0m");
    line
}

/// One text cell of the half-block avatar.
#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Both([u8; 3], [u8; 3]),
    Top([u8; 3]),
    Bottom([u8; 3]),
    Empty,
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

/// Foreground `fg`; background `bg`, or the terminal default when `None`.
fn push_sgr(out: &mut String, fg: [u8; 3], bg: Option<[u8; 3]>, color: ColorSupport) {
    let _ = match color {
        ColorSupport::Color256 => write!(out, "\x1b[38;5;{}", fg[0]),
        ColorSupport::Color16 => write!(
            out,
            "\x1b[{}",
            if fg[0] < 8 { 30 + fg[0] } else { 82 + fg[0] }
        ),
        _ => write!(out, "\x1b[38;2;{};{};{}", fg[0], fg[1], fg[2]),
    };
    let _ = match (bg, color) {
        (None, _) => write!(out, ";49m"),
        (Some(b), ColorSupport::Color256) => write!(out, ";48;5;{}m", b[0]),
        (Some(b), ColorSupport::Color16) => {
            write!(out, ";{}m", if b[0] < 8 { 40 + b[0] } else { 92 + b[0] })
        }
        (Some(b), _) => write!(out, ";48;2;{};{};{}m", b[0], b[1], b[2]),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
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
        let img = RgbaImage::from_pixel(10, 10, image::Rgba([10, 20, 30, 255]));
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
    fn transparency_is_kept() {
        let mut png = Vec::new();
        let img = RgbaImage::from_pixel(2, 2, image::Rgba([255, 255, 255, 0]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(&png).unwrap().get_pixel(0, 0).0[3], 0);
    }

    #[test]
    fn transparent_pixels_use_the_terminal_background() {
        // Left half transparent, right half opaque red, except the bottom
        // pixel of the last column: that cell only has its top half.
        let img = RgbaImage::from_fn(4, 4, |x, y| {
            if x < 2 || (x == 3 && y == 3) {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([200, 0, 0, 255])
            }
        });
        let art = render_text(&img, 4, 2, ColorSupport::TrueColor);
        assert!(art.lines.iter().all(|l| visible_width(l) == 4));
        let plain: String = art.lines[1]
            .chars()
            .filter(|c| !c.is_ascii_control())
            .collect();
        assert!(art.lines[1].starts_with("\x1b[0m  "), "{:?}", plain);
        assert!(art.lines[1].contains(";49m▀"));
        let ascii = render_text(&img, 4, 2, ColorSupport::Ascii);
        assert!(ascii.lines.iter().all(|l| l.starts_with("  ")));
    }

    #[test]
    fn resize_does_not_darken_transparent_edges() {
        let img = RgbaImage::from_fn(8, 8, |x, _| {
            if x < 4 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([250, 250, 250, 255])
            }
        });
        let small = resize(&img, 4, 4, FilterType::Triangle);
        for p in small.pixels().filter(|p| p[3] > 0) {
            assert!(p[0] >= 240, "{:?}", p);
        }
    }
}
