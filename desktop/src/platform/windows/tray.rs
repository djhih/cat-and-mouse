// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Everything that may have to wait for another program: the icon in the notification area with its menu, the settings
//! file, and asking to be told about the volume. It has a thread of its own, so that an open menu or a stuck taskbar
//! never holds up the cat.
use super::volume::Volume;
use super::{MAIN, TRAY, create_window, icon, spawn, tell, text, wide};
use crate::config::Config;
use catcore::art::Palette;
use std::cell::RefCell;
use std::mem::zeroed;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const ICON: u32 = WM_APP;             // from the taskbar
const BAR: u32 = WM_APP + 1;          // from the taskbar as well, for programs that have reserved a side of the screen
const TASKBAR_IS_NEW: u32 = WM_APP + 2;
pub const OTHER_SPEAKERS: u32 = WM_APP + 3;   // are in use now
pub const PAUSED: u32 = WM_APP + 4;   // 1, or 0 for not any more
const SAVED: u32 = WM_APP + 5;        // by the settings page
pub const CLASS: PCWSTR = w!("CatAndMouseTray");

pub fn start() -> std::result::Result<JoinHandle<()>, String> {
    let (ready, wait) = mpsc::channel();
    let thread = thread::spawn(move || match Tray::new() {
        Ok(mut tray) => {
            let _ = ready.send(Ok(()));
            tray.run();
        }
        Err(error) => { let _ = ready.send(Err(error)); }
    });
    wait.recv().unwrap_or_else(|_| Err("thread".into()))?;
    Ok(thread)
}

/// Gives up after a moment if the taskbar does not answer.
pub fn stop(thread: &JoinHandle<()>) {
    tell(&TRAY, WM_CLOSE, 0);
    // SAFETY: the handle belongs to `thread`.
    unsafe { WaitForSingleObject(thread.as_raw_handle(), 1000) };
}

thread_local! { static ARRIVED: RefCell<Vec<(u32, usize, isize)>> = const { RefCell::new(Vec::new()) } }

/// Collects the messages; run() answers them when Windows is not waiting for us.
unsafe extern "system" fn collect(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: plain values.
    let new_taskbar = message >= 0xc000 && message == unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if message == WM_CLOSE || new_taskbar || (WM_APP..0xc000).contains(&message) {
        ARRIVED.with_borrow_mut(|arrived| arrived.push((if new_taskbar { TASKBAR_IS_NEW } else { message }, w, l)));
        return 0;
    }
    // SAFETY: handed on as it came.
    unsafe { DefWindowProcW(window, message, w, l) }
}

struct Tray {
    window: HWND,
    folder: HANDLE,          // tells when a file in it was written
    paused: bool,
    look: Option<(Palette, bool)>,   // of the icon: colours, and paused or not; None: there is no icon
    icon: HICON,
    tries: u32,              // to show it
}

/// Tells when a file in the folder of the settings was written.
fn watch() -> HANDLE {
    Config::directory().filter(|folder| std::fs::create_dir_all(folder).is_ok()).map_or(INVALID_HANDLE_VALUE, |folder| {
        // SAFETY: the name ends with zero.
        unsafe { FindFirstChangeNotificationW(wide(&folder).as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) }
    })
}

/// For the settings page. The folder it writes to may be another one than the one that is watched, if the user has moved
/// that to the recycle bin.
pub fn saved() {
    // SAFETY: the name ends with zero, the others are plain values; without such a window it only fails.
    unsafe {
        let window = FindWindowW(CLASS, null());
        if !window.is_null() {   // it would go to our own thread
            PostMessageW(window, SAVED, 0, 0);
        }
    }
}

