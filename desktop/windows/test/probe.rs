// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Another program for the cat to meet: dist/test/windows.py uses it to look at the cat's windows, to play
//! programs with special pointers, and as hands. Built with rustc alone, so the few functions it needs are declared here.
//!
//! probe arrow [NUMBER]        whether the arrow of the system, or another of its pointers, can be seen: "visible" or "blank"
//! probe pointer               what the system shows at the moment: flags (1 showing, 2 suppressed), x, y, and 1 in a remote session
//! probe windows               class, process, place, visibility and flags of the cat's windows, uppermost first
//! probe send MESSAGE W L      to the main window of the cat, and wait for the answer
//! probe tray MESSAGE W L      the same for the window of its icon
//! probe icon                  0 or an error, and the place of the icon beside the clock
//! probe under                 class and process of the window under the pointer
//! probe objects PROCESS       how many graphic objects and windows it has
//! probe work PROCESS SECONDS  how busy it keeps one core, in thousandths; Windows counts short pieces of work only here
//! probe free                  ends the holding of the pointer that "clip" has begun
//! probe hand X Y ...          moves like a real mouse, in many small steps
//! probe warp X Y              moves as a program does
//! probe mouse FLAGS DATA ...  buttons (2 left, 8 right, twice that to let go) and wheel (800 in hexadecimal, 120 a notch)
//! probe keys CODE ...         presses and lets go one key after the other
//! probe reload                loads the pointers that the user has chosen, as the settings of Windows do
//! probe screen W H            another resolution, until the next one
//! probe scale STEPS           larger things on the screen, in steps from what Windows recommends; prints what is possible
//! probe show KIND X Y W H     a window until the program is killed; text, hand, wait, hidden, clip, plain, topmost,
//!                             later (becomes topmost after two seconds), list (opens the list of a combo box, 40 below)
#![allow(non_snake_case)]
use std::ffi::c_void;
use std::mem::zeroed;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
type Answer = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
#[repr(C)]
struct Class { size: u32, style: u32, answer: Option<Answer>, extra: [i32; 2], instance: Handle, icon: Handle, cursor: Handle, brush: Handle, menu: *const u16, name: *const u16, small: Handle }
#[repr(C)]
struct Input { kind: usize, x: i32, y: i32, data: u32, flags: u32, time: u32, extra: usize }
#[repr(C)]
#[derive(Default, Debug)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }
#[repr(C)]
struct Pointer { size: u32, flags: u32, cursor: Handle, x: i32, y: i32 }
#[repr(C)]
struct Icon { size: u32, window: Handle, id: u32, name: [u32; 4] }

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const Class) -> u16;
    fn CreateWindowExW(extended: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, data: *const c_void) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(message: *mut [usize; 6], window: Handle, first: u32, last: u32) -> i32;
    fn DispatchMessageW(message: *const [usize; 6]) -> isize;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    fn ClipCursor(rect: *const Rect) -> i32;
    fn EnumWindows(callback: unsafe extern "system" fn(Handle, isize) -> i32, data: isize) -> i32;
    fn GetClassNameW(window: Handle, name: *mut u16, length: i32) -> i32;
    fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    fn GetWindowLongW(window: Handle, index: i32) -> i32;
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    fn FindWindowW(class: *const u16, name: *const u16) -> Handle;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetCursorInfo(info: *mut Pointer) -> i32;
    fn DrawIconEx(device: Handle, x: i32, y: i32, icon: Handle, w: i32, h: i32, step: u32, brush: Handle, flags: u32) -> i32;
    fn SendMessageW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn WindowFromPoint(point: u64) -> Handle;   // two numbers of 32 bits
    fn GetAncestor(window: Handle, which: u32) -> Handle;
    fn SetWindowPos(window: Handle, above: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
    fn SetCursor(cursor: Handle) -> Handle;
    fn SystemParametersInfoW(what: u32, value: u32, data: Handle, flags: u32) -> i32;
    fn GetGuiResources(process: Handle, kind: u32) -> u32;
    fn EnumDisplaySettingsW(device: *const u16, number: u32, mode: *mut [u32; 55]) -> i32;
    fn ChangeDisplaySettingsW(mode: *const [u32; 55], flags: u32) -> i32;
    fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
    fn QueryDisplayConfig(flags: u32, path_count: *mut u32, paths: *mut [u32; 18], mode_count: *mut u32, modes: *mut [u32; 16], topology: *mut u32) -> i32;
    fn DisplayConfigGetDeviceInfo(request: *mut [i32; 8]) -> i32;
    fn DisplayConfigSetDeviceInfo(request: *const [i32; 6]) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(rights: u32, inherit: i32, process: u32) -> Handle;
    fn QueryProcessCycleTime(process: Handle, cycles: *mut u64) -> i32;
    fn QueryThreadCycleTime(thread: Handle, cycles: *mut u64) -> i32;
    fn GetCurrentThread() -> Handle;
}

