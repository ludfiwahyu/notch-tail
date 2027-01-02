//! Spotify desktop, lewat Apple Event.

use std::time::Instant;

use crate::features::music::sources::apple_event::{App, boolean, code, integer, real};
use crate::features::music::{Command, Error, Playback, Player, Repeat, Track};

pub const BUNDLE_ID: &str = "com.spotify.client";

// Kode dari Spotify.sdef.
const STATE: &[u8; 4] = b"pPlS";
const POSITION: &[u8; 4] = b"pPos";
const TRACK: &[u8; 4] = b"pTrk";
const SHUFFLING: &[u8; 4] = b"pShu";
const REPEATING: &[u8; 4] = b"pRep";
const VOLUME: &[u8; 4] = b"pVol";
const STOPPED: &[u8; 4] = b"kPSS";
const PLAYING: &[u8; 4] = b"kPSP";

pub struct Spotify;

impl Player for Spotify {
    fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
        read(previous)
    }

    fn send(&self, command: Command) -> Result<(), Error> {
        send(command)
    }

    fn has_drifted(&self, playback: &Playback) -> bool {
        playback.is_far_from(position_ms())
    }
}

/// `None` berarti Spotify tertutup atau tidak ada lagu. `previous` dipakai ulang selama
/// lagunya sama, supaya metadata tidak dibaca setiap poll.
fn read(previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
    let Some(app) = App::running(BUNDLE_ID) else {
        return Ok(None);
    };
    if previous.is_none() {
        app.get_patiently(&[STATE])?;
    }
    let state = app.get(&[STATE])?.enumCodeValue();
    if state == code(STOPPED) {
        return Ok(None);
    }
    let field = |property| app.text(&[TRACK, property]);
    let id = field(b"ID  ")?;
    let track = match previous {
        Some(previous) if previous.track.id == id => previous.track.clone(),
        _ => Track {
            id,
            name: field(b"pnam")?,
            artist: field(b"pArt")?,
            album: field(b"pAlb")?,
            // Dokumentasi Spotify menyebut detik, nilai aslinya milidetik.
            duration_ms: app.get(&[TRACK, b"pDur"])?.int32Value().into(),
            // File lokal dan iklan tidak selalu punya sampul, tetapi tetap harus tampil.
            artwork_url: match field(b"aUrl") {
                Err(Error::Other(_)) => String::new(),
                url => url?,
            },
        },
    };
    let read_ms = position(app)?;
    Ok(Some(Playback {
        app: BUNDLE_ID.into(),
        track,
        playing: state == code(PLAYING),
        shuffling: app.boolean(&[SHUFFLING])?,
        repeat: if app.boolean(&[REPEATING])? {
            Repeat::All
        } else {
            Repeat::Off
        },
        // Apple Event milik Spotify hanya punya mati dan menyala.
        can_repeat_one: false,
        unavailable: Vec::new(),
        volume: Some(app.get(&[VOLUME])?.int32Value().into()),
        favorite: None,
        artwork: None,
        read_ms,
        read_at: Instant::now(),
    }))
}

pub fn send(command: Command) -> Result<(), Error> {
    let app = App::running(BUNDLE_ID).ok_or(Error::Other(0))?;
    match command {
        Command::PlayPause => app.run(b"spfy", b"PlPs"),
        Command::Next => app.run(b"spfy", b"Next"),
        Command::Previous => app.run(b"spfy", b"Prev"),
        Command::Seek(ms) => app.set(&[POSITION], &real(ms as f64 / 1000.0)),
        Command::Shuffle(on) => app.set(&[SHUFFLING], &boolean(on)),
        Command::Repeat(repeat) => app.set(&[REPEATING], &boolean(repeat != Repeat::Off)),
        Command::Volume(percent) => app.set(&[VOLUME], &integer(percent)),
        Command::Favorite(_) => Ok(()),
    }
}

fn position_ms() -> Result<i64, Error> {
    position(App::running(BUNDLE_ID).ok_or(Error::Other(0))?)
}

fn position(app: App) -> Result<i64, Error> {
    Ok((app.get(&[POSITION])?.doubleValue() * 1000.0) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Cek manual: cetak judul dan posisi selama 15 detik, sambil seek dan pause di Spotify.
    /// `cargo test print_playback -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh Spotify berjalan"]
    fn print_playback() {
        let mut last = None;
        for _ in 0..30 {
            let started = Instant::now();
            match read(last.as_ref()) {
                Ok(Some(playback)) => {
                    println!(
                        "{} {:>7} ms / {} ms  {} — {}  ({} ms)",
                        if playback.playing { "play " } else { "pause" },
                        playback.position_ms(),
                        playback.track.duration_ms,
                        playback.track.name,
                        playback.track.artist,
                        started.elapsed().as_millis(),
                    );
                    last = Some(playback);
                }
                other => println!("{other:?}"),
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}
