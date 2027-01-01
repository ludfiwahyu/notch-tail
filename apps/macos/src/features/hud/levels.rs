//! Volume, kecerahan layar, dan lampu keyboard.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{self, NonNull};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, runtime::NSObject};
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectHasProperty, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectSetPropertyData, kAudioDevicePropertyMute, kAudioDevicePropertyVolumeScalar,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_core_graphics::CGMainDisplayID;

use crate::utils::private;

/// Volume setelah dibunyikan lagi, bila volume sebelumnya tidak diketahui.
const DEFAULT_VOLUME: f32 = 0.2;
/// Alat tanpa volume utama mengatur volume setiap salurannya sendiri.
const CHANNELS: [u32; 4] = [1, 2, 3, 4];
const DISPLAY_SERVICES: &std::ffi::CStr =
    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const CORE_BRIGHTNESS: &std::ffi::CStr =
    c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";
/// Keyboard bawaan.
const KEYBOARD: u64 = 1;

/// Urutannya sama dengan `Strings::levels`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Volume,
    Brightness,
    Keyboard,
}

/// Semua nilai antara 0 dan 1.
pub struct Levels {
    /// Hanya untuk alat yang tidak bisa dibisukan.
    before_mute: Cell<f32>,
    keyboard: Option<Retained<NSObject>>,
}

impl Levels {
    pub fn new() -> Self {
        Self {
            before_mute: Cell::new(DEFAULT_VOLUME),
            keyboard: keyboard_client(),
        }
    }

    /// `None` bila Mac atau alat yang sedang dipakai tidak punya pengaturan ini. Volume yang
    /// dibisukan terbaca 0.
    pub fn read(&self, kind: Kind) -> Option<f32> {
        match kind {
            Kind::Volume => {
                let device = output_device()?;
                let volume = volume(device)?;
                Some(if muted(device) == Some(true) {
                    0.0
                } else {
                    volume
                })
            }
            Kind::Brightness => brightness(),
            Kind::Keyboard => {
                let client = self.keyboard.as_ref()?;
                // SAFETY: signature `brightnessForKeyboard:` milik KeyboardBrightnessClient.
                Some(unsafe { msg_send![client, brightnessForKeyboard: KEYBOARD] })
            }
        }
    }

    pub fn set(&self, kind: Kind, value: f32) {
        let value = value.clamp(0.0, 1.0);
        match kind {
            Kind::Volume => set_volume(value),
            Kind::Brightness => set_brightness(value),
            Kind::Keyboard => {
                if let Some(client) = &self.keyboard {
                    // SAFETY: signature `setBrightness:forKeyboard:` milik KeyboardBrightnessClient.
                    let _: bool =
                        unsafe { msg_send![client, setBrightness: value, forKeyboard: KEYBOARD] };
                }
            }
        }
    }

    /// Menambah dari volume sebelum dibisukan, sama seperti macOS.
    pub fn change(&self, kind: Kind, change: f32) -> Option<f32> {
        let current = match kind {
            Kind::Volume => volume(output_device()?),
            _ => self.read(kind),
        }?;
        let value = (current + change).clamp(0.0, 1.0);
        self.set(kind, value);
        Some(value)
    }

    /// Membisukan atau membunyikan, lalu mengembalikan volume yang terdengar.
    pub fn toggle_mute(&self) -> Option<f32> {
        let device = output_device()?;
        let current = volume(device)?;
        if let Some(muted) = muted(device) {
            set_muted(device, !muted);
            return Some(if muted { current } else { 0.0 });
        }
        let new = if current > 0.0 {
            self.before_mute.set(current);
            0.0
        } else {
            self.before_mute.get()
        };
        set_volume(new);
        Some(new)
    }
}

fn address(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: element,
    }
}

/// # Safety
/// `T` harus tipe C milik properti itu.
unsafe fn property<T: Default>(
    device: AudioObjectID,
    mut address: AudioObjectPropertyAddress,
) -> Option<T> {
    let address = NonNull::from(&mut address);
    let mut size = size_of::<T>() as u32;
    let mut value = T::default();
    // SAFETY: semua pointer menunjuk variabel lokal, dan `size` ukuran `value`.
    unsafe {
        let ok = AudioObjectHasProperty(device, address)
            && AudioObjectGetPropertyData(
                device,
                address,
                0,
                ptr::null(),
                NonNull::from(&mut size),
                NonNull::from(&mut value).cast::<c_void>(),
            ) == 0;
        (ok && size as usize == size_of::<T>()).then_some(value)
    }
}

/// # Safety
/// `T` harus tipe C milik properti itu.
unsafe fn set_property<T>(
    device: AudioObjectID,
    mut address: AudioObjectPropertyAddress,
    mut value: T,
) -> bool {
    let address = NonNull::from(&mut address);
    // SAFETY: semua pointer menunjuk variabel lokal.
    unsafe {
        AudioObjectHasProperty(device, address)
            && AudioObjectSetPropertyData(
                device,
                address,
                0,
                ptr::null(),
                size_of::<T>() as u32,
                NonNull::from(&mut value).cast::<c_void>(),
            ) == 0
    }
}

