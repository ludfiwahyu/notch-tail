//! Komponen UI yang dipakai beberapa fitur. Isi dan kelakuan popup ada di `core`.

pub mod brush;
pub mod button;
pub mod card;
pub mod frame;
pub mod marquee;
pub mod panel;
pub mod popup;
pub mod scrubber;
pub mod text_box;

use notch_tail_core::components::Key;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Tombol keyboard yang dipakai komponen dari `core`.
pub fn key(key: VIRTUAL_KEY, shift: bool) -> Option<Key> {
    Some(match key {
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_TAB if shift => Key::Previous,
        VK_TAB => Key::Next,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_ESCAPE => Key::Escape,
        _ => return None,
    })
}
