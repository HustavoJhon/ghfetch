//! Inline image encoders: kitty graphics, iTerm2 inline images and sixel.
//!
//! Every encoder receives the avatar already decoded and resizes it to the
//! exact pixel box it will occupy (`cols * cell_w` x `rows * cell_h`) before
//! encoding, so nothing larger than needed is ever transmitted. The avatar
//! stays square: unused box space is left transparent rather than stretched.

use crate::terminal::ImageProtocol;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use std::fmt::Write;

/// Cell size assumed when the terminal does not report one.
pub const FALLBACK_CELL: (u16, u16) = (10, 20);
/// Upper bound for the transmitted image edge, in pixels.
const MAX_EDGE: u32 = 640;
const KITTY_CHUNK: usize = 4096;

/// Returns the escape sequence that draws `img` over `cols` x `rows` cells
/// at the cursor position.
pub fn encode(
    protocol: ImageProtocol,
    img: &RgbaImage,
    cols: usize,
    rows: usize,
    cell: Option<(u16, u16)>,
) -> Option<String> {
    if cols == 0 || rows == 0 {
        return None;
    }
    let (cw, ch) = cell.unwrap_or(FALLBACK_CELL);
    let box_w = (cols as u32 * cw as u32).max(1);
    let box_h = (rows as u32 * ch as u32).max(1);
    let edge = box_w.min(box_h).min(MAX_EDGE);
    let square = crate::avatar::resize(img, edge, edge, FilterType::CatmullRom);

    match protocol {
        ImageProtocol::Kitty => {
            // Scale the box down with the edge cap, keeping its proportions.
            let scale = edge as f64 / box_w.min(box_h) as f64;
            let cw_px = ((box_w as f64 * scale).round() as u32).max(edge);
            let ch_px = ((box_h as f64 * scale).round() as u32).max(edge);
            let mut canvas = RgbaImage::new(cw_px, ch_px);
            image::imageops::replace(&mut canvas, &square, 0, 0);
            let png = png_rgba(&canvas)?;
            Some(kitty(&png, cols, rows))
        }
        ImageProtocol::Iterm2 => {
            let png = png_rgba(&square)?;
            Some(iterm2(&png, cols, rows))
        }
        ImageProtocol::Sixel => Some(sixel(&square)),
    }
}

fn png_rgba(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(64 * 1024);
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, PngFilter::Adaptive)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(out)
}

/// Kitty graphics protocol: transmit-and-display a PNG, chunked.
///
/// `q=2` suppresses every reply so nothing is ever written back into the
/// shell's input, and `C=1` keeps the cursor where it was.
pub fn kitty(png: &[u8], cols: usize, rows: usize) -> String {
    let data = base64(png);
    let mut out = String::with_capacity(data.len() + data.len() / KITTY_CHUNK * 16 + 64);
    let chunks: Vec<&str> = data
        .as_bytes()
        .chunks(KITTY_CHUNK)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect();
    let last = chunks.len().saturating_sub(1);
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i != last);
        if i == 0 {
            let _ = write!(
                out,
                "\x1b_Ga=T,f=100,q=2,C=1,c={},r={},m={};{}\x1b\\",
                cols, rows, more, chunk
            );
        } else {
            let _ = write!(out, "\x1b_Gm={};{}\x1b\\", more, chunk);
        }
    }
    out
}

/// iTerm2 inline image (OSC 1337), sized in cells with aspect preserved.
pub fn iterm2(png: &[u8], cols: usize, rows: usize) -> String {
    format!(
        "\x1b]1337;File=inline=1;size={};width={};height={};preserveAspectRatio=1:{}\x07",
        png.len(),
        cols,
        rows,
        base64(png)
    )
}

/// Sixel with a NeuQuant palette (up to 256 colors) and run-length coding.
pub fn sixel(img: &RgbaImage) -> String {
    let (w, h) = img.dimensions();
    // Sixel has no partial transparency: pixels under the cutoff are simply
    // not drawn (and stay transparent thanks to P2=1).
    let visible = |p: &image::Rgba<u8>| p[3] >= crate::avatar::ALPHA_CUTOFF;
    let mut opaque: Vec<u8> = img
        .pixels()
        .filter(|p| visible(p))
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    if opaque.is_empty() {
        opaque.extend_from_slice(&[0, 0, 0, 255]);
    }
    let nq = color_quant::NeuQuant::new(10, 256, &opaque);
    let palette = nq.color_map_rgb();
    let indices: Vec<Option<u8>> = img
        .pixels()
        .map(|p| visible(p).then(|| nq.index_of(&[p[0], p[1], p[2], 255]) as u8))
        .collect();
    let colors = palette.len() / 3;

    let mut out = String::with_capacity((w * h) as usize / 2 + 4096);
    // P2=1: pixels that are not drawn stay transparent. With the default
    // (P2=0) terminals such as foot fill them with color register 0, which
    // shows up as a black bar wherever the image does not cover its cells.
    let _ = write!(out, "\x1bP0;1q\"1;1;{};{}", w, h);
    for i in 0..colors {
        let c = &palette[i * 3..i * 3 + 3];
        let pct = |v: u8| (v as u32 * 100 + 127) / 255;
        let _ = write!(out, "#{};2;{};{};{}", i, pct(c[0]), pct(c[1]), pct(c[2]));
    }

    let w = w as usize;
    let h = h as usize;
    let mut used = vec![false; colors];
    let mut row_bits = vec![0u8; w];
    for band in (0..h).step_by(6) {
        let band_h = (h - band).min(6);
        used.iter_mut().for_each(|u| *u = false);
        for y in band..band + band_h {
            for idx in indices[y * w..(y + 1) * w].iter().flatten() {
                used[*idx as usize] = true;
            }
        }
        let mut first = true;
        for (color, _) in used.iter().enumerate().filter(|(_, u)| **u) {
            for (x, bits) in row_bits.iter_mut().enumerate() {
                *bits = 0;
                for dy in 0..band_h {
                    if indices[(band + dy) * w + x] == Some(color as u8) {
                        *bits |= 1 << dy;
                    }
                }
            }
            if !first {
                out.push('$');
            }
            first = false;
            let _ = write!(out, "#{}", color);
            push_runs(&mut out, &row_bits);
        }
        out.push('-');
    }
    out.push_str("\x1b\\");
    out
}