#[link(name = "shell32")]
unsafe extern "system" { fn Shell_NotifyIconGetRect(icon: *const Icon, rect: *mut Rect) -> i32; }

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(device: Handle) -> Handle;
    fn CreateDIBSection(device: Handle, format: *const [u32; 11], usage: u32, pixels: *mut *mut u32, section: Handle, offset: u32) -> Handle;
    fn SelectObject(device: Handle, object: Handle) -> Handle;
    fn GdiFlush() -> i32;
}

/// Draws a pointer on a gray square and looks whether anything has changed. Every program sees the same one, also when
/// another has replaced it.
unsafe fn is_visible(pointer: usize) -> bool {
    const SIDE: usize = 64;
    unsafe {
        let (mut pixels, device) = (null_mut(), CreateCompatibleDC(null_mut()));
        let bitmap = CreateDIBSection(device, &[40, SIDE as u32, SIDE as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0, 0], 0, &mut pixels, null_mut(), 0);
        assert!(!bitmap.is_null());
        SelectObject(device, bitmap);
        let pixels = std::slice::from_raw_parts_mut(pixels, SIDE * SIDE);
        pixels.fill(0x80_8080);
        assert!(DrawIconEx(device, 0, 0, LoadCursorW(null_mut(), pointer as *const u16), 0, 0, 0, null_mut(), 3) != 0);
        GdiFlush();
        pixels.iter().any(|pixel| pixel & 0xff_ffff != 0x80_8080)
    }
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

unsafe extern "system" fn list(window: Handle, _: isize) -> i32 {
    unsafe {
        let (mut name, mut rect, mut process) = ([0; 40], Rect::default(), 0);
        let length = GetClassNameW(window, name.as_mut_ptr(), 40);
        let name = String::from_utf16_lossy(&name[..length as usize]);
        GetWindowRect(window, &mut rect);
        GetWindowThreadProcessId(window, &mut process);
        println!("{name} {process} {} {} {} {} {} {:x}", rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, IsWindowVisible(window), GetWindowLongW(window, -20));
    }
    1
}

/// A program that hides its pointer whenever the mouse moves above it.
unsafe extern "system" fn hides(window: Handle, message: u32, w: usize, l: isize) -> isize {
    unsafe {
        if message == 0x20 {   // WM_SETCURSOR
            SetCursor(null_mut());
            return 1;
        }
        DefWindowProcW(window, message, w, l)
    }
}

/// Not documented; the settings of Windows do it like this, and programs that change the scale have copied it.
unsafe fn scale(steps: i32) {
    unsafe {
        let (mut path_count, mut mode_count) = (0, 0);
        GetDisplayConfigBufferSizes(2, &mut path_count, &mut mode_count);
        let (mut paths, mut modes) = (vec![[0u32; 18]; path_count as usize], vec![[0u32; 16]; mode_count as usize]);
        let error = QueryDisplayConfig(2, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), null_mut());
        assert!(error == 0 && path_count > 0, "error {error}, {path_count} screens");
        let [low, high, id] = [0, 1, 2].map(|i| paths[0][i] as i32);
        let error = DisplayConfigSetDeviceInfo(&[-4, 24, low, high, id, steps]);
        let mut state = [-3, 32, low, high, id, 0, 0, 0];
        DisplayConfigGetDeviceInfo(&mut state);
        println!("{error} {} {} {}", state[5], state[6], state[7]);   // least, present and greatest number of steps
    }
}

