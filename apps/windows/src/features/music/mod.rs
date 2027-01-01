//! Lagu di Windows: dibaca dari sesi media milik Windows, dan ditampilkan di notch.

pub mod artwork;
pub mod sources;
pub mod view;
pub mod visualizer;

pub use notch_tail_core::features::music::*;

use crate::settings::Source;
use sources::now_playing::NowPlaying;

pub struct Windows;

impl Platform for Windows {
    /// Semua pemutar terbaca lewat sesi media, jadi pilihan sumbernya tidak dipakai.
    fn player(&self, _source: Source) -> Box<dyn Player> {
        Box::new(NowPlaying::new())
    }
}