impl Tray {
    fn new() -> std::result::Result<Tray, String> {
        let window = create_window(CLASS, Some(collect), 0)?;
        TRAY.store(window, Ordering::Release);
        // SAFETY: plain values. The filter lets the taskbar reach us even if we run as administrator.
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            for message in [RegisterWindowMessageW(w!("TaskbarCreated")), ICON, BAR, SAVED] {
                ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, null_mut());
            }
        }
        Ok(Tray { window, folder: watch(), paused: false, look: None, icon: null_mut(), tries: 0 })
    }

    fn run(&mut self) {
        self.join_taskbar();
        self.show_icon();
        let mut volume = Volume::watch();
        let mut written = false;
        loop {
            // SAFETY: one handle, valid if it is counted.
            unsafe {
                let handles = u32::from(self.folder != INVALID_HANDLE_VALUE);
                // Saving is several changes in a row. Reading before the last one would be useless and in the way.
                // And after signing in, the taskbar may be too busy to take our icon.
                let patience = if written { 50 } else if self.look.is_none() && self.tries < 8 { 2000 << self.tries } else { INFINITE };
                match MsgWaitForMultipleObjectsEx(handles, &self.folder, patience, QS_ALLINPUT, MWMO_INPUTAVAILABLE) {
                    WAIT_OBJECT_0 if handles > 0 => {
                        if FindNextChangeNotification(self.folder) == 0 {   // somebody has deleted it
                            FindCloseChangeNotification(self.folder);
                            self.folder = watch();
                        }
                        written = true;
                    }
                    WAIT_TIMEOUT if !written => {
                        self.tries += 1;
                        self.show_icon();
                    }
                    WAIT_TIMEOUT => {
                        written = false;
                        self.show_icon();
                        tell(&MAIN, super::SETTINGS_WRITTEN, 0);
                    }
                    _ => {}
                }
            }
            super::pump();
            // One at a time, as more of them arrive while the menu is open.
            while let Some((message, w, l)) = ARRIVED.with_borrow_mut(|arrived| (!arrived.is_empty()).then(|| arrived.remove(0))) {
                match message {
                    ICON => match l as u32 & 0xffff {
                        WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT => {
                            self.menu(w as i16 as i32, (w >> 16) as i16 as i32);
                            super::pump();   // Enter arrives twice
                            ARRIVED.with_borrow_mut(|arrived| arrived.retain(|&(message, _, l)| message != ICON || l as u32 & 0xffff != NIN_KEYSELECT));
                        }
                        _ => {}
                    },
                    SAVED => {
                        written = true;
                        if self.folder == INVALID_HANDLE_VALUE {
                            self.folder = watch();
                        }
                    }
                    BAR if w as u32 == ABN_FULLSCREENAPP => tell(&MAIN, super::LOOK, 0),
                    OTHER_SPEAKERS => if let Some(volume) = &mut volume { volume.attach() },
                    PAUSED => {
                        self.paused = w != 0;
                        self.show_icon();
                    }
                    TASKBAR_IS_NEW => {
                        (self.look, self.tries) = (None, 0);
                        self.join_taskbar();
                        self.show_icon();
                    }
                    WM_CLOSE => return self.leave(),
                    _ => {}
                }
            }
        }
    }

    /// In the colours of the settings, and paler while the cat is paused.
    fn show_icon(&mut self) {
        let look = (Config::load().colors(), self.paused);
        if self.look == Some(look) {
            return;
        }
        // SAFETY: the picture is as long as it says. The old icon is destroyed after the new one is shown.
        unsafe {
            let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 256);
            let picture = icon::dib(size as usize, &look.0, if look.1 { 110 } else { 255 });
            let new = CreateIconFromResourceEx(picture.as_ptr(), picture.len() as u32, 1, 0x3_0000, size, size, LR_DEFAULTCOLOR);
            let mut data = self.notification();
            (data.uFlags, data.hIcon) = (NIF_ICON | NIF_TIP | NIF_SHOWTIP | NIF_MESSAGE, new);
            let tip = if look.1 { text().name_paused } else { text().name };
            tip.encode_utf16().zip(&mut data.szTip[..127]).for_each(|(from, to)| *to = from);
            // A busy taskbar may add the icon although the call has given up waiting. The next try then finds it there.
            if self.look.is_none() && Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                self.look = (Shell_NotifyIconW(NIM_SETVERSION, &data) != 0).then_some(look);   // without it, clicks arrive in another way
            }
            DestroyIcon(std::mem::replace(&mut self.icon, new));
        }
    }

    fn notification(&self) -> NOTIFYICONDATAW {
        // SAFETY: plain data, for which zero means "not given".
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window, uID: 1, uCallbackMessage: ICON, ..unsafe { zeroed() } }
    }

    fn bar(&self) -> APPBARDATA {
        // SAFETY: as above.
        APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.window, uCallbackMessage: BAR, ..unsafe { zeroed() } }
    }

    /// As a bar without a place, we take no room from anybody but are told when a program goes fullscreen.
    fn join_taskbar(&self) {
        // SAFETY: the structure is complete for this message.
        unsafe { SHAppBarMessage(ABM_NEW, &mut self.bar()) };
    }

    fn leave(&self) {
        // SAFETY: the structures are complete for these messages.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.notification());
            SHAppBarMessage(ABM_REMOVE, &mut self.bar());
        }
    }

    fn menu(&self, x: i32, y: i32) {
        let checked = |on: bool| if on { MF_CHECKED } else { 0 };
        // SAFETY: the texts end with zero and are copied. The menu is destroyed at the end.
        unsafe {
            let menu = CreatePopupMenu();
            let autostart = Autostart::is_on();
            for (id, label, flags) in [
                (1, text().settings, 0), (2, text().pause, checked(self.paused)), (3, text().autostart, checked(autostart)), (0, "", MF_SEPARATOR), (4, text().quit, 0),
            ] {
                AppendMenuW(menu, flags, id, wide(label).as_ptr());
            }
            SetForegroundWindow(self.window);   // or the menu would not close when the user clicks elsewhere
            let choice = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, self.window, null());
            DestroyMenu(menu);
            Shell_NotifyIconW(NIM_SETFOCUS, &self.notification());
            match choice {
                1 => {
                    AllowSetForegroundWindow(ASFW_ANY);
                    spawn("--settings", true);
                }
                2 => tell(&MAIN, super::TOGGLE, 0),
                3 => Autostart::set(!autostart),
                4 => tell(&MAIN, WM_CLOSE, 0),
                _ => {}
            }
        }
    }
}

