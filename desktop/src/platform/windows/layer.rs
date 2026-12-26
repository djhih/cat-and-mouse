// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! A small window with a picture, above the others, that lets every click through. Windows keeps a copy of the pixels,
//! so moving it costs next to nothing.
use super::{create_window, last_error};
use crate::app::Picture;
use std::mem::zeroed;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

pub struct Layer {
    window: HWND,
    device: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,   // belongs to the bitmap
    size: usize,
    at: (i32, i32),
    visible: bool,
    stale: bool,        // the last upload failed
}

impl Layer {
    pub fn new() -> std::result::Result<Layer, String> {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = create_window(w!("CatAndMouseLayer"), Some(DefWindowProcW), style)?;
        // SAFETY: a device context in memory, like the screen.
        let device = unsafe { CreateCompatibleDC(null_mut()) };
        if device.is_null() {
            return Err(last_error("CreateCompatibleDC"));
        }
        Ok(Layer { window, device, bitmap: null_mut(), pixels: null_mut(), size: 0, at: (0, 0), visible: false, stale: true })
    }

    /// True if anything on the screen has changed.
    pub fn show(&mut self, picture: Option<Picture>) -> bool {
        let Some(picture) = picture else {
            let was = std::mem::take(&mut self.visible);
            if was {
                // SAFETY: our own window.
                unsafe { ShowWindow(self.window, SW_HIDE) };
            }
            return was;
        };
        let at = (picture.x as i32, picture.y as i32);
        let upload = picture.changed || self.stale;
        if !upload && at == self.at && self.visible {
            return false;
        }
        if upload {
            self.stale = !self.upload(&picture, at);   // then the next frame tries it again
        } else if at != self.at {
            self.place(null_mut(), at, SWP_NOZORDER);
        }
        self.at = at;
        if !self.visible {
            self.visible = true;
            self.place(HWND_TOPMOST, at, SWP_SHOWWINDOW);
        }
        true
    }

    /// Above menus and tooltips, which come later and are topmost as well.
    pub fn raise(&self) {
        if self.visible {
            self.place(HWND_TOPMOST, self.at, 0);
        }
    }

    /// Whether this other window covers it.
    pub fn is_below(&self, other: HWND) -> bool {
        // SAFETY: plain values; null after the uppermost window.
        let higher = std::iter::successors(Some(self.window), |&window| Some(unsafe { GetWindow(window, GW_HWNDPREV) }).filter(|window| !window.is_null()));
        self.visible && higher.take(300).any(|window| window == other)   // the order may change meanwhile, so not without a limit
    }

    fn place(&self, above: HWND, (x, y): (i32, i32), flags: SET_WINDOW_POS_FLAGS) {
        // SAFETY: our own window.
        unsafe { SetWindowPos(self.window, above, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | flags) };
    }

    fn upload(&mut self, picture: &Picture, (x, y): (i32, i32)) -> bool {
        let size = picture.size as i32;
        // SAFETY: the bitmap has size * size pixels of 32 bits, as many as the picture, and lives until it is replaced.
        unsafe {
            if self.size != picture.size {
                let mut info: BITMAPINFO = zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..zeroed()
                };
                let mut pixels = null_mut();
                let bitmap = CreateDIBSection(self.device, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
                if bitmap.is_null() {
                    return false;
                }
                SelectObject(self.device, bitmap);
                DeleteObject(self.bitmap);   // null the first time, which is allowed
                (self.bitmap, self.pixels, self.size) = (bitmap, pixels.cast(), picture.size);
            }
            std::slice::from_raw_parts_mut(self.pixels, picture.size * picture.size).copy_from_slice(picture.pixels);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let (to, from, extent) = (POINT { x, y }, POINT { x: 0, y: 0 }, SIZE { cx: size, cy: size });
            UpdateLayeredWindow(self.window, null_mut(), &to, &extent, self.device, &from, 0, &blend, ULW_ALPHA) != 0
        }
    }
}
