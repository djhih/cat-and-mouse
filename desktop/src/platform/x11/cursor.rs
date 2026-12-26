// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Finds out what the pointer looks like at the moment: an arrow, an hourglass, something special or nothing.
//! Most programs give their cursors the names from the theme. Chromium, Electron and everything that uses xcb-cursor (i3)
//! do not; their pictures are compared with those of the theme.
use crate::app::Shape;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::{env, fs};

const ARROWS: [&str; 4] = ["left_ptr", "default", "arrow", "top_left_arrow"];
/// The last three are what older toolkits call "progress".
const BUSY: [&str; 8] = [
    "watch", "wait", "progress", "left_ptr_watch", "half-busy",
    "00000000000000020006000e7e9ffc3f", "08e8e1c95fe2fc01f976f1e063a24ccd", "3ecb610c1bf2410f44200f48c40d3599",
];

/// Pixels below this are not noticed by anybody.
const VISIBLE_ALPHA: u32 = 32;

#[derive(Default)]
pub struct Cursors {
    theme: Option<String>,
    known: HashMap<u64, Shape>,
    animation: Option<Animation>,
}

/// The server announces an animated cursor with its name and number 0, and then every picture of it as if it were a new
/// cursor without a name. Their numbers follow each other, because one program makes them all at once.
struct Animation { named: bool, first: u32, last: u32, repeats: bool }

/// The name decides; None without one.
pub fn by_name(name: &str) -> Option<Shape> {
    match name {
        "" => None,
        _ if ARROWS.contains(&name) => Some(Shape::Arrow),
        _ if BUSY.contains(&name) => Some(Shape::Busy),
        _ => Some(Shape::Special),
    }
}

fn fingerprint(width: u32, height: u32, pixels: &[u32]) -> u64 {
    let mut hasher = DefaultHasher::new();
    (width, height, pixels).hash(&mut hasher);
    hasher.finish()
}

impl Cursors {
    /// Whether the cursor with this number has to be looked at, or is only the next picture of the animation.
    pub fn is_new(&mut self, number: u32, named: bool) -> bool {
        if number == 0 {
            self.animation = Some(Animation { named, first: 0, last: 0, repeats: false });
            return true;
        }
        let Some(animation) = self.animation.as_mut().filter(|_| !named) else { return true };
        if animation.first == 0 {
            (animation.first, animation.last) = (number, number);
            return !animation.named;
        }
        animation.repeats |= number == animation.first;
        let end = if animation.repeats { animation.last } else { animation.last + 1 };
        if !(animation.first..=end).contains(&number) {
            self.animation = None;
            return true;
        }
        animation.last = animation.last.max(number);
        false
    }

    /// `theme` is the name from the X resources; the pictures are only read once there is something to compare.
    pub fn classify(&mut self, name: &str, width: u16, height: u16, pixels: &[u32], theme: &str) -> Shape {
        if pixels.iter().all(|pixel| pixel >> 24 <= VISIBLE_ALPHA) {
            return Shape::Hidden;
        }
        let print = fingerprint(width.into(), height.into(), pixels);
        if let Some(shape) = by_name(name) {
            if shape != Shape::Special {   // helps where the theme is not where it should be
                self.known.insert(print, shape);
            }
            return shape;
        }
        if self.theme.as_deref() != Some(theme) {
            self.known.clear();
            for (names, shape) in [(&ARROWS[..], Shape::Arrow), (&BUSY[..5], Shape::Busy)] {
                for file in names.iter().filter_map(|name| find(theme, name, 0).or_else(|| find("default", name, 0))) {
                    self.known.extend(pictures(&file).unwrap_or_default().into_iter().map(|print| (print, shape)));
                }
            }
            self.theme = Some(theme.into());
        }
        self.known.get(&print).copied().unwrap_or(Shape::Special)
    }
}

/// Reads a cursor of a theme or of the themes it is based on.
fn find(theme: &str, name: &str, depth: u32) -> Option<Vec<u8>> {
    let paths = env::var("XCURSOR_PATH").unwrap_or_else(|_| "~/.local/share/icons:~/.icons:/usr/share/icons:/usr/share/pixmaps".into());
    let home = env::var("HOME").unwrap_or_default();
    let folders: Vec<PathBuf> = paths.split(':').map(|path| PathBuf::from(path.replacen('~', &home, 1)).join(theme)).collect();
    if let Some(file) = folders.iter().find_map(|folder| fs::read(folder.join("cursors").join(name)).ok()) {
        return Some(file);
    }
    if depth > 8 {   // themes that are based on each other
        return None;
    }
    let index = folders.iter().find_map(|folder| fs::read_to_string(folder.join("index.theme")).ok())?;
    let parents = index.lines().find_map(|line| line.trim_start().strip_prefix("Inherits")?.trim_start().strip_prefix('='))?;
    parents.split([',', ';', ' ']).filter(|parent| !parent.is_empty() && *parent != theme).find_map(|parent| find(parent, name, depth + 1))
}

