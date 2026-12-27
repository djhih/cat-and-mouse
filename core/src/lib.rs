// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The part of Cat and Mouse that knows neither KWin nor Qt, behind a small C interface.
//!
//! A panic in here would be a panic of the compositor. With `panic = "abort"` it would end KWin and with it every
//! program that cannot reconnect. So every entry point catches it, marks the core as broken and returns false from then
//! on; the effect then switches itself off and the ordinary pointer returns.
#![deny(unsafe_op_in_unsafe_fn)]

// The promise above holds only if panics unwind. A build without that must not come into being. (WebAssembly cannot unwind;
// there a panic ends the module, and the script around it notices.)
#[cfg(all(not(panic = "unwind"), not(target_arch = "wasm32")))]
compile_error!("build with -C panic=unwind, or a mistake in here ends the compositor");

pub mod art;
pub mod behavior;
pub mod gallery;
pub mod geom;
mod props;
pub mod raster;
mod rig;

use art::{FrameSpec, Palette, Style};
use behavior::{Axis, Behavior, Settings};
use gallery::{Gallery, Key};
use geom::{P2, p2};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pose {
    #[default] Idle, Walk, Run, Sit, Load, LieDown, Sleep, WakeUp, SwatLeft, SwatRight, BothPaws, Drag, SpinFall, Purr, Stretch, Meow, Roll,
}
impl Pose {
    pub const COUNT: usize = 17;
    pub const ALL: [Pose; Pose::COUNT] = {
        use Pose::*;
        [Idle, Walk, Run, Sit, Load, LieDown, Sleep, WakeUp, SwatLeft, SwatRight, BothPaws, Drag, SpinFall, Purr, Stretch, Meow, Roll]
    };
}

/// Direction the cat looks at on screen, clockwise. Down faces the viewer, Up shows its back.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing { Left, UpLeft, Up, UpRight, Right, DownRight, Down, DownLeft }
impl Facing {
    pub const ALL: [Facing; 8] = [Facing::Left, Facing::UpLeft, Facing::Up, Facing::UpRight, Facing::Right, Facing::DownRight, Facing::Down, Facing::DownLeft];
}

#[derive(Default)]
pub struct CatCore { behavior: Behavior, gallery: Gallery, broken: bool }

// These, behavior::Settings and geom::P2 have to match src/core/core.h and core/web/core.js.

/// What to draw; see FrameSpec. spinner: -1 for none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CatFrame { pose: i32, frame: i32, facing: i32, spinner: i32, loudness: f64, tail: f64 }

/// Pictures with equal keys are equal, as long as palette and size stay the same. next_tick_ms: -1 for never.
#[repr(C)]
pub struct CatOutput { picture: CatFrame, key: u64, x: f64, y: f64, anchor_x: f64, anchor_y: f64, next_tick_ms: i32 }

/// Colours are 0xRRGGBB.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CatPalette { fur: u32, patch: u32, eye: u32, outline: u32, style: u32 }

/// Runs `work` on the core unless it is null or broken; a panic breaks it.
///
/// # Safety
/// `core` is null or comes from cat_new, is not freed yet, and nobody else uses it during the call.
unsafe fn enter(core: *mut CatCore, work: impl FnOnce(&mut CatCore) -> Option<()>) -> bool {
    // SAFETY: promised by the caller.
    let Some(core) = (unsafe { core.as_mut() }).filter(|core| !core.broken) else { return false };
    // The state may be half changed after a panic, which is why it is never used again.
    let done = catch_unwind(AssertUnwindSafe(|| work(core)));
    core.broken = done.is_err();
    matches!(done, Ok(Some(())))
}

