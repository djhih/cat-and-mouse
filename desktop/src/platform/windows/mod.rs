// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Windows 10 and 11. This thread shows the cat and does nothing else: it sleeps until there is input, a change or the
//! next frame, never works more often than the screen is refreshed, and waits for no other program. Input comes as a
//! copy (Raw Input), so nobody else ever waits for the cat either.
//!
//! - cursors.rs  hides the real pointer, and makes sure that it comes back
//! - layer.rs    the windows with the cat and the dot
//! - scene.rs    screens, fullscreen programs, places the cat cannot reach
//! - tray.rs     a second thread for what may have to wait: icon, menu, settings file
//! - volume.rs   tells when the volume changes
mod cursors;
#[path = "../../../windows/icon.rs"]
mod icon;
mod layer;
mod scene;
mod tray;
mod volume;

pub use tray::saved;
use super::Result;
use crate::app::{App, Desktop, Pause, Picture};
use crate::{app, config::Config};
use catcore::behavior::{Axis, LEFT, MIDDLE, RIGHT};
use cursors::Cursors;
use layer::Layer;
use scene::Scene;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::mem::zeroed;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, ProcessIdToSessionId, WTSRegisterSessionNotification};
use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

const MAIN_CLASS: PCWSTR = w!("CatAndMouse");
const GUARD_READY: u32 = WM_APP;           // with its process number
const VOLUME: u32 = WM_APP + 1;            // in thousandths
const SETTINGS_WRITTEN: u32 = WM_APP + 2;
const TOGGLE: u32 = WM_APP + 3;
const LOOK: u32 = WM_APP + 4;              // a fullscreen program has come or gone

/// Other programs come to the front; the lock screen; menus and tooltips; shape and visibility of the pointer ("name").
const EVENTS: [(u32, u32); 4] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH),
    (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
];
const FRAME: Duration = Duration::from_micros(16_700);

struct Text { name: &'static str, name_paused: &'static str, settings: &'static str, pause: &'static str, autostart: &'static str, quit: &'static str, trouble: &'static str }
const CHINESE: Text = Text {
    name: "貓與滑鼠", name_paused: "貓與滑鼠（已暫停）", settings: "設定", pause: "暫停貓咪", autostart: "登入時自動啟動", quit: "結束", trouble: "貓與滑鼠無法執行：",
};
const ENGLISH: Text = Text {
    name: "Cat and Mouse", name_paused: "Cat and Mouse (paused)", settings: "Settings", pause: "Pause the cat", autostart: "Start when I sign in", quit: "Quit",
    trouble: "Cat and Mouse cannot run: ",
};
fn text() -> &'static Text {
    static TEXT: OnceLock<&Text> = OnceLock::new();
    // SAFETY: no arguments. The lower ten bits are the language without the country.
    TEXT.get_or_init(|| if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 4 { &CHINESE } else { &ENGLISH })
}

pub fn run() -> Result {
    // SAFETY: plain values. The mutex lives until the process ends, however that happens. A null handle means that a
    // program with more rights has made it.
    let first = unsafe { !CreateMutexW(null(), 0, w!("Local\\CatAndMouse")).is_null() && GetLastError() != ERROR_ALREADY_EXISTS };
    if !first {
        return crate::settings::run();
    }
    cursors::restore();   // in case an earlier start and its guard were both ended by force
    let mut program = Program::new()?;
    let tray = tray::start()?;
    program.run();
    tray::stop(&tray);
    Ok(())
}

/// --guard, --watch: see cursors.rs. --quit: ends the cat and the settings page, so that the file can be replaced or
/// deleted, and brings the pointer back in any case.
pub fn special(arguments: &[String]) -> Result {
    let number = arguments.get(1).and_then(|n| n.parse().ok());
    match (arguments[0].as_str(), number) {
        ("--guard", Some(process)) => spawn(&format!("--watch {process}"), false),
        ("--watch", Some(process)) => cursors::stand_guard(process),
        ("--quit", None) => quit(),
        _ => return Err(format!("? {}", arguments.join(" "))),
    }
    Ok(())
}

