// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The icon is the face of the cat itself, so there is no picture file to keep up to date. Used by build.rs for the
//! program file and at run time for the notification area, where it has the colours the user chose.
use catcore::art::{CANVAS, FrameSpec, Palette, render};
use catcore::raster::Scratch;
use catcore::{Facing, Pose};

/// The square around the head of a sitting cat that looks at the viewer, in units of the canvas.
const HEAD: (f64, f64, f64) = (28.0, 9.5, 40.0);

/// Straight (not premultiplied) 0xAARRGGBB pixels, `size` x `size`. `opacity` is 0..=255.
pub fn face(size: usize, palette: &Palette, opacity: u32) -> Vec<u32> {
    let (left, top, width) = HEAD;
    let scale = size as f64 / width;
    let canvas = (CANVAS * scale).round() as usize;
    let spec = FrameSpec { pose: Pose::Sit, frame: 0, facing: Facing::Down, loudness: 0.0, tail: 0.0, spinner: None };
    let image = render(&spec, palette, canvas, &mut Scratch::default());
    let (left, top) = ((left * scale).round() as usize, (top * scale).round() as usize);
    let straight = |v: u32| {
        let alpha = v >> 24;
        let part = |shift: u32| ((v >> shift & 255) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255) << shift;
        (alpha * opacity / 255) << 24 | part(16) | part(8) | part(0)
    };
    (0..size * size).map(|i| straight(image.pixels[(top + i / size) * canvas + left + i % size])).collect()
}

/// As in an .ico file: a header, the rows from bottom to top, and a mask that nobody reads any more.
pub fn dib(size: usize, palette: &Palette, opacity: u32) -> Vec<u8> {
    let side = size as u32;
    let header = [40, side, side * 2, 32 << 16 | 1, 0, 0, 0, 0, 0, 0];
    let pixels = face(size, palette, opacity);
    let rows = pixels.chunks_exact(size).rev().flatten();
    let mut bytes: Vec<u8> = header.iter().chain(rows).flat_map(|v| v.to_le_bytes()).collect();
    bytes.resize(bytes.len() + size.div_ceil(32) * 4 * size, 0);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use catcore::art::{Style, builtin_palette};

    /// It fills the icon, and both eyes are in it.
    #[test]
    fn every_style_shows_its_face() {
        for style in Style::ALL {
            let (size, palette) = (64, builtin_palette(1, style));
            let icon = face(size, &palette, 255);
            let filled = icon.iter().filter(|&&pixel| pixel >> 24 > 127).count();
            assert!(filled > size * size / 2, "{style:?} fills {filled} pixels");
            for (side, half) in [("left", 0..size / 2), ("right", size / 2..size)] {
                let eye = (0..size * size).filter(|i| half.contains(&(i % size)) && icon[*i] == 0xff00_0000 | palette.eye).count();
                assert!(eye > 20, "{style:?} has {eye} pixels of the {side} eye");
            }
        }
    }
}
