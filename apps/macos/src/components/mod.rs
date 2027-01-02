//! Komponen UI yang dipakai lebih dari satu fitur.

pub mod brush;
pub mod button;
pub mod container;
pub mod label;
pub mod marquee;
pub mod menu;
pub mod panel;
pub mod scrubber;
pub mod text_box;

use notch_tail_core::components::Key;
use objc2_app_kit::{NSEvent, NSEventModifierFlags};

/// Tombol keyboard yang dipakai komponen dari `core`.
pub fn key(event: &NSEvent) -> Option<Key> {
    let held = event.modifierFlags();
    let others = NSEventModifierFlags::Control
        | NSEventModifierFlags::Option
        | NSEventModifierFlags::Command;
    if held.intersects(others) {
        return None;
    }
    Some(match event.keyCode() {
        // Return, dan Enter di papan angka.
        36 | 76 => Key::Enter,
        48 if held.contains(NSEventModifierFlags::Shift) => Key::Previous,
        48 => Key::Next,
        49 => Key::Space,
        53 => Key::Escape,
        115 => Key::Home,
        119 => Key::End,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        _ => return None,
    })
}