fn quit() {
    // SAFETY: plain values; without a window, there is nothing to wait for.
    unsafe {
        let (window, mut id) = (FindWindowW(MAIN_CLASS, null()), 0);
        if !window.is_null() {
            GetWindowThreadProcessId(window, &mut id);
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
            PostMessageW(window, WM_CLOSE, 0, 0);
            WaitForSingleObject(process, 5000);
        }
    }
    end_the_rest();
    cursors::restore();
}

/// The settings page, and a cat that did not listen, together with its guard. Only in this session: another one may
/// belong to somebody else, who would be left without a pointer.
fn end_the_rest() {
    // SAFETY: the structure tells its size, the others are plain values, and handles that we do not get only fail.
    unsafe {
        let (own, mut here, mut there) = (GetCurrentProcessId(), 0, 0);
        ProcessIdToSessionId(own, &mut here);
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..zeroed() };
        let mut more = Process32FirstW(list, &mut entry) != 0;
        while more {
            let name = entry.szExeFile.split(|&c| c == 0).next().unwrap_or_default();
            let id = entry.th32ProcessID;
            if String::from_utf16_lossy(name).eq_ignore_ascii_case("catandmouse.exe") && id != own && ProcessIdToSessionId(id, &mut there) != 0 && there == here {
                let process = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, id);
                TerminateProcess(process, 0);
                WaitForSingleObject(process, 1000);
                CloseHandle(process);
            }
            more = Process32NextW(list, &mut entry) != 0;
        }
        CloseHandle(list);
    }
}

/// Every Windows 10 and 11 has Edge, which can show a page as a window of its own. Who has removed it gets a page in
/// the usual browser.
pub fn open_page(url: &str) -> Result {
    let open = |program: &str, arguments: &str| {
        // SAFETY: the texts end with zero. The result is a number, large if it worked.
        unsafe { ShellExecuteW(null_mut(), w!("open"), wide(program).as_ptr(), wide(arguments).as_ptr(), null(), SW_SHOWNORMAL) as usize > 32 }
    };
    // SAFETY: plain values. Some programs that open web addresses need it.
    unsafe { CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) };
    if open("msedge.exe", &format!("--app={url} --no-first-run --window-size=980,860")) || open(url, "") {
        return Ok(());
    }
    Err(last_error(url))
}

pub fn complain(message: &str) {
    let text = wide(format!("{}{message}", text().trouble));
    // SAFETY: the texts end with zero.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), wide(self::text().name).as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> { text.as_ref().encode_wide().chain([0]).collect() }
fn last_error(what: &str) -> String { format!("{what}: {}", std::io::Error::last_os_error()) }
fn program() -> PathBuf { std::env::current_exe().unwrap_or_default() }

/// Starts this program again, with other arguments. `feedback`: the pointer may tell that something is starting.
fn spawn(arguments: &str, feedback: bool) {
    let mut command = wide(format!("\"{}\" {arguments}", program().display()));
    // SAFETY: the texts end with zero, and the handles that we get are closed at once.
    unsafe {
        let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, dwFlags: if feedback { 0 } else { STARTF_FORCEOFFFEEDBACK }, ..zeroed() };
        // Some programs end everything they have started together with themselves, if we do not break away. Not all let us.
        [CREATE_BREAKAWAY_FROM_JOB, 0].into_iter().any(|flags| {
            let mut child: PROCESS_INFORMATION = zeroed();
            let done = CreateProcessW(null(), command.as_mut_ptr(), null(), null(), 0, flags, null(), null(), &start, &mut child) != 0;
            CloseHandle(child.hThread);
            CloseHandle(child.hProcess);
            done
        });
    }
}

