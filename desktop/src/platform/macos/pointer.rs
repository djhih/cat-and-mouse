// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Hides the ordinary pointer over the windows of all programs, and finds out what it looks like.
//!
//! macOS has no public way to do the first. CGDisplayHideCursor only works for the program in front, unless the
//! connection to the window server has the undocumented property SetsCursorInBackground, which many programs use to
//! share a mouse between computers. If it disappears one day, the ordinary pointer simply stays beside the cat.
//!
//! The property belongs to a second connection, which has no windows. With it on the first one, the system would ask this
//! program for the pointer above our own small windows, which are always under the pointer: it would be an arrow
//! everywhere, and no text beam or hand of another program would ever be seen.
//!
//! The hiding belongs to the connection: if this program dies, however it dies, the window server drops the connection
//! and the pointer is back, at the latest when the mouse moves. Nothing is changed that would outlive the program, which
//! is why the cursors of the system are not replaced by transparent ones and why the property AlwaysOwnsCursor, which
//! would also hide the pointer over the Dock, is not used.
use super::logic::Hiding;
use crate::app::Shape;
use objc2::rc::Retained;
use objc2_app_kit::NSCursor;
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CGPoint, CGRect, CGSize, CFType};
use objc2_core_graphics::{CGBitmapContextCreate, CGContext, CGImage, CGImageAlphaInfo};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::time::{Duration, Instant};

/// How often to look at the shape if nothing tells that it has changed.
const LOOK: Duration = Duration::from_millis(50);

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Looks for a function of a system library at run time. `F` has to be the type of that function.
unsafe fn find<F: Copy>(name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    // SAFETY: the name ends with a zero. -2 is RTLD_DEFAULT: all libraries that are loaded.
    let address = unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) };
    // SAFETY: a pointer has the size of a function pointer; the caller vouches for the type.
    (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
}

/// The second connection with its functions.
struct Background { connection: c_int, hide: unsafe extern "C" fn(c_int) -> c_int, show: unsafe extern "C" fn(c_int) -> c_int }

impl Background {
    /// None if one of the functions is gone or refuses.
    fn open() -> Option<Background> {
        type NewConnection = unsafe extern "C" fn(*const c_void, *mut c_int) -> c_int;
        type SetProperty = unsafe extern "C" fn(c_int, c_int, *const CFString, *const CFType) -> c_int;
        // SAFETY: the types are those that other programs have used for many years. Key and value live longer than the call.
        unsafe {
            let (new, set) = (find::<NewConnection>(c"CGSNewConnection")?, find::<SetProperty>(c"CGSSetConnectionProperty")?);
            let (hide, show) = (find(c"CGSHideCursor")?, find(c"CGSShowCursor")?);
            let (key, value): (CFRetained<CFString>, &CFType) = (CFString::from_static_str("SetsCursorInBackground"), CFBoolean::new(true));
            let mut connection = 0;
            (new(std::ptr::null(), &mut connection) == 0 && set(connection, connection, &*key, value) == 0).then_some(Background { connection, hide, show })
        }
    }
}

pub struct Pointer {
    background: Option<Background>,
    hide: bool,
    specials: bool,
    hiding: Hiding,
    asked: Instant,
    shape: Shape,
    arrow: Option<Look>,
    /// The seed changes with every new picture of the pointer. Reading it costs nothing, unlike the picture.
    seed: Option<unsafe extern "C" fn() -> c_int>,
    last_seed: Option<c_int>,
    looked: Instant,
    /// Old and deprecated, but the only way to notice that the window server has shown the pointer again.
    is_visible: Option<unsafe extern "C" fn() -> c_int>,
}

