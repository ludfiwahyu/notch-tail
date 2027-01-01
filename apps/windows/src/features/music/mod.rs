//! Lagu di Windows: dibaca dari sesi media milik Windows, dan ditampilkan di notch.

pub mod artwork;
pub mod peek;
pub mod sources;
pub mod view;
pub mod visualizer;

pub use notch_tail_core::features::music::*;

use notch_tail_core::features::music::sources::youtube::Youtube;
use notch_tail_core::features::music::sources::youtube_music::YoutubeMusic;

use crate::settings::Source;
use crate::utils::apps;
use sources::browser::Browsers;
use sources::now_playing::NowPlaying;

/// ID dan nama program YouTube Music desktop (th-ch/youtube-music).
const YOUTUBE_MUSIC: &str = "com.github.th-ch.youtube-music";
const YOUTUBE_MUSIC_PROGRAM: &str = "YouTube Music.exe";

pub struct Windows;

impl Platform for Windows {
    fn player(&self, source: Source) -> Box<dyn Player> {
        match source {
            // Keduanya juga mengisi sesi media Windows.
            Source::Spotify => Box::new(NowPlaying::new(|app| apps::names(app, "Spotify"))),
            Source::AppleMusic => Box::new(NowPlaying::new(|app| apps::names(app, "AppleMusic"))),
            Source::Youtube => Box::new(Youtube::new(Browsers::watch())),
            Source::YoutubeMusic => Box::new(YoutubeMusic::new(YOUTUBE_MUSIC, || {
                apps::is_running(YOUTUBE_MUSIC_PROGRAM)
            })),
            Source::NowPlaying => Box::new(NowPlaying::new(|_| true)),
        }
    }
}
