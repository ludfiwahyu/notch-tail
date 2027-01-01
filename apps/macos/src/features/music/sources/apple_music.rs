//! Apple Music, lewat Apple Event.

use std::time::Instant;

use crate::features::music::sources::apple_event::{
    App, boolean, code, enumeration, first, integer, property, property_of, real,
};
use crate::features::music::{Command, Error, Playback, Player, Repeat, Track};

pub const BUNDLE_ID: &str = "com.apple.Music";
/// Awalan alamat sampul. Sampulnya dibaca langsung dari aplikasinya, bukan diunduh.
pub const ARTWORK: &str = "apple-music:";
/// Sampul bisa sebesar beberapa megabyte.
const ARTWORK_TIMEOUT_SECONDS: f64 = 10.0;

// Kode dari com.apple.Music.sdef.
const STATE: &[u8; 4] = b"pPlS";
const POSITION: &[u8; 4] = b"pPos";
const TRACK: &[u8; 4] = b"pTrk";
const SHUFFLING: &[u8; 4] = b"pShE";
const REPEAT: &[u8; 4] = b"pRpt";
const VOLUME: &[u8; 4] = b"pVol";
const FAVORITE: &[u8; 4] = b"pLov";
const STOPPED: &[u8; 4] = b"kPSS";
const PLAYING: &[u8; 4] = b"kPSP";
const REPEATS: [(Repeat, &[u8; 4]); 3] = [
    (Repeat::Off, b"kRpO"),
    (Repeat::One, b"kRp1"),
    (Repeat::All, b"kAll"),
];

pub struct AppleMusic;

impl Player for AppleMusic {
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

/// Sama seperti `spotify::read`.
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
    let id = field(b"pPIS")?;
    let track = match previous {
        Some(previous) if previous.track.id == id => previous.track.clone(),
        _ => Track {
            artwork_url: format!("{ARTWORK}{id}"),
            id,
            name: field(b"pnam")?,
            artist: field(b"pArt")?,
            album: field(b"pAlb")?,
            // Siaran radio tidak punya durasi.
            duration_ms: match app.get(&[TRACK, b"pDur"]) {
                Ok(seconds) => (seconds.doubleValue() * 1000.0) as i64,
                Err(Error::Other(_)) => 0,
                Err(error) => return Err(error),
            },
        },
    };
    let read_ms = position(app)?;
    let read_at = Instant::now();
    let repeat = app.get(&[REPEAT])?.enumCodeValue();
    let known = REPEATS.iter().find(|(_, name)| code(name) == repeat);
    Ok(Some(Playback {
        app: BUNDLE_ID.into(),
        track,
        playing: state == code(PLAYING),
        shuffling: app.boolean(&[SHUFFLING])?,
        repeat: known.map_or(Repeat::Off, |(repeat, _)| *repeat),
        can_repeat_one: true,
        unavailable: Vec::new(),
        volume: Some(app.get(&[VOLUME])?.int32Value().into()),
        // Tidak ada di versi Music yang lama.
        favorite: app.boolean(&[TRACK, FAVORITE]).ok(),
        artwork: None,
        read_ms,
        read_at,
    }))
}

pub fn send(command: Command) -> Result<(), Error> {
    let app = App::running(BUNDLE_ID).ok_or(Error::Other(0))?;
    match command {
        Command::PlayPause => app.run(b"hook", b"PlPs"),
        Command::Next => app.run(b"hook", b"Next"),
        Command::Previous => app.run(b"hook", b"Prev"),
        Command::Seek(ms) => app.set(&[POSITION], &real(ms as f64 / 1000.0)),
        Command::Shuffle(on) => app.set(&[SHUFFLING], &boolean(on)),
        Command::Repeat(repeat) => {
            let (_, name) = REPEATS.iter().find(|(known, _)| *known == repeat).unwrap();
            app.set(&[REPEAT], &enumeration(name))
        }
        Command::Volume(percent) => app.set(&[VOLUME], &integer(percent)),
        Command::Favorite(on) => app.set(&[TRACK, FAVORITE], &boolean(on)),
    }
}

fn position_ms() -> Result<i64, Error> {
    position(App::running(BUNDLE_ID).ok_or(Error::Other(0))?)
}

/// Isi file sampul lagu yang sedang diputar.
pub fn artwork() -> Result<Vec<u8>, Error> {
    let app = App::running(BUNDLE_ID).ok_or(Error::Other(0))?;
    let picture = first(b"cArt", &property(&[TRACK]));
    let data = |name| app.get_object(ARTWORK_TIMEOUT_SECONDS, &property_of(name, &picture));
    // Lagu yang di-stream hanya punya salah satunya.
    let data = data(b"pRaw").or_else(|_| data(b"pPCT"))?;
    Ok(data.data().to_vec())
}

fn position(app: App) -> Result<i64, Error> {
    match app.get(&[POSITION]) {
        Ok(seconds) => Ok((seconds.doubleValue() * 1000.0) as i64),
        // `missing value` sesaat setelah lagu berganti.
        Err(Error::Other(_)) => Ok(0),
        Err(error) => Err(error),
    }
}
