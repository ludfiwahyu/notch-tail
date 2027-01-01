//! Aplikasi mana pun yang sedang memutar sesuatu, lewat sesi media Windows. Bisa juga hanya aplikasi
//! tertentu.
//!
//! Spotify, browser, dan kebanyakan pemutar mengisi sesi ini sendiri, sama seperti yang tampil di
//! panel volume Windows.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackControls as Controls,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as RepeatMode;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Foundation::ERROR_NOT_READY;
use windows::core::{Result, init_mta};

use crate::features::music::artwork::Artwork;
use crate::features::music::{Command, Error, Playback, Player, Repeat, Track, track_id};
use crate::settings::Control;
use crate::utils::audio;

/// Satuan waktu Windows adalah 100 nanodetik.
const TICKS_PER_MS: i64 = 10_000;
/// Waktu Windows dihitung dari tahun 1601, `SystemTime` dari 1970.
const UNIX_EPOCH_MS: i64 = 11_644_473_600_000;
/// Sampul sering baru dikirim sesudah judulnya, jadi dibaca lagi beberapa kali.
const ARTWORK_READS: u32 = 4;
/// Sampul yang lebih besar dari ini tidak dibaca.
const LARGEST_ARTWORK: u64 = 20_000_000;

pub struct NowPlaying {
    manager: Option<Manager>,
    /// Memilih aplikasi yang boleh tampil, menurut ID-nya.
    takes: fn(&str) -> bool,
    /// Lagu yang sampulnya sedang dibaca, dan berapa kali sudah dicoba.
    artwork_reads: RefCell<(String, u32)>,
}

impl NowPlaying {
    /// Hanya boleh dipakai di thread yang membuatnya.
    pub fn new(takes: fn(&str) -> bool) -> Self {
        let connect = || -> Result<Manager> {
            init_mta()?;
            Manager::RequestAsync()?.join()
        };
        let manager = connect();
        if let Err(error) = &manager {
            eprintln!("sesi media tidak bisa dibuka: {error}");
        }
        Self {
            manager: manager.ok(),
            takes,
            artwork_reads: RefCell::default(),
        }
    }

    /// Sesi pilihan Windows, atau sesi lain yang sedang memutar sesuatu bila yang itu dijeda.
    fn session(&self) -> Option<Session> {
        let current = self.manager.as_ref()?.GetCurrentSession().ok();
        let current = current.filter(|session| (self.takes)(&app(session)));
        if current.as_ref().is_some_and(is_playing) {
            return current;
        }
        let mut sessions = self.sessions();
        let playing = sessions.iter().position(is_playing);
        let other = playing.or((current.is_none() && !sessions.is_empty()).then_some(0));
        other.map(|index| sessions.swap_remove(index)).or(current)
    }

    /// Semua sesi yang boleh tampil, mulai dari pilihan Windows.
    pub fn sessions(&self) -> Vec<Session> {
        let Some(manager) = &self.manager else {
            return Vec::new();
        };
        let Ok(sessions) = manager.GetSessions() else {
            return Vec::new();
        };
        let takes = |session: &Session| (self.takes)(&app(session));
        let mut sessions: Vec<_> = sessions.into_iter().filter(takes).collect();
        if let Ok(current) = manager.GetCurrentSession() {
            let current = app(&current);
            sessions.sort_by_key(|session| app(session) != current);
        }
        sessions
    }

    /// Sesi milik aplikasi dengan ID `id`.
    pub fn session_of(&self, id: &str) -> Option<Session> {
        let mut sessions = self.sessions().into_iter();
        sessions.find(|session| app(session) == id)
    }

    /// Sampul lagunya, dari pembacaan sebelumnya bila belum berganti.
    pub fn fill_artwork(
        &self,
        song: &mut Playback,
        previous: Option<&Playback>,
        session: &Session,
    ) {
        let previous = previous.filter(|previous| previous.track.id == song.track.id);
        let artwork = self.artwork(&song.track.id, previous, session);
        let old = previous.and_then(|previous| previous.artwork.clone());
        if let Some(artwork) = artwork.map(Arc::new).or(old) {
            song.track.artwork_url.clone_from(&artwork.url);
            song.artwork = Some(artwork);
        }
    }

