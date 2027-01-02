//! Pemutar musik di macOS: sumber lagunya, tampilan pemutar, dan visualizer.

pub mod artwork;
pub mod peek;
pub mod sources;
pub mod view;
pub mod visualizer;

pub use notch_tail_core::features::music::{
    Command, Error, Platform, Playback, Player, Repeat, Tab, Track, track_id,
};

use std::{env, process};

use notch_tail_core::features::music::sources::youtube::Youtube;
use notch_tail_core::features::music::sources::youtube_music::YoutubeMusic;
use objc2::rc::autoreleasepool;

use crate::features::music::artwork::Artwork;
use crate::features::music::sources::apple_event::App;
use crate::features::music::sources::apple_music::{self, AppleMusic};
use crate::features::music::sources::browser::Browsers;
use crate::features::music::sources::now_playing;
use crate::features::music::sources::spotify::{self, Spotify};
use crate::settings::Source;

const YOUTUBE_MUSIC: &str = "com.github.th-ch.youtube-music";

pub struct Mac;

impl Platform for Mac {
    fn player(&self, source: Source) -> Box<dyn Player> {
        match source {
            Source::Spotify => Box::new(Spotify),
            Source::AppleMusic => Box::new(AppleMusic),
            Source::Youtube => Box::new(Youtube::new(Browsers::watch())),
            Source::YoutubeMusic => Box::new(YoutubeMusic::new(YOUTUBE_MUSIC, || {
                App::running(YOUTUBE_MUSIC).is_some()
            })),
            Source::NowPlaying => Box::new(now_playing::Reader::start()),
        }
    }

    fn artwork(&self, url: &str) -> Result<Artwork, String> {
        if !url.starts_with(apple_music::ARTWORK) {
            return artwork::fetch(url).map_err(|error| error.to_string());
        }
        let data = apple_music::artwork().map_err(|error| format!("{error:?}"))?;
        Ok(Artwork {
            url: url.to_string(),
            data,
        })
    }

    /// package/helper/translate.swift. Di dalam bundle, program itu berada di folder yang sama
    /// dengan aplikasi.
    fn translator(&self, target: &str) -> Option<process::Command> {
        let program = env::current_exe().ok()?.with_file_name("translate");
        let mut helper = process::Command::new(program);
        helper.arg(target);
        Some(helper)
    }

    fn scoped(&self, work: &mut dyn FnMut()) {
        autoreleasepool(|_| work());
    }
}

/// Aplikasi milik sumber itu, bila hanya satu.
pub fn bundle_id(source: Source) -> Option<&'static str> {
    match source {
        Source::Spotify => Some(spotify::BUNDLE_ID),
        Source::AppleMusic => Some(apple_music::BUNDLE_ID),
        Source::YoutubeMusic => Some(YOUTUBE_MUSIC),
        Source::Youtube | Source::NowPlaying => None,
    }
}
