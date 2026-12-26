// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Another program for the cat to meet: run.py uses it to look at the cat's windows and to play programs with special
//! pointers. Built with rustc alone, so the few functions it needs are declared here.
//!
//! probe arrow                 whether the arrow of the system can be seen: "visible" or "blank"
//! probe pointer               what the system shows at the moment: flags (1 showing, 2 suppressed), x, y, and 1 in a remote session
//! probe windows               class, process, place, visibility and flags of the cat's windows, uppermost first
//! probe send MESSAGE W L      to the main window of the cat, and wait for the answer
//! probe hand X Y ...          moves like a real mouse, in many small steps
//! probe show KIND X Y W H     a window until the program is killed; text, hand, wait, hidden, clip, plain, topmost, desktop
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
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(device: Handle) -> Handle;
    fn CreateDIBSection(device: Handle, format: *const [u32; 11], usage: u32, pixels: *mut *mut u32, section: Handle, offset: u32) -> Handle;
    fn SelectObject(device: Handle, object: Handle) -> Handle;
    fn GdiFlush() -> i32;
}

/// Draws the arrow on a gray square and looks whether anything has changed. Every program sees the same arrow, also when
/// another one has replaced it.
unsafe fn arrow_is_visible() -> bool {
    const SIDE: usize = 64;
    unsafe {
        let (mut pixels, device) = (null_mut(), CreateCompatibleDC(null_mut()));
        let bitmap = CreateDIBSection(device, &[40, SIDE as u32, SIDE as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0, 0], 0, &mut pixels, null_mut(), 0);
        assert!(!bitmap.is_null());
        SelectObject(device, bitmap);
        let pixels = std::slice::from_raw_parts_mut(pixels, SIDE * SIDE);
        pixels.fill(0x80_8080);
        assert!(DrawIconEx(device, 0, 0, LoadCursorW(null_mut(), 32512 as *const u16), 0, 0, 0, null_mut(), 3) != 0);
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

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| arguments[i].parse::<i32>().unwrap();
    unsafe {
        SetProcessDpiAwarenessContext(-4);   // real pixels
        match arguments[0].as_str() {
            "arrow" => println!("{}", if arrow_is_visible() { "visible" } else { "blank" }),
            "pointer" => {
                let mut info: Pointer = zeroed();
                info.size = size_of::<Pointer>() as u32;
                GetCursorInfo(&mut info);
                println!("{} {} {} {}", info.flags, info.x, info.y, GetSystemMetrics(0x1000));
            }
            "windows" => { EnumWindows(list, 0); }
            "send" => { SendMessageW(FindWindowW(wide("CatAndMouse").as_ptr(), null()), number(1) as u32, number(2) as usize, number(3) as isize); }
            "hand" => for step in arguments[1..].chunks(2) {
                let [x, y] = [0, 1].map(|i| step[i].parse::<i32>().unwrap());
                SendInput(1, &Input { kind: 0, x, y, data: 0, flags: 1, time: 0, extra: 0 }, size_of::<Input>() as i32);
                std::thread::sleep(std::time::Duration::from_millis(8));
            },
            "show" => {
                let kind = arguments[1].as_str();
                let shape = match kind { "text" => 32513usize, "wait" => 32514, "hand" => 32649, _ => 32512 };
                let mut cursor = LoadCursorW(null_mut(), shape as *const u16);
                if kind == "hidden" { cursor = null_mut() }
                let name = wide(if kind == "desktop" { "Progman" } else { "Probe" });   // the name of the real one
                RegisterClassExW(&Class { size: size_of::<Class>() as u32, answer: Some(DefWindowProcW), brush: 6 as Handle, name: name.as_ptr(), cursor, ..zeroed() });
                let extended = if kind == "topmost" { 8 } else { 0 };
                CreateWindowExW(extended, name.as_ptr(), name.as_ptr(), 0x9000_0000, number(2), number(3), number(4), number(5), null_mut(), null_mut(), null_mut(), null());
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
