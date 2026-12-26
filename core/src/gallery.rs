// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Draws pictures and keeps those used lately. The cat consists of flat colours, so storing runs of equal pixels makes a
//! frame 2.5 times (at 72 px) to 8 times (at 320 px) smaller, and unpacking it is far quicker than drawing it again.
use crate::art::{FrameSpec, Palette, frame_count, is_looping, render};
use crate::{Facing, Pose, raster::Scratch};
use std::collections::HashMap;

const LIMIT: usize = 8 << 20;   // bytes; about 760 frames of 90 px. Wild movement needs more, and then some are drawn again
const LOUDNESS_STEPS: f64 = 10.0;
const TAIL_STEPS: f64 = 7.0;

/// Equal keys mean equal pictures. Loudness and tail are rounded to steps that nobody can tell apart, and whatever a pose
/// does not show is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key { pose: Pose, facing: Facing, frame: u8, loudness: u8, tail: i8, spinner: i8 }

impl Key {
    pub fn of(spec: &FrameSpec) -> Key {
        let pose = spec.pose;
        let count = frame_count(pose);
        let tail = if spec.tail.is_finite() { spec.tail.clamp(-1.0, 1.0) } else { 0.0 };
        let tail = match pose {
            Pose::Idle | Pose::Walk | Pose::Run => tail,
            Pose::SwatLeft | Pose::SwatRight => tail.min(0.4),
            _ => 0.0,
        };
        let loud = pose == Pose::Meow && spec.loudness > 0.0;
        Key {
            pose, facing: spec.facing,
            frame: if is_looping(pose) { spec.frame.rem_euclid(count) } else { spec.frame.clamp(0, count - 1) } as u8,
            loudness: if loud { (spec.loudness.min(1.0) * LOUDNESS_STEPS).round().max(1.0) as u8 } else { 0 },   // only silence is silent
            tail: (tail * TAIL_STEPS).round() as i8,
            spinner: spec.spinner.filter(|_| pose != Pose::Load).map_or(-1, |step| step.rem_euclid(8) as i8),
        }
    }
    fn spec(self) -> FrameSpec {
        FrameSpec {
            pose: self.pose, frame: self.frame.into(), facing: self.facing, loudness: f64::from(self.loudness) / LOUDNESS_STEPS,
            tail: f64::from(self.tail) / TAIL_STEPS, spinner: (self.spinner >= 0).then_some(self.spinner.into()),
        }
    }
    /// One number for the C interface, never 0.
    pub fn number(self) -> u64 {
        [self.pose as u8, self.facing as u8, self.frame, self.loudness, self.tail as u8, self.spinner as u8].iter().fold(1, |n, &part| n << 8 | u64::from(part))
    }
}

struct Stored { runs: Box<[(u32, u32)]>, used: u64 }   // runs of (length, pixel), and when they were last used

#[derive(Default)]
pub struct Gallery { stored: HashMap<(Key, Palette, usize), Stored>, bytes: usize, clock: u64, pixels: Vec<u32>, scratch: Scratch }

impl Gallery {
    /// `size` x `size` premultiplied 0xAARRGGBB pixels.
    pub fn picture(&mut self, key: Key, palette: &Palette, size: usize) -> &[u32] {
        self.clock += 1;
        if let Some(stored) = self.stored.get_mut(&(key, *palette, size)) {
            stored.used = self.clock;
            self.pixels.clear();
            for &(length, pixel) in &stored.runs {
                self.pixels.resize(self.pixels.len() + length as usize, pixel);
            }
        } else {
            self.pixels = render(&key.spec(), palette, size, &mut self.scratch).pixels;
            let runs: Box<[_]> = self.pixels.chunk_by(|a, b| a == b).map(|run| (run.len() as u32, run[0])).collect();
            self.bytes += size_of_val(&*runs);
            self.stored.insert((key, *palette, size), Stored { runs, used: self.clock });
            if self.bytes > LIMIT {
                self.forget_half();
            }
        }
        &self.pixels
    }

