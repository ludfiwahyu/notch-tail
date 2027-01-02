//! Mengambil alih tombol volume, kecerahan, dan lampu keyboard, supaya HUD-nya tampil di notch.
//! Butuh izin Accessibility.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{self, NonNull};

use objc2::AllocAnyThread;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSSound, NSWorkspace};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, CFString,
    kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGEvent, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType,
};
use objc2_foundation::{NSString, NSURL, NSUserDefaults, ns_string};

use crate::features::hud::Kind;
use crate::features::hud::levels::Levels;
use crate::settings::OptionKey;
use notch_tail_core::features::hud::media_keys::{Action, Key, Steps, action};

/// NSEventTypeSystemDefined, dan subtype tombol medianya.
const SYSTEM_DEFINED: u32 = 14;
const MEDIA_KEY: i16 = 8;
const PRESSED: isize = 0xA;
/// macOS mematikan penyadap yang terlalu lama menjawab.
const DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
/// Option+Shift mengubah nilainya sedikit demi sedikit.
const STEPS: Steps = Steps {
    usual: 1.0 / 16.0,
    fine: 1.0 / 64.0,
};
const FEEDBACK_SOUND: &str =
    "/System/Library/LoginPlugins/BezelServices.loginPlugin/Contents/Resources/volume.aiff";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary) -> u8;
}

struct State {
    levels: Levels,
    option: Cell<OptionKey>,
    changed: Cell<Option<(Kind, f32)>>,
    tap: Cell<Option<NonNull<CFMachPort>>>,
}

/// Penyadapnya berhenti saat dilepas.
pub struct MediaKeys {
    tap: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    /// Alamatnya dipegang penyadap, jadi tidak boleh berpindah.
    state: Box<State>,
}

impl MediaKeys {
    /// `None` bila izin Accessibility belum diberikan.
    pub fn start() -> Option<Self> {
        if !is_permitted(false) {
            return None;
        }
        let state = Box::new(State {
            levels: Levels::new(),
            option: Cell::default(),
            changed: Cell::default(),
            tap: Cell::default(),
        });
        // SAFETY: `state` hidup selama penyadapnya, yang dihentikan di `drop`. Keduanya hanya
        // dipakai di main thread, tempat run loop ini berjalan.
        unsafe {
            let tap = CGEvent::tap_create(
                CGEventTapLocation::HIDEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                1 << SYSTEM_DEFINED,
                Some(handle),
                ptr::from_ref(&*state).cast_mut().cast(),
            )?;
            state.tap.set(Some(NonNull::from(&*tap)));
            let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0)?;
            CFRunLoop::main()?.add_source(Some(&source), kCFRunLoopCommonModes);
            CGEvent::tap_enable(&tap, true);
            Some(Self { tap, source, state })
        }
    }

    pub fn set_option(&self, option: OptionKey) {
        self.state.option.set(option);
    }

    /// Nilai yang baru saja diubah lewat tombol.
    pub fn take(&self) -> Option<(Kind, f32)> {
        self.state.changed.take()
    }

    /// Dari slider di HUD.
    pub fn set(&self, kind: Kind, value: f32) {
        self.state.levels.set(kind, value);
    }
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.tap, false);
        if let Some(run_loop) = CFRunLoop::main() {
            // SAFETY: konstanta Core Foundation.
            run_loop.remove_source(Some(&self.source), unsafe { kCFRunLoopCommonModes });
        }
        self.tap.invalidate();
    }
}

/// `ask` memunculkan dialog izin dari macOS.
pub fn is_permitted(ask: bool) -> bool {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::from_slices(&[&*key], &[CFBoolean::new(ask)]);
    // SAFETY: isinya sesuai dengan dokumentasi fungsi ini.
    unsafe { AXIsProcessTrustedWithOptions(ptr::from_ref(options.as_opaque())) != 0 }
}

