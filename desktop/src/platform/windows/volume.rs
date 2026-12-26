// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Windows calls us when the volume of the speakers changes, whoever changed it. The interfaces are written out here,
//! because the light crate for Windows has none.
use super::{MAIN, TRAY, tell, tray};
use std::ffi::c_void;
use std::mem::transmute_copy;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{E_NOINTERFACE, PROPERTYKEY, S_OK};
use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_sys::core::{BOOL, GUID, HRESULT};

const ENUMERATOR_CLASS: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
const SPEAKERS: i32 = 0;   // eRender
const ORDINARY: i32 = 0;   // eConsole: neither music nor calls in particular

type This = *mut c_void;

/// An object of the system. Its functions are called by their place in the interface.
struct Object(This);
impl Object {
    /// # Safety
    /// `F` is the type of the function at this place.
    unsafe fn function<F>(&self, place: usize) -> F {
        // SAFETY: every such object begins with a pointer to the table of its functions.
        unsafe { transmute_copy(&*(*self.0.cast::<*const *const c_void>()).add(place)) }
    }
    /// For the functions that only take one other object.
    ///
    /// # Safety
    /// The function at this place takes such an object.
    unsafe fn tell(&self, place: usize, other: This) -> HRESULT {
        // SAFETY: promised by the caller.
        unsafe { self.function::<unsafe extern "system" fn(This, This) -> HRESULT>(place)(self.0, other) }
    }
}
impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: Release is at the same place in all interfaces.
        unsafe { self.function::<unsafe extern "system" fn(This) -> u32>(2)(self.0) };
    }
}

/// Exists as long as the program; the core ignores the volume if the user does not want a reaction.
pub struct Volume { devices: Object, speakers: Option<Object> }

impl Volume {
    /// COM has to be initialized for several threads.
    pub fn watch() -> Option<Volume> {
        let mut devices = null_mut();
        // SAFETY: as declared in mmdeviceapi.h. The callback is never freed.
        unsafe {
            if CoCreateInstance(&ENUMERATOR_CLASS, null_mut(), CLSCTX_INPROC_SERVER, &ENUMERATOR, &mut devices) != S_OK {
                return None;
            }
            let devices = Object(devices);
            devices.tell(6, (&raw const DEVICES).cast_mut().cast());   // RegisterEndpointNotificationCallback
            let mut volume = Volume { devices, speakers: None };
            volume.attach();
            Some(volume)
        }
    }

    /// Follows the speakers that are in use now.
    pub fn attach(&mut self) {
        let (mut device, mut speakers) = (null_mut(), null_mut());
        // SAFETY: as declared in mmdeviceapi.h and endpointvolume.h.
        unsafe {
            if let Some(speakers) = self.speakers.take() {
                speakers.tell(4, (&raw const LEVEL).cast_mut().cast());   // UnregisterControlChangeNotify
            }
            let default: unsafe extern "system" fn(This, i32, i32, *mut This) -> HRESULT = self.devices.function(4);
            if default(self.devices.0, SPEAKERS, ORDINARY, &mut device) != S_OK {
                return;   // none; we are told when there are some
            }
            let device = Object(device);
            let activate: unsafe extern "system" fn(This, *const GUID, u32, *const c_void, *mut This) -> HRESULT = device.function(3);
            if activate(device.0, &ENDPOINT_VOLUME, CLSCTX_INPROC_SERVER, null(), &mut speakers) == S_OK {
                let speakers = Object(speakers);
                speakers.tell(3, (&raw const LEVEL).cast_mut().cast());   // RegisterControlChangeNotify
                self.speakers = Some(speakers);
            }
        }
    }
}

// The two objects that the system calls, from threads of its own. They live as long as the program, so nobody counts.

#[repr(C)]
struct Common {
    query: unsafe extern "system" fn(This, *const GUID, *mut This) -> HRESULT,
    add: unsafe extern "system" fn(This) -> u32,
    release: unsafe extern "system" fn(This) -> u32,
}
const COMMON: Common = Common { query, add: count, release: count };
unsafe extern "system" fn count(_: This) -> u32 { 1 }