#[unsafe(no_mangle)]
pub extern "C" fn cat_new() -> *mut CatCore {
    catch_unwind(|| Box::into_raw(Box::<CatCore>::default())).unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `core` is null or comes from cat_new and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cat_free(core: *mut CatCore) {
    if !core.is_null() {
        // SAFETY: promised by the caller.
        let core = unsafe { Box::from_raw(core) };
        let _ = catch_unwind(AssertUnwindSafe(|| drop(core)));
    }
}

macro_rules! entry_points {
    ($($(#[$doc:meta])* fn $name:ident($core:ident $(, $arg:ident: $type:ty)*) $body:block)*) => {$(
        $(#[$doc])*
        /// # Safety
        /// As for `enter`. Pointers have to be valid for the time of the call.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(core: *mut CatCore $(, $arg: $type)*) -> bool {
            // SAFETY: promised by the caller.
            unsafe { enter(core, |$core| { $body; Some(()) }) }
        }
    )*};
}

entry_points! {
    fn cat_reset(core, x: f64, y: f64, now: i64) { core.behavior.reset(p2(x, y), now) }
    fn cat_pointer_moved(core, x: f64, y: f64, warp: bool, now: i64) { core.behavior.pointer_moved(p2(x, y), warp, now) }
    /// button: one bit of Qt::MouseButton
    fn cat_button(core, button: u32, pressed: bool, now: i64) {
        if pressed { core.behavior.button_pressed(button, now) } else { core.behavior.button_released(button, now) }
    }
    fn cat_scrolled(core, vertical: bool, delta: f64, now: i64) {
        core.behavior.scrolled(if vertical { Axis::Vertical } else { Axis::Horizontal }, delta, now)
    }
    fn cat_volume_changed(core, fraction: f64, now: i64) { core.behavior.volume_changed(fraction, now) }
    fn cat_set_busy(core, busy: bool, now: i64) { core.behavior.set_busy(busy, now) }
    fn cat_set_settings(core, settings: Settings) { core.behavior.set_settings(settings) }
}

/// # Safety
/// As for `enter`; `out` points to writable memory for one CatOutput.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cat_advance(core: *mut CatCore, now: i64, out: *mut CatOutput) -> bool {
    let work = |core: &mut CatCore| {
        let o = core.behavior.advance(now);
        let p = &o.picture;
        let output = CatOutput {
            picture: CatFrame { pose: p.pose as i32, frame: p.frame, facing: p.facing as i32, spinner: p.spinner.unwrap_or(-1), loudness: p.loudness, tail: p.tail },
            key: Key::of(p).number(), x: o.position.x, y: o.position.y, anchor_x: o.anchor.x, anchor_y: o.anchor.y, next_tick_ms: o.next_tick_ms.unwrap_or(-1),
        };
        // SAFETY: promised by the caller.
        unsafe { out.write(output) };
        Some(())
    };
    // SAFETY: promised by the caller.
    unsafe { enter(core, work) }
}

/// Larger pictures would overflow the sums of fill_corners. The settings end far below.
const MAX_SIZE: u32 = 1300;

/// `size` as a length, or None if it is impossible.
fn length(size: u32) -> Option<usize> { (1..=MAX_SIZE).contains(&size).then_some(size as usize) }

/// Copies a picture.
///
/// # Safety
/// `out` is null or points to memory for as many pixels. It may be uninitialised, so no reference to it is made.
unsafe fn copy_out(pixels: &[u32], out: *mut u32) -> Option<()> {
    // SAFETY: promised by the caller; `pixels` belongs to the core, so the two cannot overlap.
    (!out.is_null()).then(|| unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), out, pixels.len()) })
}

/// Hands over a square picture of premultiplied 0xAARRGGBB pixels. False for impossible poses or sizes.
///
/// # Safety
/// As for `enter`; `out` points to writable memory for `size` * `size` pixels.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cat_render(core: *mut CatCore, frame: CatFrame, palette: CatPalette, size: u32, out: *mut u32) -> bool {
    let work = |core: &mut CatCore| {
        let pixels = core.gallery.picture(Key::of(&frame.spec()?), &palette.palette(), length(size)?);
        // SAFETY: promised by the caller.
        unsafe { copy_out(pixels, out) }
    };
    // SAFETY: promised by the caller.
    unsafe { enter(core, work) }
}

/// The marker at the pointer: a dot with a light ring. `color` is 0xRRGGBB.
///
/// # Safety
/// As for cat_render.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cat_render_dot(core: *mut CatCore, color: u32, size: u32, out: *mut u32) -> bool {
    let work = |_: &mut CatCore| {
        let image = art::render_dot(length(size)?, color & 0xffffff);
        // SAFETY: promised by the caller.
        unsafe { copy_out(&image.pixels, out) }
    };
    // SAFETY: promised by the caller.
    unsafe { enter(core, work) }
}

impl CatFrame {
    fn spec(self) -> Option<FrameSpec> {
        Some(FrameSpec {
            pose: *Pose::ALL.get(usize::try_from(self.pose).ok()?)?, frame: self.frame, facing: *Facing::ALL.get(usize::try_from(self.facing).ok()?)?,
            loudness: self.loudness, tail: self.tail, spinner: (self.spinner >= 0).then_some(self.spinner),
        })
    }
}
impl CatPalette {
    fn palette(self) -> Palette {
        Palette {
            fur: self.fur & 0xffffff, patch: self.patch & 0xffffff, eye: self.eye & 0xffffff, outline: self.outline & 0xffffff,
            style: Style::of(self.style),
        }
    }
}

#[repr(C)]
pub struct CatTiming { frames: i32, ms: i32, loops: bool }

