//! Pengaturan di macOS: bawaannya yang berbeda dari platform lain, dan warnanya untuk AppKit.

pub mod shortcuts;
pub mod window;

pub use notch_tail_core::settings::*;

use std::env;

use objc2::rc::Retained;
use objc2_app_kit::NSColor;

use folders::Folders;
use page::Platform;

/// Semua fitur ada di macOS.
pub static PLATFORM: Platform = Platform::COMPLETE;

/// Bawaan di macOS, yang sebagian berbeda dari platform lain.
pub fn defaults() -> Settings {
    Settings {
        // Di layar Retina, huruf Mandarin yang tebal tetap jelas.
        weight: Weight::Bold,
        // Shift+Command+H dan Shift+Command+I. Kode tombolnya milik macOS.
        shortcuts: [(4, "H"), (34, "I")]
            .map(|(key, name)| Shortcut {
                key: Some(key),
                command: true,
                shift: true,
                name: name.into(),
                ..Shortcut::default()
            })
            .into(),
        share_service: "AirDrop".into(),
        // Control dan Option di sisi kiri. F11 dan F12 sudah dipakai macOS.
        unlock: Chord {
            keys: vec![59, 58],
            name: "⌃⌥".into(),
        },
        ..Settings::default()
    }
}

/// `~/Library/Application Support/notch-tail` dan `~/Library/Caches/notch-tail`.
pub fn folders() -> Folders {
    let library = env::home_dir()
        .expect("folder home pengguna")
        .join("Library");
    let config = library.join("Application Support/notch-tail");
    Folders::new(config, library.join("Caches/notch-tail"))
}

/// Warna aksen pilihan pengguna, atau milik macOS.
pub fn accent_color(settings: &Settings) -> Retained<NSColor> {
    let accent = settings.accent;
    accent.map_or_else(NSColor::controlAccentColor, |color| color.with_alpha(1.0))
}

pub trait WithAlpha {
    fn with_alpha(self, alpha: f64) -> Retained<NSColor>;
}

impl WithAlpha for Color {
    fn with_alpha(self, alpha: f64) -> Retained<NSColor> {
        let [red, green, blue] = [self.0, self.1, self.2].map(|value| f64::from(value) / 255.0);
        NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_cache_are_in_different_folders() {
        let folders = folders();
        let settings = "Library/Application Support/notch-tail/settings.toml";
        assert!(folders.settings().ends_with(settings));
        assert!(folders.cache.ends_with("Library/Caches/notch-tail"));
    }

    #[test]
    fn default_shortcuts_are_written_like_in_a_menu() {
        let names: Vec<_> = defaults()
            .shortcuts
            .iter()
            .map(|shortcut| shortcut.describe(PLATFORM.modifiers))
            .collect();
        assert_eq!(names, [Some("⇧⌘H".to_string()), Some("⇧⌘I".to_string())]);
    }
}
