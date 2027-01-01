//! Pintasan keyboard yang berlaku di semua aplikasi, dan kombinasi tombol yang direkam di pengaturan.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::Result;

use crate::settings::{Shortcut, ShortcutAction};

/// Pintasan yang sedang terdaftar di Windows.
pub struct Shortcuts {
    /// Menerima WM_HOTKEY.
    window: HWND,
    shortcuts: RefCell<Vec<Shortcut>>,
    /// Banyaknya nomor yang pernah didaftarkan.
    registered: Cell<i32>,
}

impl Shortcuts {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            shortcuts: RefCell::default(),
            registered: Cell::default(),
        }
    }

    /// Urutannya sama dengan `ShortcutAction::ALL`. Kosong berarti tidak ada yang berlaku.
    pub fn set(&self, shortcuts: &[Shortcut]) {
        if *self.shortcuts.borrow() == shortcuts {
            return;
        }
        self.clear();
        self.shortcuts.replace(shortcuts.to_vec());
        self.registered.set(shortcuts.len() as i32);
        for (id, shortcut) in (0..).zip(shortcuts) {
            if let Err(error) = register(self.window, id, shortcut) {
                eprintln!("pintasan {} sudah dipakai: {error}", shortcut.name);
            }
        }
    }

    fn clear(&self) {
        for id in 0..self.registered.take() {
            // SAFETY: gagal hanya bila nomornya tidak terdaftar.
            let _ = unsafe { UnregisterHotKey(Some(self.window), id) };
        }
    }
}

impl Drop for Shortcuts {
    fn drop(&mut self) {
        self.clear();
    }
}

fn register(window: HWND, id: i32, shortcut: &Shortcut) -> Result<()> {
    let Some(key) = shortcut.key else {
        return Ok(());
    };
    // SAFETY: tanpa syarat. Kombinasi yang sudah dipakai aplikasi lain membuatnya gagal.
    unsafe { RegisterHotKey(Some(window), id, modifiers(shortcut), key.into()) }
}

/// Yang dijalankan WM_HOTKEY itu.
pub fn pressed(wparam: WPARAM) -> Option<ShortcutAction> {
    ShortcutAction::ALL.get(wparam.0).copied()
}

fn modifiers(shortcut: &Shortcut) -> HOT_KEY_MODIFIERS {
    let parts = [
        (shortcut.control, MOD_CONTROL),
        (shortcut.option, MOD_ALT),
        (shortcut.shift, MOD_SHIFT),
        (shortcut.command, MOD_WIN),
    ];
    let parts = parts.iter().filter(|(on, _)| *on);
    // Menahan tombolnya hanya dihitung sekali.
    parts.fold(MOD_NOREPEAT, |all, (_, part)| all | *part)
}

/// Hasil satu tombol yang ditekan selama pintasannya direkam.
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    /// Baru tombol seperti Ctrl, atau kombinasi yang tidak bisa dipakai.
    Waiting,
    Cancelled,
    /// Kosong bila pintasannya dihapus.
    Done(Shortcut),
}

/// `held` adalah Ctrl, Alt, Shift, dan tombol Windows, dan `lparam` dari pesan tombolnya.
pub fn record(key: VIRTUAL_KEY, held: [bool; 4], lparam: LPARAM) -> Recorded {
    let [control, option, shift, command] = held;
    let plain = !(control || option || command);
    match key {
        VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN => Recorded::Waiting,
        VK_ESCAPE if plain => Recorded::Cancelled,
        VK_BACK | VK_DELETE if plain => Recorded::Done(Shortcut::default()),
        // Tanpa Ctrl, Alt, atau tombol Windows, tombolnya tidak bisa lagi dipakai mengetik.
        _ if plain => Recorded::Waiting,
        _ => Recorded::Done(Shortcut {
            key: Some(key.0),
            command,
            shift,
            option,
            control,
            name: name(key, lparam),
        }),
    }
}

/// Nama tombolnya menurut susunan keyboard yang sedang dipakai.
fn name(key: VIRTUAL_KEY, lparam: LPARAM) -> String {
    let mut name = [0; 32];
    // SAFETY: panjang `name` ikut dikirim.
    let length = unsafe { GetKeyNameTextW(lparam.0 as i32, &mut name) };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    if name.is_empty() {
        format!("0x{:02X}", key.0)
    } else {
        name.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [bool; 4] = [false; 4];
    const CONTROL: [bool; 4] = [true, false, false, false];

    #[test]
    fn only_combinations_that_do_not_block_typing_are_recorded() {
        let press = |key, held| record(key, held, LPARAM(0));
        assert_eq!(press(VK_CONTROL, CONTROL), Recorded::Waiting);
        assert_eq!(press(VK_H, NONE), Recorded::Waiting);
        assert_eq!(press(VK_H, [false, false, true, false]), Recorded::Waiting);
        assert_eq!(press(VK_ESCAPE, NONE), Recorded::Cancelled);
        assert_eq!(press(VK_BACK, NONE), Recorded::Done(Shortcut::default()));
        let Recorded::Done(shortcut) = press(VK_H, [true, false, true, false]) else {
            panic!("kombinasinya terekam");
        };
        assert_eq!(shortcut.key, Some(VK_H.0));
        assert!(shortcut.control && shortcut.shift && !shortcut.option);
        assert_eq!(modifiers(&shortcut), MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT);
    }

    #[test]
    fn keys_are_named_like_on_the_keyboard() {
        // Kode tombol H di semua keyboard.
        assert_eq!(name(VK_H, LPARAM(0x23 << 16)), "H");
        assert_eq!(name(VK_F13, LPARAM(0)), "0x7C");
    }

    #[test]
    fn messages_name_their_action() {
        assert_eq!(pressed(WPARAM(0)), Some(ShortcutAction::ALL[0]));
        assert_eq!(pressed(WPARAM(9)), None);
    }
}
