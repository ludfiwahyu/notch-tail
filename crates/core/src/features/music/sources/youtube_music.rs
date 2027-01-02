//! YouTube Music desktop (th-ch/youtube-music) lewat server API lokalnya.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::features::music::{Command, Error, Playback, Player, Repeat, Track, track_id};

const SERVER: &str = "http://localhost:26538";
/// Nama yang tampil di dialog izin milik aplikasinya.
const CLIENT: &str = "notch-tail";
const TIMEOUT: Duration = Duration::from_secs(1);
/// Waktu bagi pengguna untuk menjawab dialog izin.
const PERMISSION_TIMEOUT: Duration = Duration::from_secs(60);
/// Setelah gagal, izinnya tidak langsung diminta lagi.
const RETRY: Duration = Duration::from_secs(10);
/// Suka dan mode ulang dibaca lebih jarang daripada posisinya.
const EXTRAS_INTERVAL: Duration = Duration::from_secs(1);
/// Posisi dari server hanya detiknya, jadi interpolasi boleh sedikit melewatinya.
const TOLERANCE_MS: i64 = 300;

pub struct YoutubeMusic {
    /// ID aplikasinya di platform ini.
    app: &'static str,
    is_running: fn() -> bool,
    token: RefCell<Option<String>>,
    failed_at: Cell<Option<Instant>>,
    extras: Cell<Extras>,
    extras_read_at: Cell<Option<Instant>>,
}

#[derive(Clone, Copy, Default)]
struct Extras {
    favorite: Option<bool>,
    shuffling: bool,
    repeat: Repeat,
    volume: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Song {
    is_paused: bool,
    title: String,
    artist: String,
    album: Option<String>,
    elapsed_seconds: f64,
    song_duration: f64,
    image_src: Option<String>,
}

impl Default for Song {
    fn default() -> Self {
        Self {
            is_paused: true,
            title: String::new(),
            artist: String::new(),
            album: None,
            elapsed_seconds: 0.0,
            song_duration: 0.0,
            image_src: None,
        }
    }
}

impl YoutubeMusic {
    pub fn new(app: &'static str, is_running: fn() -> bool) -> Self {
        Self {
            app,
            is_running,
            token: RefCell::default(),
            failed_at: Cell::default(),
            extras: Cell::default(),
            extras_read_at: Cell::default(),
        }
    }

    fn extras(&self) -> Extras {
        let read_at = self.extras_read_at.get();
        if read_at.is_some_and(|at| at.elapsed() < EXTRAS_INTERVAL) {
            return self.extras.get();
        }
        self.extras_read_at.set(Some(Instant::now()));
        // Versi lama aplikasinya tidak punya semuanya.
        let value = |path, key: &str| {
            let answer = self.get::<Value>(path).ok().flatten();
            answer.and_then(|answer| answer.get(key).cloned())
        };
        let mode = value("repeat-mode", "mode");
        let extras = Extras {
            favorite: value("like-state", "state").map(|state| state == "LIKE"),
            shuffling: value("shuffle", "state") == Some(Value::Bool(true)),
            repeat: match mode.as_ref().and_then(Value::as_str) {
                Some("ALL") => Repeat::All,
                Some("ONE") => Repeat::One,
                _ => Repeat::Off,
            },
            volume: value("volume", "state")
                .and_then(|volume| volume.as_f64())
                .map(|volume| volume as i64),
        };
        self.extras.set(extras);
        extras
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, Error> {
        let token = self.token()?;
        let request = agent(TIMEOUT)
            .get(format!("{SERVER}/api/v1/{path}"))
            .header("Authorization", format!("Bearer {token}"));
        let mut response = request.call().map_err(|error| self.failed(&error))?;
        if response.status().as_u16() == 204 {
            return Ok(None);
        }
        let result = response.body_mut().read_json();
        result.map(Some).map_err(|error| self.failed(&error))
    }

    fn post(&self, path: &str, body: Option<Value>) -> Result<(), Error> {
        let token = self.token()?;
        let request = agent(TIMEOUT)
            .post(format!("{SERVER}/api/v1/{path}"))
            .header("Authorization", format!("Bearer {token}"));
        let result = match body {
            Some(body) => request.send_json(body),
            None => request.send_empty(),
        };
        result.map(drop).map_err(|error| self.failed(&error))
    }

    /// Token disimpan selama aplikasinya terbuka. Meminta token memunculkan dialog izin di sana.
    fn token(&self) -> Result<String, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Answer {
            access_token: String,
        }

        if let Some(token) = &*self.token.borrow() {
            return Ok(token.clone());
        }
        if self.failed_at.get().is_some_and(|at| at.elapsed() < RETRY) {
            return Err(Error::NotPermitted);
        }
        let answer = agent(PERMISSION_TIMEOUT)
            .post(format!("{SERVER}/auth/{CLIENT}"))
            .send_empty()
            .and_then(|mut response| response.body_mut().read_json::<Answer>());
        match answer {
            Ok(Answer { access_token }) => {
                self.failed_at.take();
                self.token.replace(Some(access_token.clone()));
                Ok(access_token)
            }
            Err(error) => {
                eprintln!("YouTube Music tidak memberi izin: {error}");
                self.failed_at.set(Some(Instant::now()));
                Err(Error::NotPermitted)
            }
        }
    }

