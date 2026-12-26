// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The real pointer. Windows has no way to hide it for all programs, so the arrow and the hourglass are replaced by
//! blank ones. That would outlast this program. Therefore nothing is hidden before a second process, the guard, waits
//! for the end of this one: it brings the cursors back whatever happened. The guard is started in a way that ending
//! the process tree of the cat does not reach it, and if somebody ends the guard, the cursors come back as well.
use super::{MAIN_CLASS, spawn};
use crate::app::Shape;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, SetProcessWorkingSetSize,
    TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const PLAIN: [u32; 3] = [OCR_NORMAL, OCR_WAIT, OCR_APPSTARTING];
/// The last two, a pin and a person, are newer than the constants for them.
const SPECIAL: [u32; 13] = [
    OCR_IBEAM, OCR_CROSS, OCR_UP, OCR_SIZENWSE, OCR_SIZENESW, OCR_SIZEWE, OCR_SIZENS, OCR_SIZEALL, OCR_NO, OCR_HAND, OCR_HELP, 32671, 32672,
];
/// Not documented. The settings of Windows use it for the size of the pointer, which SPI_SETCURSORS can lose.
const SPI_SETCURSORSIZE: u32 = 0x2029;
const NORMAL_SIZE: u32 = 32;

/// Loads the cursors that the user has chosen, whatever took their place. Needs no state, so that it works everywhere.
pub fn restore() -> bool {
    let (mut size, mut length) = (0u32, 4u32);
    // SAFETY: plain values, and `size` is as long as `length` says.
    unsafe {
        let done = SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) != 0;
        let (key, name) = (w!("Control Panel\\Cursors"), w!("CursorBaseSize"));
        let found = RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, null_mut(), (&raw mut size).cast(), &mut length) == 0;
        if found && size > NORMAL_SIZE && size <= 256 {
            SystemParametersInfoW(SPI_SETCURSORSIZE, 0, size as usize as *mut _, 0);
        }
        done
    }
}

/// Some programs use copies of the system's pointers. The hot spot, which makes no difference to an invisible picture,
/// tells that they have copied one of ours.
const ARROW_MARK: (i32, i32) = (5, 11);
const BUSY_MARK: (i32, i32) = (5, 12);

fn empty_cursor((x, y): (i32, i32)) -> HCURSOR {
    let (and, xor) = ([0xffu8; 128], [0u8; 128]);   // 32 x 32 bits: leave every pixel as it is
    // SAFETY: the masks are as large as the size says.
    unsafe { CreateCursor(null_mut(), x, y, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast()) }
}

fn blank(id: u32) {
    let cursor = empty_cursor(if id == OCR_WAIT || id == OCR_APPSTARTING { BUSY_MARK } else { ARROW_MARK });
    // SAFETY: SetSystemCursor takes the cursor over if it succeeds.
    unsafe {
        if !cursor.is_null() && SetSystemCursor(cursor, id) == 0 {
            DestroyCursor(cursor);
        }
    }
}