fn output_device() -> Option<AudioObjectID> {
    let address = address(
        kAudioHardwarePropertyDefaultOutputDevice,
        kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyElementMain,
    );
    // SAFETY: properti ini berisi AudioObjectID.
    let device: AudioObjectID =
        unsafe { property(kAudioObjectSystemObject as AudioObjectID, address) }?;
    (device != 0).then_some(device)
}

fn volume_address(element: u32) -> AudioObjectPropertyAddress {
    address(
        kAudioDevicePropertyVolumeScalar,
        kAudioObjectPropertyScopeOutput,
        element,
    )
}

/// Volume utama, atau rata-rata semua salurannya.
fn volume(device: AudioObjectID) -> Option<f32> {
    // SAFETY: properti ini berisi Float32.
    let read = |element| unsafe { property::<f32>(device, volume_address(element)) };
    if let Some(volume) = read(kAudioObjectPropertyElementMain) {
        return Some(volume);
    }
    let channels: Vec<f32> = CHANNELS.into_iter().filter_map(read).collect();
    (!channels.is_empty()).then(|| channels.iter().sum::<f32>() / channels.len() as f32)
}

fn set_volume(value: f32) {
    let Some(device) = output_device() else {
        return;
    };
    let was_muted = muted(device);
    if was_muted == Some(true) && value > 0.0 {
        set_muted(device, false);
    }
    // SAFETY: properti ini berisi Float32.
    let write = |element| unsafe { set_property(device, volume_address(element), value) };
    if !write(kAudioObjectPropertyElementMain) {
        for channel in CHANNELS {
            write(channel);
        }
    }
    if was_muted == Some(false) && value == 0.0 {
        set_muted(device, true);
    }
}

fn mute_address() -> AudioObjectPropertyAddress {
    address(
        kAudioDevicePropertyMute,
        kAudioObjectPropertyScopeOutput,
        kAudioObjectPropertyElementMain,
    )
}

/// `None` bila alatnya tidak bisa dibisukan.
fn muted(device: AudioObjectID) -> Option<bool> {
    // SAFETY: properti ini berisi UInt32.
    unsafe { property::<u32>(device, mute_address()) }.map(|muted| muted != 0)
}

fn set_muted(device: AudioObjectID, muted: bool) {
    // SAFETY: properti ini berisi UInt32.
    unsafe { set_property(device, mute_address(), u32::from(muted)) };
}

/// Kecerahan layar utama. `None` untuk monitor yang tidak diatur oleh macOS.
fn brightness() -> Option<f32> {
    type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
    let mut value = 0.0;
    // SAFETY: signature DisplayServicesGetBrightness, dan `value` variabel lokal.
    let status = unsafe {
        let get: Get = private::function(DISPLAY_SERVICES, c"DisplayServicesGetBrightness")?;
        get(CGMainDisplayID(), &raw mut value)
    };
    (status == 0).then_some(value)
}

fn set_brightness(value: f32) {
    type Set = unsafe extern "C" fn(u32, f32) -> i32;
    // SAFETY: signature DisplayServicesSetBrightness.
    unsafe {
        let set: Option<Set> = private::function(DISPLAY_SERVICES, c"DisplayServicesSetBrightness");
        if let Some(set) = set {
            set(CGMainDisplayID(), value);
        }
    }
}

/// `None` di Mac tanpa keyboard yang menyala.
fn keyboard_client() -> Option<Retained<NSObject>> {
    private::load(CORE_BRIGHTNESS)?;
    let class = AnyClass::get(c"KeyboardBrightnessClient")?;
    // SAFETY: `new`, `copyKeyboardBacklightIDs`, dan `count` tanpa argumen.
    unsafe {
        let client: Retained<NSObject> = msg_send![class, new];
        let keyboards: Option<Retained<AnyObject>> = msg_send![&client, copyKeyboardBacklightIDs];
        let count: usize = msg_send![&keyboards?, count];
        (count > 0).then_some(client)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cek manual: cetak ketiga nilainya, lalu tulis nilai yang sama.
    /// `cargo test print_levels -- --ignored --nocapture`
    #[test]
    #[ignore = "membaca volume dan kecerahan Mac ini"]
    fn print_levels() {
        let levels = Levels::new();
        for kind in [Kind::Volume, Kind::Brightness, Kind::Keyboard] {
            let value = levels.read(kind);
            println!("{kind:?}: {value:?}");
            if let Some(value) = value.filter(|value| *value > 0.0) {
                levels.set(kind, value);
                let after = levels.read(kind).unwrap();
                assert!((after - value).abs() < 0.02, "{kind:?} berubah: {after}");
            }
        }
    }
}
