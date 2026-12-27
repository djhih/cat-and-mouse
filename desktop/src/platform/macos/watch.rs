// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! What the system tells about windows and about the volume. None of this needs a permission from the user.
use super::logic::{Area, Window};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2_core_audio::{
    AudioObjectAddPropertyListenerBlock, AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress, AudioObjectRemovePropertyListenerBlock,
    kAudioDevicePropertyMute, kAudioDevicePropertyVolumeScalar, kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyElementWildcard, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};
use std::ptr::{NonNull, null};
use std::sync::Mutex;

/// The visible windows of other programs, from front to back: all, or only those above one of ours.
pub fn windows(above: Option<u32>) -> Vec<Window> {
    let which = if above.is_some() { CGWindowListOption::OptionOnScreenAboveWindow } else { CGWindowListOption::OptionOnScreenOnly };
    let Some(list) = CGWindowListCopyWindowInfo(which | CGWindowListOption::ExcludeDesktopElements, above.unwrap_or(0)) else { return Vec::new() };
    // SAFETY: documented as an array of dictionaries, whose keys are strings.
    let list = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(list) };
    // SAFETY: constants of the system.
    let (number, layer, owner, bounds) = unsafe { (kCGWindowNumber, kCGWindowLayer, kCGWindowOwnerPID, kCGWindowBounds) };
    let own = std::process::id() as i32;
    list.iter().filter_map(|window| {
        let read = |key| window.get(key).and_then(|value| value.downcast_ref::<CFNumber>().and_then(CFNumber::as_i64));
        let (number, layer, owner) = (read(number)?, read(layer)?, read(owner)? as i32);
        let bounds = window.get(bounds)?;
        let mut rect = CGRect::default();
        // SAFETY: a dictionary, which the function examines, and a place for the result.
        let valid = unsafe { CGRectMakeWithDictionaryRepresentation(bounds.downcast_ref::<CFDictionary>(), &mut rect) };
        let area = Area { x: rect.origin.x, y: rect.origin.y, w: rect.size.width, h: rect.size.height };
        (valid && owner != own).then_some(Window { number, layer, owner, area })
    }).collect()
}

/// Whether another window lies above one of ours. No if one of them is not on the screen yet: asked for the windows above
/// such a one, windows() tells all there are.
pub fn is_above(other: i64, ours: u32) -> bool {
    let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else { return false };   // from front to back
    // SAFETY: as above.
    let list = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(list) };
    // SAFETY: a constant of the system.
    let number = unsafe { kCGWindowNumber };
    let place = |wanted| list.iter().position(|window| window.get(number).and_then(|value| value.downcast_ref::<CFNumber>().and_then(CFNumber::as_i64)) == Some(wanted));
    place(other).zip(place(i64::from(ours))).is_some_and(|(other, ours)| other < ours)
}

/// kAudioHardwareServiceDeviceProperty_VirtualMainVolume: what the volume keys change, however many channels there are.
const MAIN_VOLUME: u32 = u32::from_be_bytes(*b"vmvc");
const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;
const DEFAULT_DEVICE: AudioObjectPropertyAddress = address(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain);
const WATCHED: [AudioObjectPropertyAddress; 3] = [
    address(MAIN_VOLUME, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain),
    address(kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementWildcard),
    address(kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain),
];

const fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element }
}

fn read<T: Copy + Default>(object: AudioObjectID, address: AudioObjectPropertyAddress) -> Option<T> {
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    // SAFETY: all pointers are valid during the call, and `size` tells how much fits into `value`; only numbers are read.
    let status = unsafe { AudioObjectGetPropertyData(object, NonNull::from(&address), 0, null(), NonNull::from(&mut size), NonNull::from(&mut value).cast()) };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

type Listener = RcBlock<dyn Fn(u32, NonNull<AudioObjectPropertyAddress>)>;

/// The current output and its volume. The driver of an output may take its time for every answer, so all of this happens
/// in a queue of its own, one thing after the other, where nobody waits for it.
struct Volume { queue: DispatchRetained<DispatchQueue>, listener: Listener, device: AudioObjectID, level: Option<f32> }

// SAFETY: queues may be used from everywhere, and the block consists of nothing but a function.
unsafe impl Send for Volume {}

static VOLUME: Mutex<Option<Volume>> = Mutex::new(None);

/// Calls `tell` on the main thread with every new volume that the user has chosen: 0..1, 0 also if it is muted.
pub fn watch_volume(tell: fn(f64)) {
    let queue = DispatchQueue::new("volume", None);
    let own = queue.clone();
    queue.exec_async(move || {
        let listener = RcBlock::new(move |_, _| {
            if let Ok(mut volume) = VOLUME.lock() && let Some(level) = volume.as_mut().and_then(Volume::changed) {
                DispatchQueue::main().exec_async(move || tell(level));
            }
        });
        let mut volume = Volume { queue: own, listener, device: 0, level: None };
        volume.listen(SYSTEM, DEFAULT_DEVICE, true);
        volume.changed();
        if let Ok(mut place) = VOLUME.lock() {
            *place = Some(volume);
        }
    });
}

impl Volume {
    fn listen(&self, object: AudioObjectID, address: AudioObjectPropertyAddress, on: bool) {
        let (address, queue, listener) = (NonNull::from(&address), Some(&*self.queue), RcBlock::as_ptr(&self.listener));
        // SAFETY: the address is only read during the call, and the block is copied. An error means that the device has
        // no such property or is gone, and then there is nothing to listen to.
        unsafe {
            if on { AudioObjectAddPropertyListenerBlock(object, address, queue, listener) } else { AudioObjectRemovePropertyListenerBlock(object, address, queue, listener) }
        };
    }

    /// None after a change of the output.
    fn changed(&mut self) -> Option<f64> {
        let device = read(SYSTEM, DEFAULT_DEVICE).unwrap_or(0);
        let other_device = device != self.device;
        if other_device {
            WATCHED.iter().for_each(|&address| self.listen(self.device, address, false));
            WATCHED.iter().for_each(|&address| self.listen(device, address, true));
            self.device = device;
        }
        let [main, scalar, mute] = WATCHED;
        let level = if read::<u32>(device, mute) == Some(1) { Some(0.0) } else {
            read::<f32>(device, main).or_else(|| (0..2).find_map(|channel| read(device, AudioObjectPropertyAddress { mElement: channel, ..scalar })))
        };
        let changed = level != self.level && !other_device;
        self.level = level;
        level.filter(|_| changed).map(f64::from)
    }
}