/// The first part of an interface's name is enough to tell it from others: IUnknown, IAudioEndpointVolumeCallback and
/// IMMNotificationClient. Nobody asks one of our objects for what only the other can do.
unsafe extern "system" fn query(this: This, name: *const GUID, out: *mut This) -> HRESULT {
    // SAFETY: valid pointers by the rules of COM.
    unsafe {
        let known = [0, 0x657804fa, 0x7991eec9].contains(&(*name).data1);
        *out = if known { this } else { null_mut() };
        if known { S_OK } else { E_NOINTERFACE }
    }
}

#[repr(C)]
struct Notification { context: GUID, muted: BOOL, level: f32 }
#[repr(C)]
struct LevelTable { common: Common, notify: unsafe extern "system" fn(This, *const Notification) -> HRESULT }
static LEVEL: &LevelTable = &LevelTable { common: COMMON, notify: level_changed };

unsafe extern "system" fn level_changed(_: This, data: *const Notification) -> HRESULT {
    // SAFETY: valid during the call.
    let level = unsafe { if (*data).muted != 0 { 0.0 } else { (*data).level } };
    tell(&MAIN, super::VOLUME, (level.clamp(0.0, 1.0) * 1000.0) as usize);
    S_OK
}

#[repr(C)]
struct DevicesTable {
    common: Common,
    state: unsafe extern "system" fn(This, *const u16, u32) -> HRESULT,
    added: unsafe extern "system" fn(This, *const u16) -> HRESULT,
    removed: unsafe extern "system" fn(This, *const u16) -> HRESULT,
    default: unsafe extern "system" fn(This, i32, i32, *const u16) -> HRESULT,
    property: unsafe extern "system" fn(This, *const u16, PROPERTYKEY) -> HRESULT,
}
static DEVICES: &DevicesTable = &DevicesTable {
    common: COMMON, state: ignore_state, added: ignore, removed: ignore, default: default_changed, property: ignore_property,
};
unsafe extern "system" fn ignore_state(_: This, _: *const u16, _: u32) -> HRESULT { S_OK }
unsafe extern "system" fn ignore(_: This, _: *const u16) -> HRESULT { S_OK }
unsafe extern "system" fn ignore_property(_: This, _: *const u16, _: PROPERTYKEY) -> HRESULT { S_OK }
unsafe extern "system" fn default_changed(_: This, flow: i32, role: i32, _: *const u16) -> HRESULT {
    if (flow, role) == (SPEAKERS, ORDINARY) {
        tell(&TRAY, tray::OTHER_SPEAKERS, 0);   // later: nothing may be registered from here
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::system::create_window;
    use std::mem::zeroed;
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, PM_REMOVE, PeekMessageW, WM_APP};
    use windows_sys::core::w;

    /// Calls our objects by the places of their functions, as the system does. Wine never tells about the volume.
    #[test]
    fn passes_on_what_the_system_tells() {
        let window = create_window(w!("CatAndMouseTest"), Some(DefWindowProcW), 0).unwrap();
        MAIN.store(window, Ordering::Release);
        TRAY.store(window, Ordering::Release);
        let [level, devices] = [(&raw const LEVEL).cast::<c_void>(), (&raw const DEVICES).cast()].map(|object| Object(object.cast_mut()));
        // SAFETY: as declared in endpointvolume.h and mmdeviceapi.h; our own window, and the message is written before it is used.
        unsafe {
            let arrived = || {
                let mut message = zeroed();
                (PeekMessageW(&mut message, window, WM_APP, u32::MAX, PM_REMOVE) != 0).then_some((message.message, message.wParam))
            };
            let notify: unsafe extern "system" fn(This, *const Notification) -> HRESULT = level.function(3);
            for (muted, fraction, thousandths) in [(0, 0.4, 400), (1, 0.4, 0), (0, 1.0, 1000)] {
                assert_eq!(notify(level.0, &Notification { context: zeroed(), muted, level: fraction }), S_OK);
                assert_eq!(arrived(), Some((super::super::VOLUME, thousandths)));
            }
            let default: unsafe extern "system" fn(This, i32, i32, *const u16) -> HRESULT = devices.function(6);
            for (flow, role, expected) in [(SPEAKERS, ORDINARY, Some((tray::OTHER_SPEAKERS, 0))), (1, ORDINARY, None), (SPEAKERS, 2, None)] {   // 1: microphones, 2: calls
                assert_eq!((default(devices.0, flow, role, null()), arrived()), (S_OK, expected));
            }
        }
    }
}
