//! Pengaturan khusus Windows, di file yang sama dengan pengaturan semua platform.

pub mod window;

pub use notch_tail_core::settings::*;

use std::env;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

const FOLDER: &str = "notch-tail";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub common: notch_tail_core::settings::Settings,
    /// Nama layar tempat notch tampil, misalnya `\\.\DISPLAY2`. `None` berarti layar utama.
    pub display: Option<String>,
    /// Notch menghilang selama ada aplikasi yang memenuhi layarnya.
    pub hide_in_fullscreen: bool,
    /// Baris berikutnya yang ikut tampil di bawah notch yang tertutup. Menggantikan `closed_next`, yang
    /// hanya bisa menampilkan satu baris.
    pub closed_next_lines: usize,
    /// Nama font lirik. `None` berarti font bawaan Windows.
    pub font: Option<String>,
    pub weight: Weight,
}

/// Keadaan notch yang memperlihatkan hasil sebuah pengaturan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preview {
    Open,
    Closed,
}

/// Tebal huruf lirik.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Light,
    /// Huruf Mandarin yang tebal goresannya saling menempel di layar biasa.
    #[default]
    Regular,
    Bold,
}

impl Weight {
    pub const ALL: [Self; 3] = [Self::Light, Self::Regular, Self::Bold];
}

/// Huruf untuk menulis lirik.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typeface {
    /// `None` berarti font bawaan Windows.
    pub family: Option<String>,
    pub weight: Weight,
}

impl Settings {
    /// Nilai yang diedit langsung di file harus tetap muat di jendela notch.
    pub fn clamp(&mut self) {
        self.common.clamp();
        self.closed_next_lines = self.closed_next_lines.min(MAX_NEXT_LINES);
    }

    /// Huruf untuk lirik, dan huruf untuk pinyin-nya. Banyak font Mandarin menulis nada pinyin selebar
    /// satu huruf Han, jadi pinyin selalu memakai font bawaan Windows.
    pub fn typefaces(&self) -> [Typeface; 2] {
        [self.font.clone(), None].map(|family| Typeface {
            family,
            weight: self.weight,
        })
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            common: notch_tail_core::settings::Settings::default(),
            display: None,
            hide_in_fullscreen: true,
            closed_next_lines: 1,
            font: None,
            weight: Weight::default(),
        }
    }
}

impl Deref for Settings {
    type Target = notch_tail_core::settings::Settings;

    fn deref(&self) -> &Self::Target {
        &self.common
    }
}

impl DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.common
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
    use std::fs;

    #[test]
    fn windows_settings_survive_a_round_trip() {
        let mut settings = Settings {
            display: Some(r"\\.\DISPLAY2".to_string()),
            hide_in_fullscreen: false,
            ..Settings::default()
        };
        settings.offset_ms = -300;
        settings.language = Language::English;
        let name = format!("notch-tail-windows-{}.toml", std::process::id());
        let path = env::temp_dir().join(name);
        save(&settings, &path);
        assert_eq!(load::<Settings>(&path), settings);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn settings_and_cache_are_in_different_folders() {
        assert!(path().ends_with(r"notch-tail\settings.toml"));
        assert!(cache_dir().ends_with(r"notch-tail\cache"));
    }
}
