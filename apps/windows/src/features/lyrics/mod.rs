//! Lirik di Windows: menampilkan baris yang sedang dinyanyikan.

pub mod view;

pub use notch_tail_core::features::lyrics::*;

use crate::settings::{Meaning, Settings};

/// Lirik contoh. Di Windows belum ada yang menerjemahkan lirik, jadi artinya tidak dicontohkan.
pub fn sample(settings: &Settings, next_lines: usize) -> Content {
    let settings = notch_tail_core::settings::Settings {
        meaning: Meaning::Off,
        ..settings.common.clone()
    };
    notch_tail_core::features::lyrics::sample(&settings, next_lines)
}