/// The list of programs that Windows starts after logging in, for this user only.
struct Autostart;
impl Autostart {
    const NAME: PCWSTR = w!("CatAndMouse");
    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    /// Where the task manager notes what the user has switched off there: an odd first byte.
    const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");

    fn command() -> Vec<u16> { wide(format!("\"{}\"", super::program().display())) }

    fn is_on() -> bool {
        let (mut value, mut length) = ([0u16; 1024], 2048);
        let (mut approved, mut size) = ([0u8; 12], 12);
        // SAFETY: the buffers are as long as they say.
        unsafe {
            let found = RegGetValueW(HKEY_CURRENT_USER, Self::RUN, Self::NAME, RRF_RT_REG_SZ, null_mut(), value.as_mut_ptr().cast(), &mut length) == ERROR_SUCCESS;
            RegGetValueW(HKEY_CURRENT_USER, Self::APPROVED, Self::NAME, RRF_RT_REG_BINARY, null_mut(), approved.as_mut_ptr().cast(), &mut size);
            found && approved[0] & 1 == 0 && value.starts_with(&Self::command())   // not the entry of another copy
        }
    }

    fn set(on: bool) {
        let command = Self::command();
        // SAFETY: the value is as long as it says.
        unsafe {
            if on {
                RegSetKeyValueW(HKEY_CURRENT_USER, Self::RUN, Self::NAME, REG_SZ, command.as_ptr().cast(), command.len() as u32 * 2);
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, Self::RUN, Self::NAME);
            }
            RegDeleteKeyValueW(HKEY_CURRENT_USER, Self::APPROVED, Self::NAME);
        }
    }
}
