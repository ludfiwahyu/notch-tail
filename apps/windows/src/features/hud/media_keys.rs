//! Mengambil alih tombol volume, supaya HUD-nya tampil di notch dan bukan di taskbar. Memakai pintasan
//! Windows, jadi tombol lain tidak pernah sampai ke sini.

use notch_tail_core::features::hud::media_keys::{Action, Key, Steps, action};
use windows::Win32::Foundation::{HWND, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY,
    VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

use super::{Kind, levels};
use crate::settings::OptionKey;

/// Nomor pertamanya, supaya tidak tertukar dengan pintasan dari pengaturan.
const FIRST: usize = 100;
const KEYS: [(VIRTUAL_KEY, Key); 3] = [
    (VK_VOLUME_UP, Key::VolumeUp),
    (VK_VOLUME_DOWN, Key::VolumeDown),
    (VK_VOLUME_MUTE, Key::Mute),
];
/// Alt dan Shift yang ikut ditekan.
const HELD: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];
/// Sebesar langkah Windows sendiri.
const STEPS: Steps = Steps {
    usual: 0.02,
    fine: 0.01,
};

/// Tombolnya dikembalikan ke Windows saat dilepas.
pub struct MediaKeys {
    /// Menerima WM_HOTKEY.
    window: HWND,
}

impl MediaKeys {
    pub fn start(window: HWND) -> Self {
        for (id, key, held) in all() {
            // SAFETY: tanpa syarat. Kombinasi yang sudah dipakai aplikasi lain membuatnya gagal.
            let taken = unsafe { RegisterHotKey(Some(window), id as i32, held, key.0.into()) };
            if let Err(error) = taken {
                eprintln!("tombol volume {:#x} sudah dipakai: {error}", key.0);
            }
        }
        Self { window }
    }
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        for (id, ..) in all() {
            // SAFETY: gagal hanya bila nomornya tidak terdaftar.
            let _ = unsafe { UnregisterHotKey(Some(self.window), id as i32) };
        }
    }
}

/// Nomor, tombol, dan tombol bantu dari setiap kombinasi.
fn all() -> impl Iterator<Item = (usize, VIRTUAL_KEY, HOT_KEY_MODIFIERS)> {
    (0..KEYS.len() * HELD.len()).map(|index| {
        let (alt, shift) = HELD[index % HELD.len()];
        let held = [(alt, MOD_ALT), (shift, MOD_SHIFT)];
        let held = held.into_iter().filter(|(on, _)| *on);
        let held = held.fold(HOT_KEY_MODIFIERS(0), |all, (_, key)| all | key);
        (FIRST + index, KEYS[index / HELD.len()].0, held)
    })
}

/// Tombol di WM_HOTKEY itu, serta Option atau Alt, Shift, dan Command yang ikut ditekan.
fn pressed(wparam: WPARAM) -> Option<(Key, [bool; 3])> {
    let index = wparam.0.checked_sub(FIRST)?;
    let (_, key) = KEYS.get(index / HELD.len())?;
    let (alt, shift) = HELD[index % HELD.len()];
    Some((*key, [alt, shift, false]))
}

/// Menjalankan WM_HOTKEY itu. Mengembalikan yang harus ditampilkan di HUD, antara 0 dan 1.
pub fn handle(wparam: WPARAM, option_key: OptionKey) -> Option<(Kind, f32)> {
    let (key, held) = pressed(wparam)?;
    match action(key, held, option_key, STEPS) {
        Action::Change(kind, change) => Some((kind, levels::change(kind, change)?)),
        Action::Mute => Some((Kind::Volume, levels::toggle_mute()?)),
        Action::Show(kind) => Some((kind, levels::read(kind)?)),
        Action::OpenSettings(kind) => {
            open_settings(kind);
            None
        }
        Action::Nothing => None,
    }
}

fn open_settings(kind: Kind) {
    let page = match kind {
        Kind::Volume => "sound",
        Kind::Brightness => "display",
        Kind::Keyboard => "typing",
    };
    let address = HSTRING::from(format!("ms-settings:{page}"));
    // SAFETY: alamatnya ada sampai fungsinya selesai.
    unsafe { ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_combination_is_recognised_by_its_number() {
        let all: Vec<_> = all().collect();
        assert_eq!(all.len(), 12);
        for (id, key, held) in all {
            let (found, [alt, shift, command]) = pressed(WPARAM(id)).unwrap();
            assert!(KEYS.contains(&(key, found)));
            assert_eq!(alt, held.contains(MOD_ALT));
            assert_eq!(shift, held.contains(MOD_SHIFT));
            assert!(!command);
        }
        // Nomor pintasan dari pengaturan, dan nomor yang tidak dipakai.
        for id in [0, 1, FIRST - 1, FIRST + 12] {
            assert_eq!(pressed(WPARAM(id)), None);
        }
    }
}
