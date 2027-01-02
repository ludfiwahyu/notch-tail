//! Lagu dari aplikasi mana pun, lewat MediaRemote milik macOS.
//!
//! Sejak macOS 15.4 informasi lagunya hanya diberikan kepada program bawaan Apple. Karena itu
//! package/helper/now_playing.swift dimuat oleh perl, yang menuliskannya sebagai satu baris JSON setiap
//! kali berubah.

use std::cell::Cell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command as Process, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, io, thread};

use objc2::AllocAnyThread;
use objc2_foundation::{NSData, NSDataBase64DecodingOptions, NSString};
use serde::Deserialize;

use crate::features::music::artwork::Artwork;
use crate::features::music::sources::apple_music;
use crate::features::music::sources::spotify;
use crate::features::music::{Command, Error, Playback, Player, Repeat, Track, track_id};
use crate::utils::private;

const MEDIA_REMOTE: &std::ffi::CStr =
    c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
const PERL: &str = "/usr/bin/perl";
const LOAD: &str = r#"
use DynaLoader;
my $library = DynaLoader::dl_load_file($ARGV[0], 0) or die DynaLoader::dl_error();
my $symbol = DynaLoader::dl_find_symbol($library, "notch_tail_stream") or die DynaLoader::dl_error();
DynaLoader::dl_install_xsub("main::stream", $symbol);
stream();
"#;
/// MediaRemote tidak memberi tahu volumenya, jadi mulai dari tengah.
const UNKNOWN_VOLUME: i64 = 50;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Info {
    app: String,
    title: String,
    artist: String,
    album: String,
    /// Dalam detik.
    duration: f64,
    elapsed: f64,
    /// Detik sejak 1970 saat `elapsed` diukur.
    timestamp: f64,
    rate: f64,
    playing: bool,
    shuffle: i64,
    repeat: i64,
    /// Base64. `null` berarti sampulnya tidak berubah.
    artwork: Option<String>,
}

#[derive(Default)]
struct Latest {
    info: Info,
    artwork: Option<Arc<Artwork>>,
}

/// Programnya berhenti saat dilepas.
pub struct Reader {
    process: Option<Child>,
    latest: Arc<Mutex<Latest>>,
    volume: Cell<i64>,
}

impl Reader {
    pub fn start() -> Self {
        let latest = Arc::new(Mutex::new(Latest::default()));
        let process = spawn(&latest)
            .inspect_err(|error| eprintln!("Now Playing tidak bisa dibaca: {error}"))
            .ok();
        Self {
            process,
            latest,
            volume: Cell::new(UNKNOWN_VOLUME),
        }
    }

    /// Yang terakhir dilaporkan. Hanya dibaca dari memori.
    pub fn latest(&self) -> Option<Playback> {
        let latest = self.latest.lock().unwrap();
        let mut playback = latest.info.playback(now())?;
        if let Some(artwork) = &latest.artwork {
            playback.track.artwork_url.clone_from(&artwork.url);
            playback.artwork = Some(Arc::clone(artwork));
        }
        playback.volume = sends_volume(&playback.app).map(|_| self.volume.get());
        Some(playback)
    }
}

impl Player for Reader {
    fn read(&self, _previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
        Ok(self.latest())
    }

    fn send(&self, command: Command) -> Result<(), Error> {
        let done = match command {
            Command::PlayPause => send_command(2),
            Command::Next => send_command(4),
            Command::Previous => send_command(5),
            // SAFETY: signature-nya sama dengan yang ada di MediaRemote.
            Command::Seek(ms) => unsafe {
                private::function::<unsafe extern "C" fn(f64)>(
                    MEDIA_REMOTE,
                    c"MRMediaRemoteSetElapsedTime",
                )
                .map(|set| set(ms as f64 / 1000.0))
            },
            Command::Shuffle(on) => {
                set_mode(c"MRMediaRemoteSetShuffleMode", if on { 3 } else { 1 })
            }
            Command::Repeat(repeat) => set_mode(
                c"MRMediaRemoteSetRepeatMode",
                match repeat {
                    Repeat::Off => 1,
                    Repeat::One => 2,
                    Repeat::All => 3,
                },
            ),
            Command::Volume(percent) => {
                self.volume.set(percent);
                let app = self.latest.lock().unwrap().info.app.clone();
                return sends_volume(&app).map_or(Ok(()), |send| send(command));
            }
            Command::Favorite(_) => Some(()),
        };
        done.ok_or(Error::Other(0))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(process) = &mut self.process {
            // Gagal hanya bila programnya sudah berhenti.
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}

impl Info {
    /// `now` adalah detik sejak 1970.
    fn playback(&self, now: f64) -> Option<Playback> {
        if self.title.is_empty() {
            return None;
        }
        let duration_ms = (self.duration * 1000.0) as i64;
        let mut position = self.elapsed;
        if self.playing && self.timestamp > 0.0 {
            let rate = if self.rate > 0.0 { self.rate } else { 1.0 };
            position += (now - self.timestamp).max(0.0) * rate;
        }
        let mut read_ms = (position * 1000.0) as i64;
        if duration_ms > 0 {
            read_ms = read_ms.min(duration_ms);
        }
        Some(Playback {
            app: self.app.clone(),
            track: Track {
                id: track_id(&self.title, &self.artist, &self.album),
                name: self.title.clone(),
                artist: self.artist.clone(),
                album: self.album.clone(),
                duration_ms,
                artwork_url: String::new(),
            },
            playing: self.playing,
            shuffling: self.shuffle > 1,
            repeat: match self.repeat {
                2 => Repeat::One,
                3 => Repeat::All,
                _ => Repeat::Off,
            },
            // Sama seperti di spotify.rs.
            can_repeat_one: self.app != spotify::BUNDLE_ID,
            unavailable: Vec::new(),
            volume: None,
            favorite: None,
            artwork: None,
            read_ms,
            read_at: Instant::now(),
        })
    }
}

fn spawn(latest: &Arc<Mutex<Latest>>) -> io::Result<Child> {
    // Di dalam bundle, pustakanya berada di folder yang sama dengan aplikasi.
    let library = env::current_exe()?.with_file_name("libnow_playing.dylib");
    if !library.exists() {
        return Err(io::Error::other(format!("{} tidak ada", library.display())));
    }
    // Program itu berhenti sendiri begitu stdin-nya tertutup, jadi tidak tertinggal bila aplikasi
    // ini berhenti mendadak.
    let mut process = Process::new(PERL)
        .args(["-e", LOAD])
        .arg(library)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let output = process.stdout.take().expect("stdout baru saja dipasang");
    let latest = Arc::clone(latest);
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            match serde_json::from_str::<Info>(&line) {
                Ok(info) => latest.lock().unwrap().update(info),
                Err(error) => eprintln!("Now Playing tidak terbaca: {error}"),
            }
        }
        *latest.lock().unwrap() = Latest::default();
    });
    Ok(process)
}