/// Fingerprints of all pictures in an Xcursor file.
fn pictures(file: &[u8]) -> Option<Vec<u64>> {
    const IMAGE: u32 = 0xfffd_0002;
    let word = |at: usize| file.get(at..at.checked_add(4)?).map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()));
    if file.get(..4)? != b"Xcur" {
        return None;
    }
    let (header, count) = (word(4)? as usize, word(12)? as usize);
    let mut prints = Vec::new();
    for entry in 0..count.min(4096) {
        let at = header + entry * 12;
        let (kind, chunk) = (word(at)?, word(at + 8)? as usize);
        if kind != IMAGE {
            continue;
        }
        let (width, height) = (word(chunk + 16)?, word(chunk + 20)?);
        let start = chunk + word(chunk)? as usize;
        let length = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        let pixels: Vec<u32> = file.get(start..start.checked_add(length)?)?.as_chunks().0.iter().map(|&pixel| u32::from_le_bytes(pixel)).collect();
        prints.push(fingerprint(width, height, &pixels));
    }
    Some(prints)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(images: &[(u32, u32, u32)]) -> Vec<u8> {   // nominal size, side, colour
        let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
        let mut out = [b"Xcur".to_vec(), words(&[16, 0x10000, images.len() as u32])].concat();
        let mut at = 16 + 12 * images.len() as u32;
        for &(size, side, _) in images {
            out.extend(words(&[0xfffd_0002, size, at]));
            at += 36 + side * side * 4;
        }
        for &(size, side, color) in images {
            out.extend(words(&[36, 0xfffd_0002, size, 1, side, side, 0, 0, 50]));
            out.extend(words(&vec![color; (side * side) as usize]));
        }
        out
    }

    #[test]
    fn reads_all_pictures() {
        let prints = pictures(&file(&[(24, 3, 7), (24, 3, 8), (32, 4, 9)])).unwrap();
        assert_eq!(prints, [fingerprint(3, 3, &[7; 9]), fingerprint(3, 3, &[8; 9]), fingerprint(4, 4, &[9; 16])]);
    }

    #[test]
    fn looks_only_once_at_an_animation() {
        for (named, looks) in [(true, [true, false]), (false, [true, true])] {
            let mut cursors = Cursors::default();
            assert!(cursors.is_new(50, true));
            assert_eq!([cursors.is_new(0, named), cursors.is_new(60, false)], looks);
            for number in [61, 62, 63, 60, 61] {
                assert!(!cursors.is_new(number, false));
            }
            assert!(cursors.is_new(64, false), "made right after the animation, but not part of it");
            assert!(cursors.is_new(61, false) && cursors.is_new(0, named) && cursors.is_new(9, true));
        }
    }

    #[test]
    fn damaged_files_are_harmless() {
        let whole = file(&[(24, 3, 7), (32, 4, 9)]);
        for length in 0..whole.len() {
            assert!(pictures(&whole[..length]).is_none());
        }
        let mut huge = whole.clone();
        huge[56..64].fill(0xff);   // width and height of the first picture
        assert!(pictures(&huge).is_none());
    }

    #[test]
    fn names_and_pictures_decide() {
        let mut cursors = Cursors::default();
        let solid = [0xff00_0000; 4];
        assert_eq!(cursors.classify("left_ptr", 2, 2, &solid, "no such theme"), Shape::Arrow);
        assert_eq!(cursors.classify("text", 2, 2, &solid, "no such theme"), Shape::Special);
        assert_eq!(cursors.classify("text", 2, 2, &[0; 4], "no such theme"), Shape::Hidden);
        assert_eq!(cursors.classify("", 1, 1, &[0xffff_ffff], "no such theme"), Shape::Special);
        assert_eq!(cursors.classify("watch", 1, 1, &[0xffff_ffff], "no such theme"), Shape::Busy);
        assert_eq!(cursors.classify("", 1, 1, &[0xffff_ffff], "no such theme"), Shape::Busy, "remembers named pictures");
    }
}
