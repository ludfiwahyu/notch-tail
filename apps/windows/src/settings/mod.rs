//! Pengaturan di Windows: letak filenya, bawaannya, dan yang belum ada di sini.

pub mod window;

pub use notch_tail_core::settings::*;

use std::env;
use std::path::PathBuf;

use page::{Platform, Section};

const FOLDER: &str = "notch-tail";

pub static PLATFORM: Platform = Platform {
    no_sections: &[
        Section::Hud,
        Section::Battery,
        Section::Shelf,
        Section::Calendar,
        Section::Mirror,
    ],
    no_toggles: &[
        Toggle::MenuIcon,
        Toggle::AllDisplays,
        Toggle::SwitchDisplay,
        Toggle::HideInRecordings,
        // Aplikasi tidak bisa tampil di layar kunci Windows.
        Toggle::LockScreen,
        // Windows tidak punya API untuk menggetarkan trackpad.
        Toggle::Haptics,
        Toggle::RememberTab,
        Toggle::Gestures,
        Toggle::CloseGesture,
        Toggle::AlwaysTabs,
        Toggle::Gear,
        Toggle::Face,
        Toggle::Peek,
        Toggle::Overlay,
    ],
    no_choices: &[
        // Tidak ada layar Windows yang bernotch, dan tidak ada menu bar.
        Choice::NotchHeight,
        Choice::PlainHeight,
        Choice::PeekStyle,
    ],
    no_numbers: &[
        Number::CustomHeight,
        Number::CustomPlainHeight,
        Number::GestureDistance,
    ],
    // Keduanya terbaca lewat sesi media Windows, seperti pemutar lain.
    no_sources: &[Source::Spotify, Source::AppleMusic],
    no_controls: &[Control::Volume, Control::Favorite],
    // Windows tidak punya penerjemah yang bekerja tanpa internet.
    translates: false,
    shortcuts: false,
    modifiers: ["Ctrl+", "Alt+", "Shift+", "Win+"],
};

/// Bawaan di Windows, yang sebagian berbeda dari platform lain.
pub fn defaults() -> Settings {
    Settings {
        source: Source::NowPlaying,
        // Notch tidak menutupi permainan dan film.
        fullscreen: Fullscreen::Always,
        plain_height: Height::Custom,
        ..Settings::default()
    }
}

pub fn load() -> Settings {
    Settings {
        // Tersimpan di file dari versi lama, padahal tidak ada penerjemahnya.
        meaning: Meaning::Off,
        ..Settings::load(&path(), &defaults())
    }
}

/// `%APPDATA%\notch-tail\settings.toml`.
pub fn path() -> PathBuf {
    folder("APPDATA").join("settings.toml")
}

/// `%LOCALAPPDATA%\notch-tail\cache`.
pub fn cache_dir() -> PathBuf {
    folder("LOCALAPPDATA").join("cache")
}

fn folder(variable: &str) -> PathBuf {
    let parent = env::var_os(variable).map_or_else(env::temp_dir, PathBuf::from);
    parent.join(FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_cache_are_in_different_folders() {
        assert!(path().ends_with(r"notch-tail\settings.toml"));
        assert!(cache_dir().ends_with(r"notch-tail\cache"));
    }

    /// Yang tidak tampil di pengaturan tidak bisa dimatikan pengguna.
    #[test]
    fn what_is_missing_is_off() {
        let mut settings = defaults();
        for toggle in PLATFORM.no_toggles {
            let harmless = matches!(
                toggle,
                // Tidak ada yang membacanya di Windows.
                Toggle::MenuIcon
                    | Toggle::SwitchDisplay
                    | Toggle::Haptics
                    | Toggle::Gestures
                    | Toggle::CloseGesture
                    | Toggle::AlwaysTabs
                    | Toggle::Gear
            );
            assert!(harmless || !*toggle.of(&mut settings), "{toggle:?}");
        }
        assert!(!PLATFORM.no_sources.contains(&settings.source));
        for control in settings.controls {
            assert!(!PLATFORM.no_controls.contains(&control), "{control:?}");
        }
    }
}