fn send(kind: usize, x: i32, y: i32, data: u32, flags: u32) {
    unsafe { SendInput(1, &Input { kind, x, y, data, flags, time: 0, extra: 0 }, size_of::<Input>() as i32) };
    std::thread::sleep(std::time::Duration::from_millis(8));
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| arguments[i].parse::<i32>().unwrap();
    unsafe {
        SetProcessDpiAwarenessContext(-4);   // real pixels
        match arguments[0].as_str() {
            "arrow" => println!("{}", if is_visible(if arguments.len() > 1 { number(1) as usize } else { 32512 }) { "visible" } else { "blank" }),
            "pointer" => {
                let mut info: Pointer = zeroed();
                info.size = size_of::<Pointer>() as u32;
                GetCursorInfo(&mut info);
                println!("{} {} {} {}", info.flags, info.x, info.y, GetSystemMetrics(0x1000));
            }
            "windows" => { EnumWindows(list, 0); }
            "send" | "tray" => {
                let name = wide(if arguments[0] == "tray" { "CatAndMouseTray" } else { "CatAndMouse" });
                SendMessageW(FindWindowW(name.as_ptr(), null()), number(1) as u32, number(2) as usize, number(3) as isize);
            }
            "icon" => {
                let (icon, mut rect) = (Icon { size: size_of::<Icon>() as u32, window: FindWindowW(wide("CatAndMouseTray").as_ptr(), null()), id: 1, name: [0; 4] }, Rect::default());
                let error = Shell_NotifyIconGetRect(&icon, &mut rect);
                println!("{error} {} {} {} {}", rect.left, rect.top, rect.right, rect.bottom);
            }
            "under" => {
                let (mut info, mut name, mut process): (Pointer, _, _) = (zeroed(), [0; 60], 0);
                info.size = size_of::<Pointer>() as u32;
                GetCursorInfo(&mut info);
                let window = GetAncestor(WindowFromPoint(info.x as u32 as u64 | (info.y as u32 as u64) << 32), 2);
                let length = GetClassNameW(window, name.as_mut_ptr(), 60);
                GetWindowThreadProcessId(window, &mut process);
                println!("{} {process} at {} {}", String::from_utf16_lossy(&name[..length as usize]), info.x, info.y);
            }
            "objects" => {
                let process = OpenProcess(0x1000, 0, number(1) as u32);
                println!("{} {}", GetGuiResources(process, 0), GetGuiResources(process, 1));
            }
            "work" => {
                let (process, thread, begin) = (OpenProcess(0x1000, 0, number(1) as u32), GetCurrentThread(), std::time::Instant::now());
                let [mut before, mut after, mut own, mut later] = [0u64; 4];
                QueryThreadCycleTime(thread, &mut own);
                while begin.elapsed().as_millis() < 200 {}   // one core for a fifth of a second
                QueryThreadCycleTime(thread, &mut later);
                QueryProcessCycleTime(process, &mut before);
                std::thread::sleep(std::time::Duration::from_secs(number(2) as u64));
                QueryProcessCycleTime(process, &mut after);
                println!("{}", (after - before) * 1000 / ((later - own) * 5 * number(2) as u64));
            }
            "free" => { ClipCursor(null()); }
            "hand" => (1..arguments.len()).step_by(2).for_each(|i| send(0, number(i), number(i + 1), 0, 1)),
            "warp" => { SetCursorPos(number(1), number(2)); }
            "mouse" => (1..arguments.len()).step_by(2).for_each(|i| send(0, 0, 0, number(i + 1) as u32, u32::from_str_radix(&arguments[i], 16).unwrap())),
            "keys" => for i in 1..arguments.len() {
                send(1, number(i), 0, 0, 0);   // the same bytes as code and flags of a key
                send(1, number(i), 2, 0, 0);
            },
            "reload" => { SystemParametersInfoW(0x57, 0, null_mut(), 2); }
            "screen" => {
                let mut mode = [0u32; 55];
                mode[17] = 220;   // its size, in the lower half
                assert!(EnumDisplaySettingsW(null(), u32::MAX, &mut mode) != 0);
                (mode[18], mode[43], mode[44]) = (0x18_0000, number(1) as u32, number(2) as u32);
                println!("{}", ChangeDisplaySettingsW(&mode, 0));
            }
            "scale" => scale(number(1)),
            "show" => {
                let kind = arguments[1].as_str();
                let shape = match kind { "text" => 32513usize, "wait" => 32514, "hand" => 32649, _ => 32512 };
                let cursor = LoadCursorW(null_mut(), shape as *const u16);
                let answer: Answer = if kind == "hidden" { hides } else { DefWindowProcW };
                let name = wide("Probe");
                RegisterClassExW(&Class { size: size_of::<Class>() as u32, answer: Some(answer), brush: 6 as Handle, name: name.as_ptr(), cursor, ..zeroed() });
                let extended = if kind == "topmost" { 8 } else { 0 };
                let window = CreateWindowExW(extended, name.as_ptr(), name.as_ptr(), 0x9000_0000, number(2), number(3), number(4), number(5), null_mut(), null_mut(), null_mut(), null());
                if kind != "topmost" {
                    // A program that nobody has clicked on may not come to the front by itself, only above everything and back.
                    for above in [-1, -2] { SetWindowPos(window, above, 0, 0, 0, 0, 0x13); }
                    SetForegroundWindow(window);
                }
                if kind == "later" {
                    let window = window as usize;
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        SetWindowPos(window as Handle, -1, 0, 0, 0, 0, 0x13);
                    });
                }
                if kind == "list" {
                    let list = CreateWindowExW(0, wide("COMBOBOX").as_ptr(), null(), 0x5000_0003, 20, 10, number(4) - 40, 300, window, null_mut(), null_mut(), null());
                    for i in 0..9 { SendMessageW(list, 0x143, 0, wide(&format!("entry {i}")).as_ptr() as isize); }   // CB_ADDSTRING
                    SendMessageW(list, 0x14f, 1, 0);   // CB_SHOWDROPDOWN
                }
                if kind == "clip" {
                    ClipCursor(&Rect { left: number(2), top: number(3), right: number(2) + number(4), bottom: number(3) + number(5) });
                }
                println!("ready");
                let mut message = zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 { DispatchMessageW(&message); }
            }
            other => panic!("{other}"),
        }
    }
}
