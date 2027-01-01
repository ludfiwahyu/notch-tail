//! Lagu yang sedang diputar dan perintah untuk pemutarnya, sama untuk semua sumber dan platform.

pub mod artwork;
pub mod sources;
pub mod sync;

use std::process;
use std::sync::Arc;
use std::time::Instant;

use crate::features::music::artwork::Artwork;
use crate::settings::{Control, Source, YoutubeTab};

const MAX_DRIFT_MS: i64 = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    /// 0 bila tidak diketahui, misalnya untuk siaran langsung.
    pub duration_ms: i64,
    /// Kosong bila lagunya tidak punya sampul.
    pub artwork_url: String,
}

/// Tab browser yang sedang membuka YouTube.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    /// Tetap sama selama tabnya terbuka.
    pub id: String,
    /// Judul videonya. Kosong di halaman depan YouTube.
    pub title: String,
}

impl Tab {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
        }
    }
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
    /// ID aplikasi yang memutarnya, menurut platformnya.
    pub app: String,
    pub track: Track,
    pub playing: bool,
    pub shuffling: bool,
    pub repeat: Repeat,
    /// Pemutarnya bisa mengulang satu lagu, tidak hanya seluruh daftarnya.
    pub can_repeat_one: bool,
    /// Tombol yang sedang tidak didukung pemutarnya, selain volume dan favorit.
    pub unavailable: Vec<Control>,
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

    /// Apakah menekan tombol itu ada gunanya.
    pub fn supports(&self, control: Control) -> bool {
        match control {
            Control::Empty => false,
            Control::Volume => self.volume.is_some(),
            Control::Favorite => self.favorite.is_some(),
            _ => !self.unavailable.contains(&control),
        }
    }

    /// Mode ulang setelah tombolnya ditekan.
    pub fn next_repeat(&self) -> Repeat {
        match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All if self.can_repeat_one => Repeat::One,
            _ => Repeat::Off,
        }
    }

    /// Posisi asli dari pemutarnya tidak lagi cocok dengan interpolasi.
    pub fn is_far_from(&self, position: Result<i64, Error>) -> bool {
        position.is_ok_and(|actual| (actual - self.position_ms()).abs() > MAX_DRIFT_MS)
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

/// Pemutar yang sedang diikuti. Hanya dipakai di thread yang membuatnya.
pub trait Player {
    /// `None` berarti pemutarnya tertutup atau tidak ada lagu.
    fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error>;

    fn send(&self, command: Command) -> Result<(), Error>;

    /// Statusnya perlu dibaca lagi: lagunya di-seek, di-pause, atau berganti. Dipanggil lebih
    /// sering daripada `read`. Bawaannya untuk pemutar yang murah dibaca seluruhnya.
    fn has_drifted(&self, _playback: &Playback) -> bool {
        true
    }

    /// Memilih tab YouTube yang diikuti. Hanya ada artinya untuk sumber yang membaca browser.
    fn follow(&self, _tab: &YoutubeTab) {}

    /// Tab YouTube yang terbuka saat `read` yang terakhir.
    fn tabs(&self) -> Vec<Tab> {
        Vec::new()
    }
}

/// Yang berbeda di setiap platform.
pub trait Platform: Send + Sync + 'static {
    fn player(&self, source: Source) -> Box<dyn Player>;

    /// Memuat sampul yang alamatnya dari `Track::artwork_url`.
    fn artwork(&self, url: &str) -> Result<Artwork, String> {
        artwork::fetch(url).map_err(|error| error.to_string())
    }

    /// Program yang menerjemahkan setiap baris masukannya ke bahasa `target`. `None` bila belum
    /// ada di platform ini.
    fn translator(&self, _target: &str) -> Option<process::Command> {
        None
    }

    /// Membungkus satu putaran thread background.
    fn scoped(&self, work: &mut dyn FnMut()) {
        work();
    }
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

    fn playback(repeat: Repeat, can_repeat_one: bool) -> Playback {
        Playback {
            app: String::new(),
            track: Track {
                id: String::new(),
                name: String::new(),
                artist: String::new(),
                album: String::new(),
                duration_ms: 0,
                artwork_url: String::new(),
            },
            playing: false,
            shuffling: false,
            repeat,
            can_repeat_one,
            unavailable: Vec::new(),
            volume: None,
            favorite: None,
            artwork: None,
            read_ms: 10_000,
            read_at: Instant::now(),
        }
    }

    #[test]
    fn repeat_skips_one_when_the_player_cannot() {
        let next = |repeat, can| playback(repeat, can).next_repeat();
        assert_eq!(next(Repeat::Off, true), Repeat::All);
        assert_eq!(next(Repeat::All, true), Repeat::One);
        assert_eq!(next(Repeat::All, false), Repeat::Off);
        assert_eq!(next(Repeat::One, true), Repeat::Off);
    }

    #[test]
    fn buttons_the_player_lacks_are_not_supported() {
        let mut playback = playback(Repeat::Off, false);
        assert!(playback.supports(Control::Shuffle));
        assert!(!playback.supports(Control::Volume));
        assert!(!playback.supports(Control::Favorite));
        playback.unavailable.push(Control::Shuffle);
        playback.volume = Some(50);
        assert!(!playback.supports(Control::Shuffle));
        assert!(playback.supports(Control::Volume));
    }

    #[test]
    fn small_differences_are_not_a_seek() {
        let playback = playback(Repeat::Off, false);
        assert!(!playback.is_far_from(Ok(10_050)));
        assert!(playback.is_far_from(Ok(10_500)));
        assert!(!playback.is_far_from(Err(Error::Timeout)));
    }

    #[test]
    fn track_ids_depend_on_every_part() {
        let id = track_id("a", "b", "c");
        assert_eq!(id, track_id("a", "b", "c"));
        assert_ne!(id, track_id("ab", "", "c"));
        assert_ne!(id, track_id("a", "b", "d"));
    }
}
