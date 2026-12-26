// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! What is on the screens: how large things are drawn there, whether something is fullscreen, and whether the cat can be
//! seen at all where the pointer is.
use crate::app::Screen;
use std::mem::{transmute, zeroed};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, s, w};

type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> BOOL;
/// The start menu, notifications and other parts of Windows are in higher bands, which ordinary programs cannot enter.
const BAND_OF_PROGRAMS: u32 = 1;

fn contains(rect: &RECT, at: POINT) -> bool { at.x >= rect.left && at.x < rect.right && at.y >= rect.top && at.y < rect.bottom }

pub struct Scene {
    monitor: HMONITOR,   // under the pointer; null: look again
    area: RECT,
    screen: Screen,
    desk: RECT,          // all monitors together
    band: Option<GetWindowBand>,
    rank: Option<u32>,
}

impl Scene {
    pub fn new() -> Scene {
        // SAFETY: user32 is always loaded. The function is not documented but has had this form since Windows 8; without
        // it, the pointer would only not come back above the start menu.
        let band = unsafe { GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("GetWindowBand")).map(|f| transmute::<_, GetWindowBand>(f)) };
        // SAFETY: RECT is plain data; the pseudo handle needs no closing.
        let (nothing, rank) = unsafe { (zeroed(), rank(GetCurrentProcess())) };
        let mut scene = Scene { monitor: null_mut(), area: nothing, screen: Screen { scale: 1.0, density: 1.0 }, desk: nothing, band, rank };
        scene.refresh();
        scene
    }

    /// Monitors or their scales have changed.
    pub fn refresh(&mut self) {
        self.monitor = null_mut();
        // SAFETY: plain values.
        let [x, y, width, height] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|what| unsafe { GetSystemMetrics(what) });
        self.desk = RECT { left: x, top: y, right: x + width, bottom: y + height };
    }

    /// The screen at this place, and whether it is another one than the last time.
    pub fn screen(&mut self, at: POINT) -> (Screen, bool) {
        if !self.monitor.is_null() && contains(&self.area, at) {
            return (self.screen, false);
        }
        // SAFETY: the structures are filled in by the calls or stay zero.
        unsafe {
            let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info);
            let (mut dpi, mut same) = (0, 0);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) != 0 || dpi == 0 {
                dpi = USER_DEFAULT_SCREEN_DPI;
            }
            let new = monitor != self.monitor;
            (self.monitor, self.area) = (monitor, info.rcMonitor);
            self.screen.scale = f64::from(dpi) / f64::from(USER_DEFAULT_SCREEN_DPI);
            (self.screen, new)
        }
    }

    /// Whether something else has the pointer: a program keeps it in an area, or a part of Windows covers the cat. And the
    /// window there, if it is a topmost one like ours.
    pub fn under(&self, at: POINT) -> (bool, HWND) {
        // SAFETY: plain values; the structure is filled in by the call. Windows skips our own, as they let clicks through.
        unsafe {
            let mut clip = zeroed();
            if GetClipCursor(&mut clip) != 0 && (clip.right - clip.left < self.desk.right - self.desk.left || clip.bottom - clip.top < self.desk.bottom - self.desk.top) {
                return (true, null_mut());
            }
            let window = GetAncestor(WindowFromPoint(at), GA_ROOT);
            let topmost = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
            (self.band_of(window) != BAND_OF_PROGRAMS, if topmost { window } else { null_mut() })
        }
    }

    fn band_of(&self, window: HWND) -> u32 {
        let mut band = BAND_OF_PROGRAMS;
        if let Some(get) = self.band.filter(|_| !window.is_null()) {
            // SAFETY: the window may be gone, then the call fails and changes nothing.
            unsafe { get(window, &mut band) };
        }
        band
    }

    /// Whether the uppermost program window on the screen of the pointer covers all of it, as on KDE. Panels, dialogs
    /// and notifications do not count.
    pub fn fullscreen(&self) -> bool {
        struct Search<'a> { scene: &'a Scene, found: bool }
        unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
            // SAFETY: comes from the call below, which waits for the end of the search.
            let search = unsafe { &mut *(search as *mut Search) };
            let Some(covers) = search.scene.covers(window) else { return 1 };
            search.found = covers;
            0
        }
        let mut search = Search { scene: self, found: false };
        // SAFETY: goes through all windows from top to bottom, and `search` outlives it.
        unsafe { EnumWindows(Some(look), &raw mut search as LPARAM) };
        search.found
    }

    /// A game that draws without the desktop, so that no other window can be seen.
    pub fn exclusive() -> bool {
        let mut state = 0;
        // SAFETY: writes one value.
        unsafe { SHQueryUserNotificationState(&mut state) == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN }
    }

    /// None if this is not a program window on our screen.
    fn covers(&self, window: HWND) -> Option<bool> {
        // SAFETY: the window may be gone at any time; the calls then fail and leave the zeros.
        unsafe {
            if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || MonitorFromWindow(window, MONITOR_DEFAULTTONULL) != self.monitor {
                return None;
            }
            let (style, extended) = (GetWindowLongPtrW(window, GWL_STYLE) as u32, GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
            if extended & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) != 0 {
                return None;
            }
            let (mut rect, mut cloaked): (RECT, u32) = zeroed();
            GetWindowRect(window, &mut rect);
            let whole = rect.left <= self.area.left && rect.top <= self.area.top && rect.right >= self.area.right && rect.bottom >= self.area.bottom;
            // Without a taskbar, a maximized window covers everything too, but it keeps its title bar.
            let covers = whole && !(style & WS_CAPTION == WS_CAPTION && style & WS_MAXIMIZE != 0);
            if !covers && (extended & WS_EX_TOPMOST != 0 || !GetWindow(window, GW_OWNER).is_null()) {
                return None;   // a small player in the corner, a dialog
            }
            DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);   // on another virtual desktop
            if cloaked != 0 || self.band_of(window) != BAND_OF_PROGRAMS {
                return None;
            }
            let mut class = [0u16; 16];
            let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            let desktop = ["Progman", "WorkerW"].iter().any(|name| name.encode_utf16().eq(class[..length].iter().copied()));
            Some(covers && !desktop)
        }
    }

    /// Whether this window belongs to a program with more rights, for example one that runs as administrator. While it
    /// is in front, Windows tells us nothing about the mouse.
    pub fn outranks_us(&self, window: HWND) -> bool {
        // SAFETY: plain values; the handle is closed at the end.
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(window, &mut id);
            if id == 0 {
                return false;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            let theirs = if process.is_null() { None } else { rank(process) };
            CloseHandle(process);
            theirs.is_none() || theirs > self.rank   // if we may not even ask, it does
        }
    }
}

/// The integrity level.
///
/// # Safety
/// `process` is a valid handle.
unsafe fn rank(process: HANDLE) -> Option<u32> {
    // SAFETY: the buffer is aligned and large enough for the label and the longest SID.
    unsafe {
        let (mut token, mut label, mut length) = (null_mut(), [0usize; 16], 0);
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let done = GetTokenInformation(token, TokenIntegrityLevel, label.as_mut_ptr().cast(), size_of_val(&label) as u32, &mut length);
        CloseHandle(token);
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        (done != 0 && !sid.is_null()).then(|| *GetSidSubAuthority(sid, u32::from(*GetSidSubAuthorityCount(sid)).saturating_sub(1)))
    }
}
