//! Pintasan keyboard yang berlaku di semua aplikasi, dan kombinasi tombol yang direkam di pengaturan.

use std::cell::{Cell, RefCell};
use std::mem;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::core::Result;

use crate::settings::{Chord, Shortcut, ShortcutAction};
use crate::utils::window;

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

/// Semua tombolnya sedang ditahan, di aplikasi mana pun.
pub fn is_held(chord: &Chord) -> bool {
    let mut keys = chord.keys.iter();
    !chord.keys.is_empty() && keys.all(|key| window::is_held(VIRTUAL_KEY(*key)))
}

/// Satu tombol yang ditekan atau dilepas selama direkam.
#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub key: VIRTUAL_KEY,
    pub down: bool,
    /// Ctrl, Alt, Shift, dan tombol Windows.
    pub held: [bool; 4],
    /// Dari pesan tombolnya.
    pub lparam: LPARAM,
}

/// Hasil satu tombol yang ditekan atau dilepas selama direkam.
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded<T> {
    /// Baru tombol seperti Ctrl, atau kombinasi yang tidak bisa dipakai.
    Waiting,
    Cancelled,
    /// Kosong bila pintasannya dihapus.
    Done(T),
}

pub fn record(stroke: Stroke) -> Recorded<Shortcut> {
    let Stroke { key, lparam, .. } = stroke;
    let [control, option, shift, command] = stroke.held;
    let plain = !(control || option || command);
    match key {
        _ if !stroke.down => Recorded::Waiting,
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

/// Mengumpulkan tombol yang ditekan bersamaan ke dalam `chord`. Selesai begitu salah satunya dilepas.
pub fn collect(chord: &mut Chord, stroke: Stroke) -> Recorded<Chord> {
    let Stroke { key, lparam, .. } = stroke;
    let known = chord.keys.contains(&key.0);
    match key {
        _ if !stroke.down && known => Recorded::Done(mem::take(chord)),
        // Tombol yang memulai rekamannya baru dilepas, atau masih ditahan.
        _ if !stroke.down || known || repeats(lparam) => Recorded::Waiting,
        VK_ESCAPE if chord.keys.is_empty() => Recorded::Cancelled,
        VK_BACK | VK_DELETE if chord.keys.is_empty() => Recorded::Done(Chord::default()),
        _ => {
            if !chord.keys.is_empty() {
                chord.name.push('+');
            }
            chord.keys.push(key.0);
            chord.name.push_str(&match key {
                VK_CONTROL => "Ctrl".into(),
                VK_MENU => "Alt".into(),
                VK_SHIFT => "Shift".into(),
                VK_LWIN | VK_RWIN => "Win".into(),
                _ => name(key, lparam),
            });
            Recorded::Waiting
        }
    }
}

/// Tombolnya sudah ditekan sebelum pesan ini.
fn repeats(lparam: LPARAM) -> bool {
    lparam.0 & 1 << 30 != 0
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

    fn stroke(key: VIRTUAL_KEY, down: bool, held: [bool; 4]) -> Stroke {
        Stroke {
            key,
            down,
            held,
            lparam: LPARAM(0),
        }
    }

    #[test]
    fn only_combinations_that_do_not_block_typing_are_recorded() {
        let press = |key, held| record(stroke(key, true, held));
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
    fn keys_held_together_are_collected_until_one_is_released() {
        let mut chord = Chord::default();
        let mut press = |key, down| collect(&mut chord, stroke(key, down, NONE));
        assert_eq!(press(VK_RETURN, false), Recorded::Waiting, "yang memulai");
        for key in [VK_CONTROL, VK_F13, VK_CONTROL] {
            assert_eq!(press(key, true), Recorded::Waiting);
        }
        let expected = Chord {
            keys: vec![VK_CONTROL.0, VK_F13.0],
            name: "Ctrl+0x7C".into(),
        };
        assert_eq!(press(VK_F13, false), Recorded::Done(expected));
        assert_eq!(press(VK_CONTROL, false), Recorded::Waiting, "mulai lagi");
        assert_eq!(press(VK_ESCAPE, true), Recorded::Cancelled);
        assert_eq!(press(VK_DELETE, true), Recorded::Done(Chord::default()));

        let repeated = Stroke {
            lparam: LPARAM(1 << 30),
            ..stroke(VK_SPACE, true, NONE)
        };
        assert_eq!(collect(&mut chord, repeated), Recorded::Waiting);
        assert!(chord.keys.is_empty(), "masih ditahan sejak memulai");
    }

    #[test]
    fn a_missing_chord_is_never_held() {
        assert!(!is_held(&Chord::default()));
        // Tombol yang tidak ada di keyboard mana pun.
        let chord = Chord {
            keys: vec![0x07],
            ..Chord::default()
        };
        assert!(!is_held(&chord));
    }

    #[test]
    fn keys_are_named_like_on_the_keyboard() {
        // Kode tombol H di semua keyboard.
        assert_eq!(name(VK_H, LPARAM(0x23 << 16)), "H");
        assert_eq!(name(VK_F13, LPARAM(0)), "0x7C");
    }

    #[test]
    fn the_usual_chord_is_named_after_its_keys() {
        // Kode tombol F10 dan F11 di semua keyboard.
        let keys = [(VK_F10, 0x44), (VK_F11, 0x57)];
        let expected = Chord {
            keys: keys.map(|(key, _)| key.0).into(),
            name: keys
                .map(|(key, code)| name(key, LPARAM(code << 16)))
                .join("+"),
        };
        assert_eq!(crate::settings::defaults().unlock, expected);
    }

    #[test]
    fn messages_name_their_action() {
        assert_eq!(pressed(WPARAM(0)), Some(ShortcutAction::ALL[0]));
        assert_eq!(pressed(WPARAM(9)), None);
    }
}