impl Latest {
    fn update(&mut self, mut info: Info) {
        if let Some(artwork) = info.artwork.take() {
            self.artwork = decode(&artwork).map(|data| {
                let id = track_id(&info.title, &info.album, &data.len().to_string());
                Arc::new(Artwork {
                    url: format!("now-playing:{id}"),
                    data,
                })
            });
        }
        self.info = info;
    }
}

/// `None` bila kosong atau bukan base64.
fn decode(base64: &str) -> Option<Vec<u8>> {
    let data = NSData::initWithBase64EncodedString_options(
        NSData::alloc(),
        &NSString::from_str(base64),
        NSDataBase64DecodingOptions::empty(),
    )?;
    (!data.is_empty()).then(|| data.to_vec())
}

fn send_command(id: i32) -> Option<()> {
    // SAFETY: signature `Boolean MRMediaRemoteSendCommand(int, id)`.
    unsafe {
        let send = private::function::<unsafe extern "C" fn(i32, *const u8) -> u8>(
            MEDIA_REMOTE,
            c"MRMediaRemoteSendCommand",
        )?;
        send(id, std::ptr::null());
    }
    Some(())
}

fn set_mode(name: &std::ffi::CStr, mode: i32) -> Option<()> {
    // SAFETY: kedua fungsi yang dipakai di sini menerima satu int.
    unsafe {
        private::function::<unsafe extern "C" fn(i32)>(MEDIA_REMOTE, name).map(|set| set(mode))
    }
}

/// Volume dikirim langsung ke aplikasinya, bila aplikasinya dikenal.
fn sends_volume(app: &str) -> Option<fn(Command) -> Result<(), Error>> {
    match app {
        spotify::BUNDLE_ID => Some(spotify::send),
        apple_music::BUNDLE_ID => Some(apple_music::send),
        _ => None,
    }
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(playing: bool) -> Info {
        Info {
            title: "Judul".into(),
            duration: 200.0,
            elapsed: 10.0,
            timestamp: 1_000.0,
            rate: 1.0,
            playing,
            ..Info::default()
        }
    }

    #[test]
    fn position_continues_from_the_last_report() {
        let read = |info: Info, now| info.playback(now).unwrap().read_ms;
        assert_eq!(read(info(true), 1_005.0), 15_000);
        assert_eq!(read(info(false), 1_005.0), 10_000, "dijeda");
        assert_eq!(
            read(info(true), 9_999.0),
            200_000,
            "tidak melewati akhir lagu"
        );
        assert!(Info::default().playback(0.0).is_none());
    }

    #[test]
    fn artwork_stays_until_it_is_replaced() {
        let mut latest = Latest::default();
        latest.update(Info {
            artwork: Some("aGFsbw==".into()),
            ..info(true)
        });
        assert_eq!(latest.artwork.as_ref().unwrap().data, b"halo");
        latest.update(info(false));
        assert!(latest.artwork.is_some());
        latest.update(Info {
            artwork: Some(String::new()),
            ..info(true)
        });
        assert!(latest.artwork.is_none());
    }

    /// Cek manual: putar sesuatu di aplikasi mana pun.
    /// `cargo test print_now_playing -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh libnow_playing.dylib di folder tes, dan lagu yang diputar"]
    fn print_now_playing() {
        let reader = Reader::start();
        thread::sleep(Duration::from_secs(3));
        println!(
            "{:?}",
            reader
                .latest()
                .map(|playback| (playback.app, playback.track))
        );
    }
}
