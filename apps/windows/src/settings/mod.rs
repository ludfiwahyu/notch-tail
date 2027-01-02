//! Pengaturan di Windows: letak filenya, bawaannya, dan yang belum ada di sini.

pub mod shortcuts;
pub mod window;

pub use notch_tail_core::settings::*;

use std::env;
use std::path::{Path, PathBuf};

use folders::Folders;
use page::{Platform, Section};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F10, VK_F11, VK_H, VK_I};

const FOLDER: &str = "notch-tail";

pub static PLATFORM: Platform = Platform {
    no_sections: &[Section::Calendar],
    no_toggles: &[
        // Aplikasi tidak bisa tampil di layar kunci Windows.
        Toggle::LockScreen,
        // Windows tidak punya API untuk menggetarkan trackpad.
        Toggle::Haptics,
    ],
    no_choices: &[
        // Tidak ada layar Windows yang bernotch, dan tidak ada menu bar.
        Choice::NotchHeight,
        Choice::PlainHeight,
    ],
    no_numbers: &[Number::CustomHeight],
    no_sources: &[],
    no_controls: &[],
    // Windows tidak punya penerjemah yang bekerja tanpa internet.
    translates: false,
    shortcuts: true,
    modifiers: ["Ctrl+", "Alt+", "Shift+", "Win+"],
};

/// Bawaan di Windows, yang sebagian berbeda dari platform lain.
pub fn defaults() -> Settings {
    Settings {
        source: Source::NowPlaying,
        // Notch tidak menutupi permainan dan film.
        fullscreen: Fullscreen::Always,
        // Bila dipilih tetap tampil, notch tidak menghalangi klik di dalam permainan.
        lock: Lock::Fullscreen,
        unlock: Chord {
            keys: vec![VK_F10.0, VK_F11.0],
            name: "F10+F11".into(),
        },
        plain_height: Height::Custom,
        // Ctrl+Alt+Shift+H dan Ctrl+Alt+Shift+I, yang hampir tidak pernah dipakai aplikasi lain.
        shortcuts: [(VK_H, "H"), (VK_I, "I")]
            .map(|(key, name)| Shortcut {
                key: Some(key.0),
                control: true,
                option: true,
                shift: true,
                name: name.into(),
                ..Shortcut::default()
            })
            .into(),
        ..Settings::default()
    }
}

pub fn load(path: &Path) -> Settings {
    Settings {
        // Tersimpan di file dari versi lama, padahal tidak ada penerjemahnya.
        meaning: Meaning::Off,
        ..Settings::load(path, &defaults())
    }
}

/// Folder di sebelah exe-nya untuk versi portable. Selain itu `%APPDATA%\notch-tail` dan
/// `%LOCALAPPDATA%\notch-tail\cache`.
pub fn folders() -> Folders {
    let exe = env::current_exe().unwrap_or_default();
    Folders::beside(&exe).unwrap_or_else(|| {
        let users_own = |variable| {
            let parent = env::var_os(variable).map_or_else(env::temp_dir, PathBuf::from);
            parent.join(FOLDER)
        };
        Folders::new(
            users_own("APPDATA"),
            users_own("LOCALAPPDATA").join("cache"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_cache_are_in_different_folders() {
        let folders = folders();
        assert!(folders.settings().ends_with(r"notch-tail\settings.toml"));
        assert!(folders.cache.ends_with(r"notch-tail\cache"));
    }

    #[test]
    fn default_shortcuts_are_written_like_in_a_menu() {
        let names: Vec<_> = defaults()
            .shortcuts
            .iter()
            .map(|shortcut| shortcut.describe(PLATFORM.modifiers))
            .collect();
        let expected = ["Ctrl+Alt+Shift+H", "Ctrl+Alt+Shift+I"];
        assert_eq!(names, expected.map(|name| Some(name.to_string())));
    }

    /// Yang tidak tampil di pengaturan tidak bisa dimatikan pengguna.
    #[test]
    fn what_is_missing_is_off() {
        let mut settings = defaults();
        for toggle in PLATFORM.no_toggles {
            // Tidak ada yang membacanya di Windows.
            let harmless = *toggle == Toggle::Haptics;
            assert!(harmless || !*toggle.of(&mut settings), "{toggle:?}");
        }
        assert!(!PLATFORM.no_sources.contains(&settings.source));
        for control in settings.controls {
            assert!(!PLATFORM.no_controls.contains(&control), "{control:?}");
        }
    }
}
