//! Mode terang atau gelap dan warna aksen pilihan pengguna.

use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor};
use objc2_foundation::NSArray;

use crate::utils::drawing::rgb;
use notch_tail_core::utils::palette::Theme;

/// Tema untuk isi yang digambar sendiri di jendela berpenampilan `appearance`.
pub fn read(appearance: &NSAppearance) -> Theme {
    // SAFETY: konstanta AppKit.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let name = appearance.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]));
    Theme {
        dark: name.is_some_and(|name| *name == *dark),
        accent: rgb(&NSColor::controlAccentColor()),
    }
}