    fn artwork(&self, id: &str, previous: Option<&Playback>, session: &Session) -> Option<Artwork> {
        let mut reads = self.artwork_reads.borrow_mut();
        if reads.0 != id {
            *reads = (id.to_string(), 0);
        }
        if reads.1 >= ARTWORK_READS {
            return None;
        }
        reads.1 += 1;
        let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let data = download(&properties.Thumbnail().ok()?).ok()?;
        let url = address(&data);
        let old = previous.and_then(|playback| playback.artwork.as_ref());
        // Gambar yang sama tidak perlu dibaca lagi oleh tampilan.
        (!data.is_empty() && old.is_none_or(|old| old.url != url)).then_some(Artwork { url, data })
    }
}

impl Player for NowPlaying {
    fn read(&self, previous: Option<&Playback>) -> std::result::Result<Option<Playback>, Error> {
        let Some(session) = self.session() else {
            return Ok(None);
        };
        let Some(mut playback) = playback(&session)? else {
            return Ok(None);
        };
        playback.volume = audio::volume(&playback.app);
        self.fill_artwork(&mut playback, previous, &session);
        Ok(Some(playback))
    }

    fn send(&self, command: Command) -> std::result::Result<(), Error> {
        self.session()
            .map_or(Ok(()), |session| send(&session, command))
    }

    fn has_drifted(&self, playback: &Playback) -> bool {
        let session = self.session();
        session.is_none_or(|session| has_drifted(&session, playback))
    }
}

pub fn send(session: &Session, command: Command) -> std::result::Result<(), Error> {
    let accepted = || -> Result<bool> {
        match command {
            Command::PlayPause => session.TryTogglePlayPauseAsync()?,
            Command::Next => session.TrySkipNextAsync()?,
            Command::Previous => session.TrySkipPreviousAsync()?,
            Command::Seek(ms) => {
                session.TryChangePlaybackPositionAsync(ms.max(0) * TICKS_PER_MS)?
            }
            Command::Shuffle(on) => session.TryChangeShuffleActiveAsync(on)?,
            Command::Repeat(repeat) => session.TryChangeAutoRepeatModeAsync(match repeat {
                Repeat::Off => RepeatMode::None,
                Repeat::All => RepeatMode::List,
                Repeat::One => RepeatMode::Track,
            })?,
            // Sesi media tidak punya volume, jadi yang diubah volume suara aplikasinya.
            Command::Volume(percent) => {
                return audio::set_volume(&app(session), percent).map(|()| true);
            }
            Command::Favorite(_) => return Ok(true),
        }
        .join()
    };
    match accepted() {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::Other(0)),
        Err(error) => Err(number(error)),
    }
}

/// Sama seperti `Player::has_drifted`.
pub fn has_drifted(session: &Session, playback: &Playback) -> bool {
    if is_playing(session) != playback.playing {
        return true;
    }
    let position = report(session).map(|report| report.position(now_ms()));
    playback.is_far_from(position.map_err(number))
}

/// ID aplikasi pemilik sesi itu.
fn app(session: &Session) -> String {
    let id = session.SourceAppUserModelId().unwrap_or_default();
    id.to_string_lossy()
}

fn number(error: windows::core::Error) -> Error {
    // Pemutarnya sedang membuka lagu. Lagu sebelumnya tetap tampil sampai lagu itu siap.
    if error.code() == ERROR_NOT_READY.to_hresult() {
        return Error::Timeout;
    }
    Error::Other(error.code().0)
}

fn is_playing(session: &Session) -> bool {
    let status = session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus());
    status.is_ok_and(|status| status == Status::Playing)
}

/// Lagu di sesi itu, tanpa sampul dan volumenya. `None` bila sesinya belum punya judul.
pub fn playback(session: &Session) -> std::result::Result<Option<Playback>, Error> {
    read(session).map_err(number)
}