impl Pointer {
    pub fn new() -> Pointer {
        // SAFETY: both functions take no arguments and return an int.
        let (seed, is_visible) = unsafe { (find(c"CGSCurrentCursorSeed"), find(c"CGCursorIsVisible")) };
        Pointer {
            background: Background::open(), hide: false, specials: true, hiding: Hiding::default(), asked: Instant::now(), shape: Shape::Arrow,
            arrow: Look::of(&NSCursor::arrowCursor()), seed, last_seed: None, looked: Instant::now(), is_visible,
        }
    }

    pub fn wish(&mut self, hide: bool, specials: bool) {
        (self.hide, self.specials) = (hide, specials);
        if !hide {
            self.apply();   // at once: the program may be about to end
        }
    }

    /// Does what was wished for. To be called after every input as well, because the window server has a mind of its own.
    pub fn apply(&mut self) {
        let Some(background) = &self.background else { return };
        let hide = self.hide && !(self.specials && self.shape == Shape::Special);
        // SAFETY: see new().
        let visible = self.is_visible.map(|is_visible| unsafe { is_visible() } != 0);
        let Some((shows, hides)) = self.hiding.next(hide, visible, self.asked.elapsed()) else { return };
        // SAFETY: our own connection, which stays open until the end of the process.
        unsafe {
            for _ in 0..shows {
                (background.show)(background.connection);
            }
            if hides {
                (background.hide)(background.connection);
            }
        }
        self.asked = Instant::now();
    }

    /// The pointer of the program under it, also while it is hidden. Without an answer it counts as an arrow: Apple has
    /// announced that currentSystemCursor will return nil some day.
    pub fn shape(&mut self) -> Shape {
        // SAFETY: see new().
        let seed = self.seed.map(|seed| unsafe { seed() });
        let due = if seed.is_some() { seed != self.last_seed } else { self.looked.elapsed() >= LOOK };
        if due {
            (self.last_seed, self.looked) = (seed, Instant::now());
            #[allow(deprecated)]   // there is no other way
            let look = NSCursor::currentSystemCursor().and_then(|cursor| Look::of(&cursor));
            self.shape = match (&look, &self.arrow) {
                (Some(look), _) if look.is_empty() => Shape::Hidden,
                (Some(look), Some(arrow)) if !look.is_like(arrow) => Shape::Special,
                _ => Shape::Arrow,
            };
        }
        self.shape
    }
}

/// The outline of a pointer, independent of its size and colours: the user can change both in the system settings.
struct Look { spot: (f64, f64), alpha: [u8; Look::SIDE * Look::SIDE] }

impl Look {
    const SIDE: usize = 32;

    fn of(cursor: &NSCursor) -> Option<Look> {
        let (image, spot) = (cursor.image(), cursor.hotSpot());
        let size = image.size();
        // SAFETY: null means the whole picture, and there are no hints.
        let picture: Retained<CGImage> = unsafe { image.CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None) }?;
        let mut alpha = [0; Look::SIDE * Look::SIDE];
        // SAFETY: the buffer has SIDE rows of SIDE bytes and outlives the context. Alpha alone needs no colour space.
        let context = unsafe { CGBitmapContextCreate(alpha.as_mut_ptr().cast(), Look::SIDE, Look::SIDE, 8, Look::SIDE, None, CGImageAlphaInfo::Only.0) }?;
        let side = Look::SIDE as f64;
        CGContext::draw_image(Some(&context), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(side, side)), Some(&picture));
        drop(context);
        (size.width > 0.0 && size.height > 0.0).then_some(Look { spot: (spot.x / size.width, spot.y / size.height), alpha })
    }
    fn is_empty(&self) -> bool { self.alpha.iter().all(|&a| a == 0) }
    /// An arrow with a plus or a menu beside it differs in far more than two percent.
    fn is_like(&self, other: &Look) -> bool {
        let different = self.alpha.iter().zip(&other.alpha).filter(|(a, b)| a.abs_diff(**b) > 96).count();
        different * 50 <= self.alpha.len() && (self.spot.0 - other.spot.0).abs() < 0.1 && (self.spot.1 - other.spot.1).abs() < 0.1
    }
}
