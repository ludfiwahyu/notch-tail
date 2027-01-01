//! Warna yang dipilih pengguna di pengaturan Windows.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{PCWSTR, w};

use crate::settings::Color;

/// Aksen bawaan Windows.
const ACCENT: Color = Color(0, 120, 212);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub accent: Color,
}

impl Theme {
    pub fn read() -> Self {
        let light = number(
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
        );
        let accent = number(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor"));
        Self {
            dark: light == Some(0),
            accent: accent.map_or(ACCENT, color),
        }
    }
}

/// Dari alfa, biru, hijau, merah.
fn color(value: u32) -> Color {
    let [red, green, blue, _] = value.to_le_bytes();
    Color(red, green, blue)
}

/// Angka di registry milik pengguna, atau `None` bila tidak pernah diatur.
fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` dan `size` hidup selama ditulis, dan ukurannya ikut dikirim.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_stores_colors_from_blue_to_red() {
        assert_eq!(color(0xffd4_7800), ACCENT);
    }

    #[test]
    fn a_missing_value_is_not_zero() {
        assert_eq!(number(w!(r"Software\Notch Tail tidak ada"), w!("x")), None);
    }
}