    fn failed(&self, error: &ureq::Error) -> Error {
        match error {
            ureq::Error::StatusCode(401 | 403) => {
                self.token.take();
                Error::NotPermitted
            }
            ureq::Error::StatusCode(status) => Error::Other((*status).into()),
            ureq::Error::Timeout(_) => Error::Timeout,
            _ => Error::Other(0),
        }
    }
}

impl Player for YoutubeMusic {
    fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
        if !(self.is_running)() {
            self.token.take();
            return Ok(None);
        }
        // Tanpa lagu, server menjawab 204 tanpa isi.
        let Some(song) = self.get::<Song>("song")? else {
            return Ok(None);
        };
        if song.title.is_empty() {
            return Ok(None);
        }
        let Extras {
            favorite,
            shuffling,
            repeat,
            volume,
        } = self.extras();
        let album = song.album.unwrap_or_default();
        let track = Track {
            id: track_id(&song.title, &song.artist, &album),
            name: song.title,
            artist: song.artist,
            album,
            duration_ms: (song.song_duration * 1000.0) as i64,
            artwork_url: song.image_src.unwrap_or_default(),
        };
        let playing = !song.is_paused;
        let old = previous.filter(|old| old.track.id == track.id && old.playing == playing);
        Ok(Some(Playback {
            app: self.app.into(),
            track,
            playing,
            shuffling,
            repeat,
            can_repeat_one: true,
            unavailable: Vec::new(),
            volume,
            favorite,
            artwork: None,
            read_ms: settle(old.map(Playback::position_ms), song.elapsed_seconds),
            read_at: Instant::now(),
        }))
    }

    fn send(&self, command: Command) -> Result<(), Error> {
        self.extras_read_at.take();
        match command {
            Command::PlayPause => self.post("toggle-play", None),
            Command::Next => self.post("next", None),
            Command::Previous => self.post("previous", None),
            Command::Seek(ms) => {
                self.post("seek-to", Some(json!({ "seconds": ms as f64 / 1000.0 })))
            }
            Command::Shuffle(_) => self.post("shuffle", None),
            Command::Repeat(repeat) => {
                // Server hanya bisa pindah ke mode berikutnya: mati, semua, satu.
                let order = [Repeat::Off, Repeat::All, Repeat::One];
                let place = |mode| order.iter().position(|known| *known == mode).unwrap_or(0);
                let steps = (place(repeat) + 3 - place(self.extras.get().repeat)) % 3;
                self.post("switch-repeat", Some(json!({ "iteration": steps })))
            }
            Command::Volume(volume) => self.post("volume", Some(json!({ "volume": volume }))),
            Command::Favorite(_) => self.post("like", None),
        }
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// Posisi yang dipakai setelah server melaporkan `elapsed` detik. `expected` adalah posisi dari
/// interpolasi, yang lebih teliti selama masih cocok.
fn settle(expected: Option<i64>, elapsed: f64) -> i64 {
    let actual = (elapsed * 1000.0) as i64;
    match expected {
        Some(expected) if (actual..actual + 1000 + TOLERANCE_MS).contains(&expected) => expected,
        _ => actual,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_seconds_do_not_make_the_position_jump() {
        assert_eq!(settle(None, 12.0), 12_000);
        assert_eq!(
            settle(Some(12_700), 12.0),
            12_700,
            "masih di detik yang sama"
        );
        assert_eq!(
            settle(Some(13_100), 12.0),
            13_100,
            "server sedikit terlambat"
        );
        assert_eq!(
            settle(Some(12_900), 13.0),
            13_000,
            "server sudah lebih dulu"
        );
        assert_eq!(settle(Some(12_700), 60.0), 60_000, "lagu di-seek");
        assert_eq!(settle(Some(60_000), 12.0), 12_000, "lagu diulang");
    }

    #[test]
    fn reads_the_song_from_the_server() {
        let song: Song = serde_json::from_str(
            r#"{"title": "Judul", "artist": "Artis", "views": 12, "isPaused": false,
                "elapsedSeconds": 12, "songDuration": 200, "imageSrc": "http://gambar",
                "album": null}"#,
        )
        .unwrap();
        assert_eq!((&*song.title, &*song.artist), ("Judul", "Artis"));
        assert!(!song.is_paused && song.album.is_none());
        assert_eq!((song.elapsed_seconds, song.song_duration), (12.0, 200.0));
    }
}