/// A hidden window. Not a "message-only" one, as those do not hear about changed settings.
fn create_window(class: PCWSTR, answer: WNDPROC, extended: WINDOW_EX_STYLE) -> std::result::Result<HWND, String> {
    // SAFETY: class and name end with zero, and the function exists as long as the program.
    unsafe {
        let program = GetModuleHandleW(null());
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: answer, hInstance: program, lpszClassName: class, ..zeroed() });
        let window = CreateWindowExW(extended, class, wide(text().name).as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), program, null());
        if window.is_null() { Err(last_error("CreateWindowEx")) } else { Ok(window) }
    }
}

/// The windows that get the messages for the thread with the cat and for the one in tray.rs.
static MAIN: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());
static TRAY: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(null_mut());

/// From any thread, without waiting for the answer.
fn tell(window: &AtomicPtr<std::ffi::c_void>, message: u32, value: usize) {
    // SAFETY: plain values; it only fails if the window is gone.
    unsafe { PostMessageW(window.load(Ordering::Acquire), message, value, 0) };
}

fn pump() {
    // SAFETY: the message is written before it is used.
    unsafe {
        let mut message = zeroed();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

/// What has arrived since the last frame. The functions that Windows calls only take notes, because it may call them
/// while the program is in the middle of something.
#[derive(Default)]
struct News {
    wake: bool,                     // the next frame should not wait for the cat
    moved: bool,                    // by hand
    buttons: Vec<(usize, bool)>,    // as in BUTTONS, and whether pressed or released
    scrolled: (f64, f64),
    look: bool,                     // for windows that came or went
    raise: bool,
    front: Option<usize>,           // another window is in front now
    settings: bool,                 // of the system
    session: Option<usize>,
    display: Option<bool>,
    volume: Option<f64>,
    guard: Option<u32>,
    toggle: bool,
    written: bool,
    quit: bool,
}
thread_local! { static NEWS: RefCell<News> = RefCell::default() }

unsafe extern "system" fn collect(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    NEWS.with_borrow_mut(|news| {
        match message {
            WM_INPUT => read_input(l as HRAWINPUT, news),
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => news.settings = true,
            WM_ENDSESSION if w != 0 => news.quit = true,
            WM_CLOSE => news.quit = true,
            WM_WTSSESSION_CHANGE => news.session = Some(w),
            WM_POWERBROADCAST if w as u32 == PBT_POWERSETTINGCHANGE && l != 0 => {
                // SAFETY: points to such a structure with this message. We only asked for the display: 0 is off.
                news.display = Some(unsafe { (*(l as *const POWERBROADCAST_SETTING)).Data[0] } != 0);
            }
            GUARD_READY => news.guard = Some(w as u32),
            VOLUME => news.volume = Some(w as f64 / 1000.0),
            SETTINGS_WRITTEN => news.written = true,
            TOGGLE => news.toggle ^= true,
            LOOK => news.look = true,
            _ => return,
        }
        news.wake = true;
    });
    if message == WM_ENDSESSION && w != 0 {
        cursors::restore();   // Windows may end us as soon as we return
    }
    if message == WM_CLOSE {
        return 0;   // the usual answer is to destroy the window, but run() has something to do before
    }
    // SAFETY: handed on as it came.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// In the order of Raw Input: the key code and the number for the App.
const BUTTONS: [(VIRTUAL_KEY, u32); 5] = [(VK_LBUTTON, LEFT), (VK_RBUTTON, RIGHT), (VK_MBUTTON, MIDDLE), (VK_XBUTTON1, 8), (VK_XBUTTON2, 16)];

fn read_input(handle: HRAWINPUT, news: &mut News) {
    // SAFETY: the structure is as large as it says; the call fails for fingers and pens, which send more.
    let (mouse, touchpad) = unsafe {
        let (mut input, mut size) = (zeroed::<RAWINPUT>(), size_of::<RAWINPUT>() as u32);
        let length = GetRawInputData(handle, RID_INPUT, (&raw mut input).cast(), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        if length == u32::MAX || input.header.dwType != RIM_TYPEMOUSE {
            return;   // only a reason to see whether the pointer is still there
        }
        (input.data.mouse, input.header.hDevice.is_null())
    };
    // SAFETY: plain numbers in every reading of the union.
    let (flags, data) = unsafe { (u32::from(mouse.Anonymous.Anonymous.usButtonFlags), f64::from(mouse.Anonymous.Anonymous.usButtonData as i16)) };
    news.moved |= mouse.lLastX != 0 || mouse.lLastY != 0 || mouse.usFlags & MOUSE_MOVE_ABSOLUTE != 0;
    let notch = data * 15.0 / f64::from(WHEEL_DELTA);
    if flags & RI_MOUSE_WHEEL != 0 {
        news.scrolled.0 -= notch;   // down is forward, as on KDE
    } else if flags & RI_MOUSE_HWHEEL != 0 {
        news.scrolled.1 += notch;
    }
    // Unlike mice, a touchpad has exchanged the buttons already if the user wants that. button() will do it once more.
    // SAFETY: plain value.
    let exchanged = touchpad && unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    for place in 0..BUTTONS.len() {
        for (bit, pressed) in [(1, true), (2, false)] {
            if flags >> (place * 2) & bit != 0 {
                news.buttons.push((if exchanged && place < 2 { 1 - place } else { place }, pressed));
            }
        }
    }
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _: u32, _: u32) {
    let changes = match (event, object) {
        (EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_DESKTOPSWITCH, _) => true,
        (_, OBJID_CURSOR) => true,
        // Not the parts of windows. Their style does not tell: the list of a combo box claims to be such a part, but is none.
        (EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE, OBJID_WINDOW) if child == 0 => {
            // SAFETY: plain values; null if the window is gone, which may have been an important one.
            unsafe { [null_mut(), GetDesktopWindow()].contains(&GetAncestor(window, GA_PARENT)) }
        }
        _ => false,
    };
    if !changes {
        return;
    }
    // SAFETY: as above.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 } & (WS_EX_TOPMOST | WS_EX_TRANSPARENT);
    let raise = object == OBJID_WINDOW && event != EVENT_OBJECT_HIDE && style == WS_EX_TOPMOST;   // not for our own
    NEWS.with_borrow_mut(|news| {
        news.wake |= raise || object == OBJID_CURSOR || matches!(event, EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_DESKTOPSWITCH);
        news.look |= object != OBJID_CURSOR;
        news.raise |= raise;
        if event == EVENT_SYSTEM_FOREGROUND {
            news.front = Some(window as usize);
        }
    });
}

/// Where the pictures of the App go.
struct Stage { cat: Layer, dot: Layer, cursors: Cursors, drawn: bool }

impl Desktop for Stage {
    fn show(&mut self, layer: app::Layer, picture: Option<Picture>) {
        self.drawn |= match layer { app::Layer::Cat => &mut self.cat, app::Layer::Dot => &mut self.dot }.show(picture);
    }
    fn hide_pointer(&mut self, hide: bool, specials: bool) { self.cursors.hide(hide, specials); }
}

impl Stage {
    fn raise(&self) {
        self.cat.raise();
        self.dot.raise();
    }
}

struct Program {
    window: HWND,
    timer: HANDLE,
    app: App,
    stage: Stage,
    scene: Scene,

    at: (i32, i32),
    moved_at: Instant,              // by hand, as far as we were told
    seen_moving: Instant,           // for whatever reason
    unobserved: bool,               // a program with more rights is in front
    unexplained: Option<Instant>,   // the pointer has moved without any input
    listening: bool,                // to the mouse and to what happens to other windows
    hooks: [HWINEVENTHOOK; EVENTS.len()],
    held: usize,                    // buttons, one bit each
    pressed_at: Instant,            // the last one
    session_away: bool,
    display_off: bool,
    looked_at: Option<Instant>,     // for fullscreen programs

    gate: Instant,                  // no frame before this
    due: Option<Instant>,           // the next one, even without input
}

impl Program {
    fn new() -> std::result::Result<Program, String> {
        let window = create_window(MAIN_CLASS, Some(collect), 0)?;
        MAIN.store(window, Ordering::Release);
        let stage = Stage { cat: Layer::new()?, dot: Layer::new()?, cursors: Cursors::new(), drawn: false };
        // SAFETY: our own window and plain values.
        let timer = unsafe {
            WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
            RegisterPowerSettingNotification(window, &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
            // The user follows this thread with the eyes, so it goes before others when the computer is busy.
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let precise = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);   // from 1803 on
            if precise.is_null() { CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS) } else { precise }
        };
        if timer.is_null() {
            return Err(last_error("CreateWaitableTimerEx"));
        }
        let now = Instant::now();
        let long_ago = now.checked_sub(Duration::from_secs(60)).unwrap_or(now);
        // SAFETY: no arguments.
        let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;   // every picture would go through the network
        Ok(Program {
            window, timer, app: App::new(Config::load()), stage, scene: Scene::new(), at: (i32::MIN, 0), moved_at: long_ago, seen_moving: long_ago,
            unobserved: false, unexplained: None, listening: false, hooks: [null_mut(); EVENTS.len()], held: 0, pressed_at: long_ago, session_away: remote, display_off: false,
            looked_at: None, gate: now, due: Some(now),
        })
    }

    fn run(&mut self) {
        loop {
            pump();
            let wake = NEWS.with_borrow(|news| news.wake);
            let next = if wake { Some(self.gate) } else { self.due.map(|due| due.max(self.gate)) };
            if next.is_none_or(|next| next > Instant::now()) {
                self.wait(next, wake);
                continue;
            }
            let news = NEWS.take();
            if news.quit {
                break;
            }
            self.frame(&news);
        }
        self.app.shut_down(&mut self.stage);
        self.stage.cursors.dismiss_guard();
    }

    /// Until the next frame or message. If there is `news` for the frame anyway, more input of the mouse need not wake us.
    fn wait(&mut self, frame: Option<Instant>, news: bool) {
        let guard = self.stage.cursors.guard;
        let (handles, count) = if guard.is_null() { ([self.timer, null_mut()], 1) } else { ([guard, self.timer], 2) };
        // SAFETY: `count` valid handles; a negative time is relative, in units of 100 ns.
        unsafe {
            match frame {
                Some(at) => SetWaitableTimer(self.timer, &-(at.saturating_duration_since(Instant::now()).as_nanos() as i64 / 100).max(1), 0, None, null(), 0),
                None => CancelWaitableTimer(self.timer),
            };
            let mask = if news { QS_ALLINPUT & !QS_RAWINPUT } else { QS_ALLINPUT };
            let result = MsgWaitForMultipleObjectsEx(count, handles.as_ptr(), INFINITE, mask, MWMO_INPUTAVAILABLE);
            if result == WAIT_OBJECT_0 && count == 2 {
                self.stage.cursors.guard_lost();
            }
        }
    }

    fn hear(&mut self, news: &News) {
        if let Some(process) = news.guard {
            self.stage.cursors.guard_ready(process);
        }
        if news.settings {
            self.scene.refresh();
            self.stage.cursors.again();
        }
        if news.raise {
            self.stage.raise();
        }
        if let Some(window) = news.front {
            self.unobserved = self.scene.outranks_us(window as HWND);
        }
        if let Some(event) = news.session {
            self.session_away = match event as u32 {
                WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_CONNECT | WTS_REMOTE_DISCONNECT => true,
                // SAFETY: plain value.
                _ => unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 },
            };
        }
        if let Some(on) = news.display {
            self.display_off = !on;
        }
        if news.toggle {
            let paused = !self.app.paused(Pause::SwitchedOff);
            self.app.pause(Pause::SwitchedOff, paused);
            tell(&TRAY, tray::PAUSED, usize::from(paused));
        }
        if news.written {
            let config = Config::load();
            if config != *self.app.config() {
                self.app.configure(config);
            }
        }
        if let Some(volume) = news.volume {
            self.app.volume_changed(volume);
        }
    }

    fn frame(&mut self, news: &News) {
        self.hear(news);
        let now = Instant::now();
        let away = self.session_away || self.display_off;
        self.listen(!away && !self.app.paused(Pause::SwitchedOff));
        let blocked = self.listening && !self.observe(now, news);
        self.app.pause(Pause::Locked, away || blocked);

        let next = self.app.update(&mut self.stage);
        let drawn = std::mem::take(&mut self.stage.drawn);
        self.due = next.map(|ms| now + Duration::from_millis(u64::from(ms)));
        if drawn || next.is_some_and(|ms| ms <= 17) {
            let (refresh, period) = refresh();
            self.gate = refresh;
            if next.is_some_and(|ms| ms <= 17) {   // smooth motion: 60 times a second, or as close as the screen comes to it
                self.due = Some(refresh + period * ((FRAME.as_nanos() / period.as_nanos()) as u32).saturating_sub(1));
            }
        }
        if !self.listening {
            return;
        }
        // A program or game does not have to put up with our curiosity.
        if self.app.paused(Pause::Fullscreen) && self.app.config().pause_in_fullscreen {
            self.gate = now + Duration::from_millis(150);
        } else if self.app.paused(Pause::Captured) {
            self.gate = now + Duration::from_millis(50);
        }
        // The system tells about input a little before it moves the pointer, and programs change its shape after that.
        if news.wake {
            self.soon(now + Duration::from_millis(25));
        }
        // Even if nothing moves: should an event get lost, the user must not look for the pointer for long.
        self.soon(now + Duration::from_secs(1));
        if self.unobserved || self.unexplained.is_some_and(|since| now - since < Duration::from_secs(3)) {
            self.soon(now + if now - self.seen_moving < Duration::from_millis(300) { FRAME } else { Duration::from_millis(100) });
        }
    }

    fn soon(&mut self, at: Instant) { self.due = Some(self.due.map_or(at, |due| due.min(at))); }

    /// Tells the App what has happened to the pointer. False if Windows does not let us see it: another desktop, with
    /// the lock screen or a question for the administrator, is in front.
    fn observe(&mut self, now: Instant, news: &News) -> bool {
        // SAFETY: the structure tells its size and is filled in by the call.
        let info = unsafe {
            let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..zeroed() };
            if GetCursorInfo(&mut info) == 0 {
                return false;
            }
            info
        };
        let at = info.ptScreenPos;
        self.app.set_shape(self.stage.cursors.shape(&info));
        let (screen, other) = self.scene.screen(at);
        if news.moved {
            (self.moved_at, self.unexplained) = (now, None);
        }
        if (at.x, at.y) != self.at || other {
            let lately = |time| now - time < Duration::from_millis(100);
            let known = self.unobserved || lately(self.moved_at);
            if !known {
                self.unexplained = Some(now);
            }
            // One jump is a program's work, but there are also hands that we are never told about: remote control.
            self.app.pointer_moved(f64::from(at.x), f64::from(at.y), screen, !(known || lately(self.seen_moving)));
            (self.at, self.seen_moving) = ((at.x, at.y), now);
        }
        for &(place, pressed) in &news.buttons {
            self.button(place, pressed);
        }
        // Windows only knows of a button after every program that listens before all others has agreed.
        let certain = now - self.pressed_at > Duration::from_millis(150);
        for (place, (key, _)) in BUTTONS.into_iter().enumerate().filter(|_| certain) {
            // Released while Windows did not tell us. The cat would drag the pointer along for ever.
            // SAFETY: plain values.
            if self.held >> place & 1 != 0 && unsafe { GetAsyncKeyState(i32::from(key)) } >= 0 {
                self.button(place, false);
            }
        }
        for (axis, delta) in [(Axis::Vertical, news.scrolled.0), (Axis::Horizontal, news.scrolled.1)] {
            if delta != 0.0 {
                self.app.scrolled(axis, delta);
            }
        }
        let (mut taken, topmost) = self.scene.under(at);
        // Nothing tells that a window which was there already has gone above all others, as the taskbar does now and then.
        if !topmost.is_null() && self.stage.cat.is_below(topmost) {
            self.stage.raise();
        }
        // Going fullscreen is announced, but not by all programs in the same way.
        if news.look || other || self.looked_at.is_none_or(|time| now - time > Duration::from_secs(1)) {
            self.looked_at = Some(now);
            self.stage.cursors.check();
            self.app.pause(Pause::Fullscreen, self.scene.fullscreen());
        }
        if self.app.paused(Pause::Fullscreen) && !self.app.config().pause_in_fullscreen {
            taken |= Scene::exclusive();
        }
        self.app.pause(Pause::Captured, taken);
        true
    }

    fn button(&mut self, place: usize, pressed: bool) {
        self.held = self.held & !(1 << place) | usize::from(pressed) << place;
        if pressed {
            self.pressed_at = Instant::now();
        }
        // Neither Raw Input nor the key codes know that the user has swapped the buttons.
        // SAFETY: plain value.
        let swapped = place < 2 && unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        self.app.button(BUTTONS[if swapped { 1 - place } else { place }].1, pressed);
    }

    /// Mouse, pen and touch screen. The system hides the pointer for the last two; we only have to notice that.
    fn listen(&mut self, on: bool) {
        if on == self.listening {
            return;
        }
        let device = |page, usage| RAWINPUTDEVICE {
            usUsagePage: page, usUsage: usage, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { self.window } else { null_mut() },
        };
        for device in [device(1, 2), device(13, 2), device(13, 4)] {
            // SAFETY: one device of this size.
            unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
        }
        for (hook, (first, last)) in self.hooks.iter_mut().zip(EVENTS) {
            // SAFETY: a function that exists as long as the program, called by this thread's pump(). Null is ignored.
            unsafe {
                UnhookWinEvent(*hook);
                *hook = if on { SetWinEventHook(first, last, null_mut(), Some(event), 0, 0, WINEVENT_OUTOFCONTEXT) } else { null_mut() };
            }
        }
        // SAFETY: no arguments.
        self.unobserved = on && self.scene.outranks_us(unsafe { GetForegroundWindow() });
        self.looked_at = None;
        self.listening = on;
    }
}

/// When the screen is refreshed next, and how often that happens.
fn refresh() -> (Instant, Duration) {
    let (mut info, mut count, mut second) = (DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() }, 0, 0);
    // SAFETY: the structure tells its size, the others are plain numbers.
    let known = unsafe { DwmGetCompositionTimingInfo(null_mut(), &mut info) == 0 && QueryPerformanceFrequency(&mut second) != 0 && QueryPerformanceCounter(&mut count) != 0 };
    let now = Instant::now();   // right after the counter, or the next frame would come too early
    let (period, last) = (info.qpcRefreshPeriod as i64, info.qpcVBlank as i64);
    if !known || second <= 0 || !(second / 1000..=second / 20).contains(&period) {   // 20 to 1000 times a second
        return (now + FRAME, FRAME);
    }
    let time = |ticks: i64| Duration::from_nanos((i128::from(ticks) * 1_000_000_000 / i128::from(second)) as u64);
    (now + time(period - (count - last).rem_euclid(period)), time(period))
}