fn read(session: &Session) -> Result<Option<Playback>> {
    let song = session.TryGetMediaPropertiesAsync()?.join()?;
    let info = session.GetPlaybackInfo()?;
    let name = song.Title()?.to_string_lossy();
    if name.is_empty() {
        return Ok(None);
    }
    let text = |text: Result<windows::core::HSTRING>| text.unwrap_or_default().to_string_lossy();
    let (artist, album) = (text(song.Artist()), text(song.AlbumTitle()));
    let artist = if artist.is_empty() {
        text(song.AlbumArtist())
    } else {
        artist
    };
    let (artist, album) = without_album(artist, album);
    let report = report(session)?;
    let repeat = info.AutoRepeatMode().and_then(|mode| mode.Value());
    Ok(Some(Playback {
        app: app(session),
        track: Track {
            id: track_id(&name, &artist, &album),
            name,
            artist,
            album,
            duration_ms: report.duration_ms,
            artwork_url: String::new(),
        },
        playing: report.playing,
        shuffling: info
            .IsShuffleActive()
            .and_then(|shuffling| shuffling.Value())
            .unwrap_or(false),
        repeat: match repeat {
            Ok(RepeatMode::List) => Repeat::All,
            Ok(RepeatMode::Track) => Repeat::One,
            _ => Repeat::Off,
        },
        can_repeat_one: true,
        unavailable: info
            .Controls()
            .map(|controls| unavailable(&Abilities::new(&controls)))
            .unwrap_or_default(),
        volume: None,
        favorite: None,
        artwork: None,
        read_ms: report.position(now_ms()),
        read_at: Instant::now(),
    }))
}

/// Apple Music menulis nama albumnya di belakang artisnya, misalnya `Jay Chou — Fantasy`.
fn without_album(artist: String, album: String) -> (String, String) {
    match artist.split_once(" — ") {
        Some((artist, album_name)) if album.is_empty() => (artist.into(), album_name.into()),
        _ => (artist, album),
    }
}

/// Yang bisa dilakukan pemutarnya sekarang.
struct Abilities {
    shuffle: bool,
    previous: bool,
    play_pause: bool,
    next: bool,
    repeat: bool,
    seek: bool,
}

impl Abilities {
    fn new(controls: &Controls) -> Self {
        let on = |enabled: Result<bool>| enabled.unwrap_or(false);
        Self {
            shuffle: on(controls.IsShuffleEnabled()),
            previous: on(controls.IsPreviousEnabled()),
            play_pause: on(controls.IsPlayEnabled())
                || on(controls.IsPauseEnabled())
                || on(controls.IsPlayPauseToggleEnabled()),
            next: on(controls.IsNextEnabled()),
            repeat: on(controls.IsRepeatEnabled()),
            seek: on(controls.IsPlaybackPositionEnabled()),
        }
    }
}

fn unavailable(abilities: &Abilities) -> Vec<Control> {
    [
        (Control::Shuffle, abilities.shuffle),
        (Control::Previous, abilities.previous),
        (Control::PlayPause, abilities.play_pause),
        (Control::Next, abilities.next),
        (Control::Repeat, abilities.repeat),
        (Control::Back, abilities.seek),
        (Control::Forward, abilities.seek),
    ]
    .into_iter()
    .filter_map(|(control, enabled)| (!enabled).then_some(control))
    .collect()
}

/// Posisi lagu yang terakhir dilaporkan pemutarnya. Kebanyakan pemutar hanya melapor beberapa detik
/// sekali.
#[derive(Clone, Copy, Debug)]
struct Report {
    position_ms: i64,
    /// Milidetik sejak 1970, atau 0 bila tidak diketahui.
    at_ms: i64,
    duration_ms: i64,
    playing: bool,
    rate: f64,
}

impl Report {
    /// Posisi saat ini, diteruskan dari laporan terakhir.
    fn position(self, now_ms: i64) -> i64 {
        let mut position = self.position_ms;
        if self.playing && self.at_ms > 0 {
            position += ((now_ms - self.at_ms).max(0) as f64 * self.rate) as i64;
        }
        if self.duration_ms > 0 {
            position = position.min(self.duration_ms);
        }
        position.max(0)
    }
}

fn report(session: &Session) -> Result<Report> {
    let (timeline, info) = (session.GetTimelineProperties()?, session.GetPlaybackInfo()?);
    let start = timeline.StartTime()?.duration;
    let rate = info.PlaybackRate().and_then(|rate| rate.Value());
    Ok(Report {
        position_ms: (timeline.Position()?.duration - start) / TICKS_PER_MS,
        at_ms: timeline.LastUpdatedTime()?.universal_time / TICKS_PER_MS - UNIX_EPOCH_MS,
        duration_ms: (timeline.EndTime()?.duration - start).max(0) / TICKS_PER_MS,
        playing: info.PlaybackStatus()? == Status::Playing,
        rate: rate.ok().filter(|rate| *rate > 0.0).unwrap_or(1.0),
    })
}

fn now_ms() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_millis() as i64)
}