    /// The half that was not used for longest. Doing it rarely is cheaper than looking for the oldest every time.
    fn forget_half(&mut self) {
        let mut times: Vec<u64> = self.stored.values().map(|stored| stored.used).collect();
        let middle = times.len() / 2;
        let limit = *times.select_nth_unstable(middle).1;
        self.stored.retain(|_, stored| stored.used >= limit);
        self.bytes = self.stored.values().map(|stored| size_of_val(&*stored.runs)).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{Style, builtin_palette};

    const SPEC: FrameSpec = FrameSpec { pose: Pose::Walk, frame: 3, facing: Facing::Left, loudness: 0.3, tail: 0.5, spinner: None };

    #[test]
    fn equal_keys_are_equal_pictures() {
        let key = Key::of(&SPEC);
        assert_eq!(key, Key::of(&FrameSpec { frame: 3 + frame_count(Pose::Walk), loudness: 0.9, tail: 0.51, ..SPEC }));
        assert_eq!(Key::of(&key.spec()), key);
        // The number is all that the other side of the C interface learns about a change.
        let loud = FrameSpec { pose: Pose::Meow, ..SPEC };
        let different = [SPEC, FrameSpec { frame: 4, ..SPEC }, FrameSpec { facing: Facing::Right, ..SPEC }, FrameSpec { pose: Pose::Run, ..SPEC },
                         FrameSpec { tail: -0.5, ..SPEC }, FrameSpec { spinner: Some(0), ..SPEC }, loud, FrameSpec { loudness: 0.8, ..loud }];
        let numbers: std::collections::HashSet<u64> = different.iter().map(|spec| Key::of(spec).number()).collect();
        assert_eq!(numbers.len(), different.len());
        let sit = FrameSpec { pose: Pose::Sit, ..SPEC };
        assert_eq!(Key::of(&sit), Key::of(&FrameSpec { tail: f64::NAN, loudness: 1.0, ..sit }), "a tail on the ground does not swing");
        let mut scratch = Scratch::default();
        let palette = builtin_palette(0, Style::Inked);
        assert!(render(&sit, &palette, 90, &mut scratch).pixels == render(&FrameSpec { tail: -1.0, loudness: 1.0, ..sit }, &palette, 90, &mut scratch).pixels);
        assert_ne!(Key::of(&FrameSpec { pose: Pose::Meow, loudness: 0.01, ..SPEC }), Key::of(&FrameSpec { pose: Pose::Meow, loudness: 0.0, ..SPEC }));
    }

    #[test]
    fn a_stored_picture_is_the_drawn_one() {
        let (mut gallery, key) = (Gallery::default(), Key::of(&SPEC));
        let [black, white] = [1, 5].map(|id| builtin_palette(id, Style::Sticker));
        let first = gallery.picture(key, &black, 90).to_vec();
        assert!(gallery.picture(key, &white, 90) != first && gallery.picture(key, &black, 45).len() == 45 * 45);
        assert_eq!(gallery.stored.len(), 3);
        assert!(gallery.picture(key, &black, 90) == first && gallery.stored.len() == 3, "not drawn again");
    }

    #[test]
    fn stays_small_and_keeps_what_is_in_use() {
        let (mut gallery, palette) = (Gallery::default(), builtin_palette(1, Style::Sticker));
        let mut forgot = false;
        for size in 200..400 {
            let before = gallery.stored.len();
            gallery.picture(Key::of(&SPEC), &palette, size);
            forgot |= gallery.stored.len() < before;
            assert!(gallery.bytes <= LIMIT);
            let count = gallery.stored.len();
            gallery.picture(Key::of(&SPEC), &palette, 200);
            assert_eq!(gallery.stored.len(), count, "forgot a frame that was just used");
        }
        assert!(forgot, "the limit was never reached");
    }
}