/// All zero for impossible poses.
#[unsafe(no_mangle)]
pub extern "C" fn cat_timing(pose: i32) -> CatTiming {
    match usize::try_from(pose).ok().and_then(|pose| Pose::ALL.get(pose)) {
        Some(&pose) => CatTiming { frames: art::frame_count(pose), ms: art::frame_duration_ms(pose), loops: art::is_looping(pose) },
        None => CatTiming { frames: 0, ms: 0, loops: false },
    }
}

/// The canvas point (0..96) that belongs on the pointer hotspot.
#[unsafe(no_mangle)]
pub extern "C" fn cat_anchor(facing: i32) -> P2 {
    usize::try_from(facing).ok().and_then(|facing| Facing::ALL.get(facing)).map_or(P2::ZERO, |&facing| art::anchor(facing))
}

/// id: 0 Calico, 1 Black, 2 Orange, 3 Gray, 4 Siamese, 5 White, 6 custom; style: the place in Style::ALL
#[unsafe(no_mangle)]
pub extern "C" fn cat_palette(id: u32, style: u32) -> CatPalette {
    let p = art::builtin_palette(id, Style::of(style));
    CatPalette { fur: p.fur, patch: p.patch, eye: p.eye, outline: p.outline, style }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raster::Scratch;

    #[test]
    fn a_panic_breaks_the_core_but_not_the_caller() {
        let core = cat_new();
        let mut out = std::mem::MaybeUninit::uninit();
        // SAFETY: the core is alive until cat_free, and `out` is an ordinary variable.
        unsafe {
            assert!(cat_advance(core, 1, out.as_mut_ptr()));
            assert!(!enter(core, |_| panic!("on purpose")));
            assert!(!cat_advance(core, 2, out.as_mut_ptr()) && !cat_reset(core, 0.0, 0.0, 3), "a broken core does nothing any more");
            cat_free(core);
        }
    }

    #[test]
    fn impossible_requests_are_refused_and_nothing_is_written() {
        let core = cat_new();
        let frame = CatFrame { pose: 0, frame: 0, facing: 0, spinner: -1, loudness: 0.0, tail: 0.0 };
        let palette = cat_palette(1, 0);
        let mut memory = vec![7; 1400 * 1400];
        let out = memory.as_mut_ptr();
        // SAFETY: as above; the memory is large enough for all sizes that are tried.
        unsafe {
            for size in [0, MAX_SIZE + 1, 1400] {
                assert!(!cat_render(core, frame, palette, size, out) && !cat_render_dot(core, 0xff, size, out));
            }
            assert!(!cat_render(core, CatFrame { pose: 99, ..frame }, palette, 90, out) && !cat_render(core, CatFrame { facing: -1, ..frame }, palette, 90, out));
            assert!(!cat_render(core, frame, palette, 90, std::ptr::null_mut()));
            assert!(memory.iter().all(|&pixel| pixel == 7));
            assert!(cat_render(core, frame, palette, 90, out));
            assert!(memory[..8100].iter().any(|&pixel| pixel != 7) && memory[8100..].iter().all(|&pixel| pixel == 7), "only the picture is written");
            cat_free(core);
        }
    }

    /// Debug assertions and overflow checks are on in this test, so it also searches for hidden mistakes.
    #[test]
    fn every_frame_is_drawn_inside_the_canvas() {
        std::thread::scope(|scope| {
            for style in Style::ALL {
                scope.spawn(move || draw_everything(style));
            }
        });
    }
    fn draw_everything(style: Style) {
        let mut scratch = Scratch::default();
        for (n, pose) in Pose::ALL.into_iter().enumerate() {
            for facing in Facing::ALL {
                for frame in 0..art::frame_count(pose) {
                    for tail in [-1.0, 0.0, 1.0] {
                        let spec = FrameSpec { pose, frame, facing, loudness: f64::from(frame % 3) / 2.0, tail, spinner: Some(frame) };
                        let size = 90 + n % 3;
                        let image = art::render(&spec, &art::builtin_palette(frame as u32 % 6, style), size, &mut scratch);
                        assert!(image.pixels.iter().any(|p| p >> 24 == 255), "{style:?} {spec:?} is empty");
                        let inside = |i: usize| (1..size - 1).contains(&(i % size)) && (1..size - 1).contains(&(i / size));
                        assert!(image.pixels.iter().enumerate().all(|(i, p)| inside(i) || p >> 24 < 64), "{style:?} {spec:?} runs into the edge");
                    }
                }
            }
            for size in [1, 7, 12, 16, 18, 24] {   // tiny ones once were full of blotches
                let spec = FrameSpec { pose, frame: 1, facing: Facing::Left, loudness: 0.5, tail: 0.0, spinner: None };
                assert_eq!(art::render(&spec, &art::builtin_palette(1, style), size, &mut scratch).pixels.len(), size * size);
            }
        }
    }
}