/// Mengembalikan event yang harus diteruskan ke macOS, atau null bila sudah ditangani.
unsafe extern "C-unwind" fn handle(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    state: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `state` dari `start`, dan `event` sah selama fungsi ini berjalan.
    let (state, seen) = unsafe { (&*state.cast::<State>(), event.as_ref()) };
    if kind.0 == DISABLED_BY_TIMEOUT {
        if let Some(tap) = state.tap.get() {
            // SAFETY: penyadapnya masih ada, karena fungsi ini baru dipanggil olehnya.
            CGEvent::tap_enable(unsafe { tap.as_ref() }, true);
        }
        return event.as_ptr();
    }
    if handle_key(state, seen).is_some() {
        ptr::null_mut()
    } else {
        event.as_ptr()
    }
}

/// `None` bila bukan tombol yang ditangani, atau Mac ini tidak punya pengaturannya.
fn handle_key(state: &State, event: &CGEvent) -> Option<()> {
    let event = NSEvent::eventWithCGEvent(event)?;
    if event.r#type().0 != SYSTEM_DEFINED as usize || event.subtype().0 != MEDIA_KEY {
        return None;
    }
    let flags = event.modifierFlags();
    let held = [
        NSEventModifierFlags::Option,
        NSEventModifierFlags::Shift,
        NSEventModifierFlags::Command,
    ];
    let held = held.map(|flag| flags.contains(flag));
    let levels = &state.levels;
    let key = pressed(event.data1())?;
    let changed = match action(key, held, state.option.get(), STEPS) {
        Action::Change(kind, change) => {
            let value = levels.change(kind, change)?;
            if kind == Kind::Volume {
                play_feedback();
            }
            (kind, value)
        }
        Action::Mute => (Kind::Volume, levels.toggle_mute()?),
        Action::Show(kind) => (kind, levels.read(kind)?),
        Action::OpenSettings(kind) => {
            open_settings(kind);
            return Some(());
        }
        Action::Nothing => return Some(()),
    };
    state.changed.set(Some(changed));
    Some(())
}

/// Tombol di `data1` milik NSEvent. `None` untuk tombol lain dan untuk tombol yang dilepas.
fn pressed(data1: isize) -> Option<Key> {
    if (data1 >> 8) & 0xFF != PRESSED {
        return None;
    }
    Some(match (data1 >> 16) & 0xFFFF {
        0 => Key::VolumeUp,
        1 => Key::VolumeDown,
        2 => Key::BrightnessUp,
        3 => Key::BrightnessDown,
        7 => Key::Mute,
        21 => Key::KeyboardUp,
        22 => Key::KeyboardDown,
        _ => return None,
    })
}

/// Hanya bila "Play feedback when volume is changed" menyala di System Settings.
fn play_feedback() {
    let defaults = NSUserDefaults::standardUserDefaults();
    if defaults.integerForKey(ns_string!("com.apple.sound.beep.feedback")) != 1 {
        return;
    }
    let path = NSString::from_str(FEEDBACK_SOUND);
    let name = ns_string!("notch-tail-volume");
    let sound = NSSound::soundNamed(name).or_else(|| {
        let sound = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), &path, true)?;
        sound.setName(Some(name));
        Some(sound)
    });
    if let Some(sound) = sound {
        sound.stop();
        sound.play();
    }
}

fn open_settings(kind: Kind) {
    let page = match kind {
        Kind::Volume => "sound",
        Kind::Brightness => "displays",
        Kind::Keyboard => "keyboard",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.{page}");
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_keys_reach_macos() {
        let press = |key: isize| pressed(key << 16 | PRESSED << 8);
        assert_eq!(press(1), Some(Key::VolumeDown));
        assert_eq!(press(21), Some(Key::KeyboardUp));
        assert_eq!(press(16), None, "putar/jeda");
        assert_eq!(pressed(0xB << 8), None, "tombol dilepas");
    }
}