fn download(thumbnail: &IRandomAccessStreamReference) -> Result<Vec<u8>> {
    let stream = thumbnail.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size > LARGEST_ARTWORK {
        return Ok(Vec::new());
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let length = reader.LoadAsync(size as u32)?.join()?;
    let mut data = vec![0; length as usize];
    reader.ReadBytes(&mut data)?;
    Ok(data)
}

/// Pengenal sampul, menggantikan alamat yang tidak diberikan Windows.
fn address(data: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    format!("media:{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: Report = Report {
        position_ms: 30_000,
        at_ms: 1_000_000,
        duration_ms: 200_000,
        playing: true,
        rate: 1.0,
    };

    #[test]
    fn position_continues_from_the_last_report() {
        assert_eq!(REPORT.position(1_004_000), 34_000);
        let paused = Report {
            playing: false,
            ..REPORT
        };
        assert_eq!(paused.position(1_004_000), 30_000, "sedang dijeda");
        let fast = Report {
            rate: 1.5,
            ..REPORT
        };
        assert_eq!(fast.position(1_004_000), 36_000);
        assert_eq!(REPORT.position(9_000_000), 200_000, "tidak melewati akhir");
        let unknown = Report { at_ms: 0, ..REPORT };
        assert_eq!(unknown.position(1_004_000), 30_000, "waktunya kosong");
        assert_eq!(REPORT.position(999_000), 30_000, "jam komputer mundur");
    }

    #[test]
    fn a_live_stream_has_no_end() {
        let live = Report {
            duration_ms: 0,
            ..REPORT
        };
        assert_eq!(live.position(1_500_000), 530_000);
    }

    #[test]
    fn unsupported_buttons_are_disabled() {
        let browser = Abilities {
            shuffle: false,
            previous: false,
            play_pause: true,
            next: true,
            repeat: false,
            seek: true,
        };
        assert_eq!(
            unavailable(&browser),
            [Control::Shuffle, Control::Previous, Control::Repeat]
        );
        let radio = Abilities {
            seek: false,
            ..browser
        };
        assert!(unavailable(&radio).contains(&Control::Back));
    }

    #[test]
    fn different_covers_have_different_addresses() {
        let (first, mut second) = (vec![1; 4_000], vec![1; 4_000]);
        assert_eq!(address(&first), address(&second));
        second[7 * 200] = 9;
        assert_ne!(address(&first), address(&second));
        assert_ne!(address(&first), address(&first[..3_999]));
    }

    #[test]
    fn an_album_behind_the_artist_is_not_part_of_the_name() {
        let split = |artist: &str, album: &str| without_album(artist.into(), album.into());
        let expected = ("周杰倫".to_string(), "范特西".to_string());
        assert_eq!(split("周杰倫 — 范特西", ""), expected);
        assert_eq!(split("周杰倫", "范特西"), expected);
        assert_eq!(split("A — B", "C"), ("A — B".into(), "C".into()));
        assert_eq!(split("A - B", ""), ("A - B".into(), String::new()));
    }

    #[test]
    fn a_player_that_is_opening_a_song_is_only_slow() {
        let not_ready = windows::core::Error::from(ERROR_NOT_READY.to_hresult());
        assert_eq!(number(not_ready), Error::Timeout);
        let closed = windows::core::Error::from_hresult(windows::core::HRESULT(-1));
        assert_eq!(number(closed), Error::Other(-1));
    }

    /// Cek manual: putar lagu di aplikasi mana pun.
    /// `cargo test -p notch-tail-windows print_playback -- --ignored --nocapture`
    #[test]
    #[ignore = "tergantung lagu yang sedang diputar"]
    fn print_playback() {
        let player = NowPlaying::new(|_| true);
        println!("{:#?}", player.read(None));
    }

    /// Cek manual: menekan tombol-tombol pemutar yang sedang berjalan.
    /// `cargo test -p notch-tail-windows press_every_button -- --ignored --nocapture`
    #[test]
    #[ignore = "mengendalikan lagu yang sedang diputar"]
    fn press_every_button() {
        let player = NowPlaying::new(|_| true);
        let commands = [
            Command::Seek(120_000),
            Command::PlayPause,
            Command::PlayPause,
            Command::Next,
            Command::Previous,
        ];
        for command in commands {
            let sent = player.send(command);
            std::thread::sleep(std::time::Duration::from_millis(800));
            let song = player.read(None).unwrap().expect("ada lagu");
            let position = song.position_ms();
            let (name, playing) = (song.track.name, song.playing);
            println!("{command:?} {sent:?}: {name}, diputar: {playing}, {position} ms");
        }
    }
}
