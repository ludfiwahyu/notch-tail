//! Lirik di macOS: menampilkan, mengedit, dan menu klik kanannya.

pub mod editor;
pub mod overlay;
pub mod view;

pub use notch_tail_core::features::lyrics::*;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSMenu;

use crate::components::menu::context_menu;
use crate::settings::{Settings, Toggle};

/// Menu klik kanan di notch dan di lirik yang melayang.
pub fn menu(mtm: MainThreadMarker, settings: &Settings) -> Retained<NSMenu> {
    let text = settings.language.strings();
    let move_lyrics = text.move_lyrics[usize::from(settings.overlay)];
    context_menu(
        mtm,
        &[
            (text.edit_lyrics, sel!(editLyrics:), 0),
            (text.refetch_lyrics, sel!(refetchLyrics:), 0),
            (move_lyrics, sel!(toggleSetting:), Toggle::Overlay as isize),
            (text.settings, sel!(openSettings:), 0),
        ],
    )
}