fn push_runs(out: &mut String, bits: &[u8]) {
    let mut i = 0;
    while i < bits.len() {
        let b = bits[i];
        let mut j = i;
        while j < bits.len() && bits[j] == b {
            j += 1;
        }
        let ch = (b + 63) as char;
        let n = j - i;
        if n > 3 {
            let _ = write!(out, "!{}{}", n, ch);
        } else {
            for _ in 0..n {
                out.push(ch);
            }
        }
        i = j;
    }
}

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(n: u32) -> RgbaImage {
        RgbaImage::from_fn(n, n, |x, y| {
            image::Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255])
        })
    }

    #[test]
    fn sixel_skips_transparent_pixels() {
        // Top band fully transparent, bottom band opaque.
        let img = RgbaImage::from_fn(4, 12, |_, y| {
            image::Rgba([200, 10, 10, if y < 6 { 0 } else { 255 }])
        });
        let s = sixel(&img);
        let body = s.split_once("\x1b\\").map_or(s.as_str(), |x| x.0);
        let bands: Vec<&str> = body.split('-').collect();
        // The first band holds only the palette ("#i;2;r;g;b"): no color is
        // selected, so nothing is drawn there.
        let last = bands[0].rsplit('#').next().unwrap();
        assert!(
            last.contains(";2;") && last.split(';').count() == 5,
            "{}",
            last
        );
        assert!(bands[1].starts_with('#'));
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn kitty_is_chunked_quiet_and_sized_in_cells() {
        let payload = vec![7u8; 10_000];
        let s = kitty(&payload, 20, 10);
        let parts: Vec<&str> = s.split("\x1b\\").filter(|p| !p.is_empty()).collect();
        assert!(parts.len() > 1);
        assert!(parts[0].starts_with("\x1b_Ga=T,f=100,q=2,C=1,c=20,r=10,m=1;"));
        assert!(parts.last().unwrap().starts_with("\x1b_Gm=0;"));
        for p in &parts[1..parts.len() - 1] {
            assert!(p.starts_with("\x1b_Gm=1;"));
        }
        for p in &parts {
            let data = p.split_once(';').unwrap().1;
            assert!(data.len() <= KITTY_CHUNK);
        }
        // A tiny image is a single, final chunk.
        assert!(kitty(b"x", 1, 1).contains(",m=0;"));
    }

    #[test]
    fn iterm2_declares_cell_size_and_payload_length() {
        let s = iterm2(b"abc", 12, 6);
        assert!(s.starts_with("\x1b]1337;File=inline=1;size=3;width=12;height=6;"));
        assert!(s.ends_with(":YWJj\x07"));
    }

    #[test]
    fn sixel_has_raster_attributes_bands_and_terminator() {
        let s = sixel(&gradient(13));
        assert!(s.starts_with("\x1bP0;1q\"1;1;13;13#0;2;"));
        assert!(s.ends_with("-\x1b\\"));
        // 13 rows -> 3 bands of six pixels.
        assert_eq!(s.matches('-').count(), 3);
        assert!(!s[2..s.len() - 2].contains('\x1b'));
    }

    #[test]
    fn encode_resizes_to_the_cell_box_without_stretching() {
        let img = gradient(400);
        for p in [
            ImageProtocol::Kitty,
            ImageProtocol::Iterm2,
            ImageProtocol::Sixel,
        ] {
            assert!(encode(p, &img, 0, 5, Some((10, 20))).is_none());
            let s = encode(p, &img, 20, 10, Some((10, 20))).unwrap();
            assert!(!s.is_empty());
        }
        // 20x10 cells of 10x20 px = 200x200: sixel must be exactly that.
        let s = encode(ImageProtocol::Sixel, &img, 20, 10, Some((10, 20))).unwrap();
        assert!(s.starts_with("\x1bP0;1q\"1;1;200;200"));
        // A wide box keeps the avatar square.
        let s = encode(ImageProtocol::Sixel, &img, 30, 10, Some((10, 20))).unwrap();
        assert!(s.starts_with("\x1bP0;1q\"1;1;200;200"));
    }
}
