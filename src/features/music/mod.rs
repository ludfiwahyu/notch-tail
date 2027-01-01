//! Lagu yang sedang diputar dan perintah untuk pemutarnya, sama untuk semua sumber.

pub mod artwork;
pub mod peek;
pub mod sources;
pub mod sync;
pub mod view;
pub mod visualizer;

use std::sync::Arc;
use std::time::Instant;

use crate::features::music::artwork::Artwork;
use crate::features::music::sources::apple_music;
use crate::features::music::sources::now_playing;
use crate::features::music::sources::spotify;
use crate::features::music::sources::youtube_music;
use crate::features::music::sources::youtube_music::YoutubeMusic;
use crate::settings::Source;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
    /// Kosong bila lagunya tidak punya sampul.
    pub artwork_url: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug)]
pub struct Playback {
    /// Bundle ID aplikasi yang memutarnya.
    pub app: String,
    pub track: Track,
    pub playing: bool,
    pub shuffling: bool,
    pub repeat: Repeat,
    /// Volume pemutarnya, 0 sampai 100. `None` bila tidak bisa diatur.
    pub volume: Option<i64>,
    /// `None` bila sumbernya tidak punya daftar favorit.
    pub favorite: Option<bool>,
    /// Sampul dari sumber yang langsung memberikan isinya.
    pub artwork: Option<Arc<Artwork>>,
    /// Posisi saat `read_at`.
    pub read_ms: i64,
    pub read_at: Instant,
}

impl Playback {
    /// Posisi saat ini, diinterpolasi dari pembacaan terakhir.
    pub fn position_ms(&self) -> i64 {
        if self.playing {
            self.read_ms + self.read_at.elapsed().as_millis() as i64
        } else {
            self.read_ms
        }
    }

    /// Mode ulang setelah tombolnya ditekan. Spotify tidak bisa mengulang satu lagu lewat Apple
    /// Event.
    pub fn next_repeat(&self) -> Repeat {
        match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All if self.app != spotify::BUNDLE_ID => Repeat::One,
            _ => Repeat::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    /// Posisi tujuan dalam milidetik.
    Seek(i64),
    Shuffle(bool),
    Repeat(Repeat),
    /// 0 sampai 100.
    Volume(i64),
    Favorite(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    /// Pengguna menolak izinnya, atau belum menjawab.
    NotPermitted,
    Timeout,
    Other(i32),
}

/// Pemutar yang sedang diikuti.
pub enum Player {
    Spotify,
    AppleMusic,
    YoutubeMusic(YoutubeMusic),
    NowPlaying(now_playing::Reader),
}

impl Player {
    pub fn new(source: Source) -> Self {
        match source {
            Source::Spotify => Self::Spotify,
            Source::AppleMusic => Self::AppleMusic,
            Source::YoutubeMusic => Self::YoutubeMusic(YoutubeMusic::default()),
            Source::NowPlaying => Self::NowPlaying(now_playing::Reader::start()),
        }
    }

    pub fn source(&self) -> Source {
        match self {
            Self::Spotify => Source::Spotify,
            Self::AppleMusic => Source::AppleMusic,
            Self::YoutubeMusic(_) => Source::YoutubeMusic,
            Self::NowPlaying(_) => Source::NowPlaying,
        }
    }

    /// `None` berarti pemutarnya tertutup atau tidak ada lagu.
    pub fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
        match self {
            Self::Spotify => spotify::read(previous),
            Self::AppleMusic => apple_music::read(previous),
            Self::YoutubeMusic(player) => player.read(previous),
            Self::NowPlaying(reader) => Ok(reader.read()),
        }
    }

    pub fn send(&self, command: Command) -> Result<(), Error> {
        match self {
            Self::Spotify => spotify::send(command),
            Self::AppleMusic => apple_music::send(command),
            Self::YoutubeMusic(player) => player.send(command),
            Self::NowPlaying(reader) => reader.send(command),
        }
    }

    /// Statusnya perlu dibaca lagi: lagunya di-seek, di-pause, atau berganti. Dipanggil lebih
    /// sering daripada `read`.
    pub fn has_drifted(&self, playback: &Playback) -> bool {
        let far = |position: Result<i64, Error>| {
            position.is_ok_and(|actual| (actual - playback.position_ms()).abs() > MAX_DRIFT_MS)
        };
        match self {
            Self::Spotify => far(spotify::position_ms()),
            Self::AppleMusic => far(apple_music::position_ms()),
            // Keduanya murah dibaca seluruhnya.
            Self::YoutubeMusic(_) | Self::NowPlaying(_) => true,
        }
    }
}

const MAX_DRIFT_MS: i64 = 100;

/// Aplikasi milik sumber itu, bila hanya satu.
pub fn bundle_id(source: Source) -> Option<&'static str> {
    match source {
        Source::Spotify => Some(spotify::BUNDLE_ID),
        Source::AppleMusic => Some(apple_music::BUNDLE_ID),
        Source::YoutubeMusic => Some(youtube_music::BUNDLE_ID),
        Source::NowPlaying => None,
    }
}

/// Memuat sampul yang alamatnya dari `Track::artwork_url`.
pub fn fetch_artwork(url: &str) -> Result<Artwork, String> {
    if !url.starts_with(apple_music::ARTWORK) {
        return artwork::fetch(url).map_err(|error| error.to_string());
    }
    let data = apple_music::artwork().map_err(|error| format!("{error:?}"))?;
    Ok(Artwork {
        url: url.to_string(),
        data,
    })
}

/// ID lagu untuk sumber yang tidak memberikannya. Selalu sama untuk lagu yang sama, karena dipakai
/// sebagai nama file di cache.
pub fn track_id(name: &str, artist: &str, album: &str) -> String {
    // FNV-1a. Hash milik std tidak dijamin sama di versi Rust berikutnya.
    let bytes = [name, artist, album].map(str::as_bytes).join(&0);
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("song:{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ids_depend_on_every_part() {
        let id = track_id("a", "b", "c");
        assert_eq!(id, track_id("a", "b", "c"));
        assert_ne!(id, track_id("ab", "", "c"));
        assert_ne!(id, track_id("a", "b", "d"));
    }
}