/// A pointer that a program has brought along. Many hide theirs by showing an empty picture.
fn look_at(cursor: HCURSOR) -> Shape {
    const SIDE: i32 = 32;
    const GRAY: u32 = 0x80_8080;
    // SAFETY: all objects are made here and deleted at the end, null ones are refused. The bitmap has SIDE * SIDE pixels.
    unsafe {
        let mut info: ICONINFO = zeroed();
        if GetIconInfo(cursor, &mut info) == 0 {
            return Shape::Special;
        }
        DeleteObject(info.hbmMask);
        DeleteObject(info.hbmColor);
        let mut format: BITMAPINFO = zeroed();
        format.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIDE, biHeight: SIDE, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let mut pixels = null_mut();
        let device = CreateCompatibleDC(null_mut());
        let bitmap = CreateDIBSection(device, &format, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        let mut empty = false;
        if !bitmap.is_null() {
            let old = SelectObject(device, bitmap);
            let pixels = std::slice::from_raw_parts_mut(pixels.cast::<u32>(), (SIDE * SIDE) as usize);
            pixels.fill(GRAY);
            empty = DrawIconEx(device, 0, 0, cursor, SIDE, SIDE, 0, null_mut(), DI_NORMAL) != 0 && GdiFlush() != 0 && pixels.iter().all(|v| v & 0xff_ffff == GRAY);
            SelectObject(device, old);
        }
        DeleteObject(bitmap);
        DeleteDC(device);
        match (info.xHotspot as i32, info.yHotspot as i32) {
            _ if !empty => Shape::Special,
            ARROW_MARK => Shape::Arrow,
            BUSY_MARK => Shape::Busy,
            _ => Shape::Hidden,
        }
    }
}

pub struct Cursors {
    known: Option<[HCURSOR; 3]>,   // the shared cursors of the system have the same handles in every program
    other: Option<(HCURSOR, Shape)>,
    wanted: Option<bool>,          // hide; true: the special shapes stay
    blanked: Option<bool>,         // the same, as it is
    pub guard: HANDLE,             // the process, or null
    guard_starts: Vec<Instant>,
}

impl Cursors {
    pub fn new() -> Cursors { Cursors { known: None, other: None, wanted: None, blanked: None, guard: null_mut(), guard_starts: Vec::new() } }

    pub fn shape(&mut self, info: &CURSORINFO) -> Shape {
        // SAFETY: loads shared cursors, which are never freed.
        let [arrow, busy @ ..] = self.known.get_or_insert_with(|| PLAIN.map(|id| unsafe { LoadCursorW(null_mut(), id as usize as *const u16) }));
        // The system itself hides the pointer (CURSOR_SUPPRESSED) while a finger or a pen is used.
        if info.flags & CURSOR_SHOWING == 0 || info.flags & CURSOR_SUPPRESSED != 0 || info.hCursor.is_null() {
            Shape::Hidden
        } else if info.hCursor == *arrow {
            Shape::Arrow
        } else if busy.contains(&info.hCursor) {
            Shape::Busy
        } else if let Some((_, shape)) = self.other.filter(|other| other.0 == info.hCursor) {
            shape
        } else {
            let shape = look_at(info.hCursor);
            self.other = Some((info.hCursor, shape));
            shape
        }
    }

    pub fn hide(&mut self, hide: bool, specials: bool) {
        self.wanted = hide.then_some(specials);
        if hide && self.guard.is_null() {
            self.start_guard();   // hides as soon as it answers
        }
        self.apply();
    }

    fn apply(&mut self) {
        let next = self.wanted.filter(|_| !self.guard.is_null());
        if next == self.blanked {
            return;
        }
        if self.blanked.is_some() {
            restore();
        }
        self.blanked = next;
        self.again();
    }

    /// The system has loaded its cursors anew, for example for another theme or size.
    pub fn again(&mut self) {
        if let Some(specials) = self.blanked {
            PLAIN.iter().chain(SPECIAL.iter().filter(|_| !specials)).for_each(|&id| blank(id));
        }
        (self.known, self.other) = (None, None);
    }

    /// To be called now and then: Windows does not always tell that it has loaded the cursors anew.
    pub fn check(&mut self) {
        // SAFETY: a shared cursor, which is never freed.
        if self.blanked.is_some() && look_at(unsafe { LoadCursorW(null_mut(), IDC_ARROW) }) == Shape::Special {
            self.again();
        }
    }

    fn start_guard(&mut self) {
        self.guard_starts.retain(|start| start.elapsed() < Duration::from_secs(60));
        if self.guard_starts.len() < 3 {   // somebody insists on ending it: the cat then walks beside the ordinary pointer
            self.guard_starts.push(Instant::now());
            // SAFETY: no arguments.
            spawn(&format!("--guard {}", unsafe { GetCurrentProcessId() }), false);
        }
    }

    pub fn guard_ready(&mut self, process: u32) {
        // SAFETY: plain values; an invalid number only fails.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, process) };
        if self.guard.is_null() {
            self.guard = process;
            self.apply();
        } else if !process.is_null() {
            // SAFETY: opened above and used nowhere else.
            unsafe { CloseHandle(process) };
        }
    }

    pub fn guard_lost(&mut self) {
        // SAFETY: opened in guard_ready() and forgotten here.
        unsafe { CloseHandle(std::mem::replace(&mut self.guard, null_mut())) };
        self.apply();
        if self.wanted.is_some() {
            self.start_guard();
        }
    }

    /// At the end of the program. An installer may be waiting to replace the file, so the guard should not outlive us.
    pub fn dismiss_guard(&mut self) {
        if restore() {
            // SAFETY: opened in guard_ready(), or null, which only fails.
            unsafe {
                TerminateProcess(self.guard, 0);
                WaitForSingleObject(self.guard, 1000);
            }
        }
    }
}

/// "--guard" only starts "--watch" and ends. So the real guard is nobody's child when its parents are ended with all
/// their children.
pub fn stand_guard(process: u32) {
    // SAFETY: plain values; the handle stays open until the process ends.
    unsafe {
        let main = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        let window = FindWindowW(MAIN_CLASS, null());
        if !main.is_null() && PostMessageW(window, super::GUARD_READY, GetCurrentProcessId() as usize, 0) != 0 {
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);   // gives nearly all its memory back
            WaitForSingleObject(main, INFINITE);
        }
    }
    restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_foreign_pointers() {
        // SAFETY: shared cursors of the system.
        for shape in [IDC_ARROW, IDC_IBEAM, IDC_HAND].map(|id| look_at(unsafe { LoadCursorW(null_mut(), id) })) {
            assert_eq!(shape, Shape::Special);
        }
        assert_eq!([(0, 0), ARROW_MARK, BUSY_MARK].map(|mark| look_at(empty_cursor(mark))), [Shape::Hidden, Shape::Arrow, Shape::Busy]);
        assert_eq!(look_at(null_mut()), Shape::Special);
    }
}
