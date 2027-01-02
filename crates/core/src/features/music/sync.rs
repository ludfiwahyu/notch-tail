//! Thread background: membaca posisi pemutar dan mengirim perintah ke sana, lalu memuat sampul, lirik,
//! dan arti lirik untuk lagu yang sedang diputar.

use std::collections::HashSet;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::features::lyrics::lrc;
use crate::features::lyrics::pinyin;
use crate::features::lyrics::search::{self, Service};
use crate::features::lyrics::translation;
use crate::features::lyrics::{Content, Line, Shown};
use crate::features::music::artwork::Artwork;
use crate::features::music::{Command, Error, Platform, Playback, Player, Tab, Track};
use crate::settings::{Control, Settings, Source, YoutubeTab};
use crate::strings::Strings;

/// Status lengkap dibaca sekali per detik. Pemutar tidak memberi tahu saat lagu di-seek,
/// sedangkan baris harus benar dalam 300 ms, jadi posisinya dicek lebih sering.
const CHECK: Duration = Duration::from_millis(200);
const CHECKS_PER_READ: u32 = 5;
/// Pemutar butuh waktu sebentar sebelum statusnya mengikuti perintah.
const COMMAND_DELAY: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_secs(10);
/// Selama jeda yang lebih panjang dari ini liriknya kosong. Baris sesudahnya muncul sekian lama
/// sebelum dinyanyikan, sebagai aba-aba.
const MAX_SILENCE_MS: i64 = 5_000;
/// Baris yang lebih lama dari ini dianggap selesai dinyanyikan setelahnya.
const LONGEST_LINE_MS: i64 = 8_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lyrics {
    #[default]
    Searching,
    Offline,
    NotFound,
    /// Berisi layanan asalnya, atau `None` bila sudah diedit pengguna.
    Found(Option<Service>),
}

impl Lyrics {
    /// Keterangan di tempat lirik yang tidak ada.
    pub fn note(self, text: &Strings) -> &'static str {
        match self {
            Self::Searching => text.searching,
            Self::Offline => text.offline,
            Self::NotFound => text.not_found,
            Self::Found(_) => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Translation {
    /// Tidak diminta, atau sudah selesai.
    #[default]
    Idle,
    Running {
        done: usize,
        total: usize,
    },
    NotInstalled,
    Failed,
}

/// Diisi thread background, dibaca main thread tiap tick.
#[derive(Default)]
pub struct State {
    /// Pemutar pilihan pengguna.
    source: Source,
    /// Tab YouTube pilihan pengguna.
    youtube_tab: YoutubeTab,
    /// Tab YouTube yang sedang terbuka, bila sumbernya browser.
    pub tabs: Vec<Tab>,
    /// Kode bahasa arti lirik pilihan pengguna. Diisi main thread.
    pub meaning: Option<&'static str>,
    pub lyrics: Lyrics,
    pub translation: Translation,
    playback: Option<Playback>,
    artwork: Option<Arc<Artwork>>,
    error: Option<Error>,
    /// Lagu pemilik `lines`.
    track_id: String,
    lines: Vec<(i64, Line)>,
    /// Yang tersimpan, selama `lines` berisi lirik yang sedang diedit.
    saved: Option<(Lyrics, Vec<(i64, Line)>)>,
    /// Bertambah setiap kali `lines` dimuat.
    revision: u64,
    /// Bahasa arti yang sedang atau sudah diisi ke `lines`.
    translated_to: Option<&'static str>,
    /// Bertambah setiap kali terjemahan yang sedang berjalan tidak dibutuhkan lagi.
    translation_id: u64,
}

impl State {
    pub fn is_permitted(&self) -> bool {
        self.error != Some(Error::NotPermitted)
    }

    pub fn playback(&self) -> Option<&Playback> {
        self.playback.as_ref()
    }

    /// Sampul lagu yang sedang diputar, bila sudah selesai diunduh.
    pub fn artwork(&self) -> Option<&Arc<Artwork>> {
        let url = &self.playback.as_ref()?.track.artwork_url;
        self.artwork.as_ref().filter(|artwork| artwork.url == *url)
    }

    /// Lagu yang sedang diputar serta keadaan lirik dan terjemahannya.
    pub fn status(&self, text: &Strings) -> Vec<String> {
        if !self.is_permitted() {
            return vec![text.not_permitted.into()];
        }
        let Some(track) = self.playback().map(|song| &song.track) else {
            return vec![text.nothing_playing.into()];
        };
        let lyrics = match self.lyrics {
            Lyrics::Searching => text.searching.into(),
            Lyrics::Offline => text.offline.into(),
            Lyrics::NotFound => text.not_found.into(),
            Lyrics::Found(Some(service)) => format!("{} {service}", text.lyrics_from),
            Lyrics::Found(None) => text.edited_lyrics.into(),
        };
        let translation = match self.translation {
            Translation::Idle => None,
            Translation::Running { done, total } => {
                Some(format!("{} {done}/{total}", text.translating))
            }
            Translation::NotInstalled => Some(text.translation_not_installed.into()),
            Translation::Failed => Some(text.translation_failed.into()),
        };
        let song = format!("{} — {}", track.name, track.artist);
        [song, lyrics].into_iter().chain(translation).collect()
    }

    /// Memakai sumber lagu pilihan pengguna.
    pub fn follow(&mut self, settings: &Settings) {
        self.source = settings.source;
        self.youtube_tab.clone_from(&settings.youtube_tab);
    }

    /// Langsung memakai posisi tujuan, tanpa menunggu pemutar melaporkannya.
    pub fn seek(&mut self, position_ms: i64) {
        let playback = self.playback.as_mut();
        if let Some(playback) = playback.filter(|song| song.supports(Control::Back)) {
            playback.read_ms = position_ms;
            playback.read_at = Instant::now();
        }
    }

    /// Langsung memakai volume tujuan, sama seperti `seek`.
    pub fn set_volume(&mut self, percent: i64) {
        if let Some(playback) = &mut self.playback {
            playback.volume = Some(percent);
        }
    }

    /// Yang tampil untuk posisi lagu saat ini.
    pub fn content(&self, offset_ms: i64, next_lines: usize) -> Content {
        let Some(playback) = &self.playback else {
            return Content::default();
        };
        let any = |has: fn(&Line) -> bool| self.lines.iter().any(|(_, line)| has(line));
        Content {
            lines: visible(&self.lines, playback.position_ms() + offset_ms, next_lines),
            pinyin: any(|line| line.pinyin.is_some()),
            meaning: matches!(self.translation, Translation::Running { .. })
                || any(|line| line.meaning.is_some()),
        }
    }

    /// Bagian baris sekarang yang sudah dinyanyikan, dari 0 sampai 1.
    pub fn progress(&self, offset_ms: i64) -> f64 {
        let position = self.playback.as_ref().map(Playback::position_ms);
        position.map_or(0.0, |position| progress(&self.lines, position + offset_ms))
    }

    /// Mencari lagi lirik lagu yang sedang diputar, di pembacaan status berikutnya.
    pub fn reload(&mut self) {
        self.track_id.clear();
        self.fill(Lyrics::Searching, Vec::new());
    }

    /// Memasang lirik yang baru dimuat.
    fn fill(&mut self, lyrics: Lyrics, lines: Vec<(i64, Line)>) {
        self.cancel_translation();
        (self.lyrics, self.lines) = (lyrics, lines);
        self.saved = None;
        self.revision += 1;
    }

    /// Berganti setiap kali lirik yang tersimpan dimuat, yang juga mengakhiri `preview`.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Menampilkan lirik lagu itu yang sedang diedit, sebelum disimpan. Baris yang teksnya tidak
    /// berubah tetap memakai artinya.
    pub fn preview(&mut self, track_id: &str, mut lines: Vec<(i64, Line)>) {
        if self.track_id != track_id {
            return;
        }
        keep_meanings(&mut lines, &self.lines);
        if let Some((_, saved)) = &self.saved {
            keep_meanings(&mut lines, saved);
        }
        let lyrics = if lines.is_empty() {
            Lyrics::NotFound
        } else {
            Lyrics::Found(None)
        };
        let before = (
            mem::replace(&mut self.lyrics, lyrics),
            mem::replace(&mut self.lines, lines),
        );
        self.saved.get_or_insert(before);
    }

    /// Kembali ke lirik yang tersimpan.
    pub fn end_preview(&mut self) {
        let Some((lyrics, mut lines)) = self.saved.take() else {
            return;
        };
        keep_meanings(&mut lines, &self.lines);
        (self.lyrics, self.lines) = (lyrics, lines);
        // Yang sudah diterjemahkan diambil lagi dari cache.
        let is_missing = |line: &Line| !line.text.is_empty() && line.meaning.is_none();
        if self.lines.iter().any(|(_, line)| is_missing(line)) {
            self.cancel_translation();
        }
    }

    /// Keadaan lirik yang tersimpan, juga selama yang tampil adalah yang sedang diedit.
    pub fn saved_lyrics(&self) -> Lyrics {
        self.saved
            .as_ref()
            .map_or(self.lyrics, |(lyrics, _)| *lyrics)
    }

    fn set_lyrics(&mut self, lyrics: Lyrics) {
        let saved = self.saved.as_mut().map(|(lyrics, _)| lyrics);
        *saved.unwrap_or(&mut self.lyrics) = lyrics;
    }

    fn cancel_translation(&mut self) {
        self.translation_id += 1;
        self.translation = Translation::Idle;
        self.translated_to = None;
    }
}

#[cfg(test)]
impl State {
    /// Untuk tes di modul lain: memutar lagu itu tanpa pemutar, dengan lirik yang belum dimuat.
    pub fn play(&mut self, playback: Playback) {
        if playback.track.id != self.track_id {
            self.reload();
            self.track_id.clone_from(&playback.track.id);
        }
        self.playback = Some(playback);
    }
}

/// Mengisi arti yang belum ada dari baris yang teksnya sama.
fn keep_meanings(lines: &mut [(i64, Line)], from: &[(i64, Line)]) {
    for (_, line) in lines.iter_mut().filter(|(_, line)| line.meaning.is_none()) {
        let mut same = from.iter().filter(|(_, other)| other.text == line.text);
        line.meaning = same.find_map(|(_, other)| other.meaning.clone());
    }
}

/// Baris yang sedang dinyanyikan dan `next_lines` baris sesudahnya. Kosong selama jeda panjang.
fn visible(lines: &[(i64, Line)], position_ms: i64, next_lines: usize) -> Vec<Shown> {
    let shown = |index: usize, slot| Shown {
        index,
        slot,
        line: lines[index].1.clone(),
    };
    let current = lrc::index_at(lines, position_ms);
    let mut result = Vec::new();
    let mut silent_since = Some(position_ms);
    if let Some(index) = current
        && !lines[index].1.text.is_empty()
    {
        result.push(shown(index, 0));
        silent_since = None;
    }
    let mut slot = 1;
    let next = current.map_or(0, |index| index + 1);
    for (index, (time, line)) in lines.iter().enumerate().skip(next) {
        if slot > next_lines || silent_since.is_some_and(|since| time - since > MAX_SILENCE_MS) {
            break;
        }
        if line.text.is_empty() {
            silent_since.get_or_insert(*time);
        } else {
            result.push(shown(index, slot));
            silent_since = None;
            slot += 1;
        }
    }
    result
}

fn progress(lines: &[(i64, Line)], position_ms: i64) -> f64 {
    let Some(index) = lrc::index_at(lines, position_ms) else {
        return 0.0;
    };
    let start = lines[index].0;
    let end = lines.get(index + 1).map_or(i64::MAX, |(time, _)| *time);
    let length = end.saturating_sub(start).clamp(1, LONGEST_LINE_MS);
    ((position_ms - start) as f64 / length as f64).min(1.0)
}

pub fn start(
    platform: Arc<dyn Platform>,
    cache_dir: PathBuf,
) -> (Arc<Mutex<State>>, Sender<Command>) {
    let state = Arc::new(Mutex::new(State::default()));
    let shared = Arc::clone(&state);
    let (sender, commands) = mpsc::channel();
    thread::spawn(move || {
        let mut check = 0;
        let mut source = shared.lock().unwrap().source;
        let mut player = platform.player(source);
        let mut tab = None;
        loop {
            platform.scoped(&mut || {
                let (wanted, wanted_tab) = {
                    let state = shared.lock().unwrap();
                    (state.source, state.youtube_tab.clone())
                };
                if wanted != source {
                    source = wanted;
                    player = platform.player(source);
                    tab = None;
                    shared.lock().unwrap().playback = None;
                }
                if tab.as_ref() != Some(&wanted_tab) {
                    player.follow(&wanted_tab);
                    tab = Some(wanted_tab);
                    check = 0;
                }
                if check == 0 || has_drifted(&*player, &shared) {
                    read(&*player, &shared, &platform, &cache_dir);
                }
                translate(&shared, &*platform, &cache_dir);
            });
            check = (check + 1) % CHECKS_PER_READ;
            match commands.recv_timeout(CHECK) {
                Ok(command) => {
                    platform.scoped(&mut || {
                        for command in waiting(command, &commands) {
                            if let Err(error) = player.send(command) {
                                eprintln!("perintah {command:?} gagal: {error:?}");
                            }
                        }
                    });
                    thread::sleep(COMMAND_DELAY);
                    check = 0;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    (state, sender)
}

/// Semua perintah yang sudah menunggu. Slider volume mengirim banyak nilai selama digeser, dan hanya
/// yang terakhir yang berguna.
fn waiting(first: Command, commands: &Receiver<Command>) -> Vec<Command> {
    let mut list = vec![first];
    for command in commands.try_iter() {
        if let (Some(Command::Volume(old)), Command::Volume(new)) = (list.last_mut(), command) {
            *old = new;
        } else {
            list.push(command);
        }
    }
    list
}

/// Posisi asli tidak lagi cocok dengan interpolasi: lagu di-seek, di-pause, atau berganti.
fn has_drifted(player: &dyn Player, shared: &Mutex<State>) -> bool {
    let playback = shared.lock().unwrap().playback.clone();
    playback.is_some_and(|playback| player.has_drifted(&playback))
}

fn read(
    player: &dyn Player,
    shared: &Arc<Mutex<State>>,
    platform: &Arc<dyn Platform>,
    cache_dir: &Path,
) {
    let previous = shared.lock().unwrap().playback.clone();
    let result = player.read(previous.as_ref());

    let mut state = shared.lock().unwrap();
    state.tabs = player.tabs();
    let error = result.as_ref().err().copied();
    if error != state.error {
        eprintln!("status pemutar: {error:?}");
        state.error = error;
    }
    match result {
        Ok(playback) => state.playback = playback,
        // Pemutarnya hanya lambat menjawab, jadi teruskan interpolasi dari posisi terakhir.
        Err(Error::Timeout) => return,
        Err(_) => state.playback = None,
    }
    let Some(playback) = &state.playback else {
        return;
    };
    let (track, artwork) = (playback.track.clone(), playback.artwork.clone());
    if let Some(artwork) = artwork {
        state.artwork = Some(artwork);
    }
    if track.id != state.track_id {
        state.reload();
        state.track_id = track.id.clone();
        let (for_artwork, song) = (Arc::clone(shared), track.clone());
        let platform = Arc::clone(platform);
        thread::spawn(move || load_artwork(&song, &for_artwork, &*platform));
        let (shared, cache_dir) = (Arc::clone(shared), cache_dir.to_path_buf());
        thread::spawn(move || load_lyrics(&track, &shared, &cache_dir));
    }
}

/// Mengulang saat jaringan gagal, selama lagunya belum berganti. File lokal tidak punya sampul.
fn load_artwork(track: &Track, shared: &Mutex<State>, platform: &dyn Platform) {
    // Lagu-lagu di satu album memakai sampul yang sama.
    if track.artwork_url.is_empty() || shared.lock().unwrap().artwork().is_some() {
        return;
    }
    loop {
        let result = platform.artwork(&track.artwork_url);
        let mut state = shared.lock().unwrap();
        if state.track_id != track.id {
            return;
        }
        match result {
            Ok(artwork) => {
                state.artwork = Some(Arc::new(artwork));
                return;
            }
            Err(error) => eprintln!("gagal mengambil sampul \"{}\": {error}", track.name),
        }
        drop(state);
        thread::sleep(RETRY);
    }
}

/// Mengulang saat jaringan gagal, selama lagunya belum berganti.
fn load_lyrics(track: &Track, shared: &Mutex<State>, cache_dir: &Path) {
    let lrc = loop {
        match lrc::load(track, cache_dir, search::best) {
            Ok(lrc) => break lrc.unwrap_or_default(),
            Err(error) => eprintln!("gagal mengambil lirik \"{}\": {error}", track.name),
        }
        {
            let mut state = shared.lock().unwrap();
            if state.track_id != track.id {
                return;
            }
            state.set_lyrics(Lyrics::Offline);
        }
        thread::sleep(RETRY);
    };
    show_lyrics(&track.id, &lrc, shared);
}

/// Menyimpan lirik dari editor, dan langsung memakainya bila lagunya masih diputar.
pub fn save_lyrics(
    track_id: String,
    lrc: String,
    shared: &Arc<Mutex<State>>,
    cache_dir: &Path,
) -> io::Result<()> {
    lrc::save(cache_dir, &track_id, &lrc)?;
    let shared = Arc::clone(shared);
    thread::spawn(move || show_lyrics(&track_id, &lrc, &shared));
    Ok(())
}

fn show_lyrics(track_id: &str, lrc: &str, shared: &Mutex<State>) {
    let lines = pinyin::annotate(lrc::parse(lrc));
    let mut state = shared.lock().unwrap();
    if state.track_id == track_id {
        let lyrics = if lines.is_empty() {
            Lyrics::NotFound
        } else {
            Lyrics::Found(lrc::origin(lrc))
        };
        state.fill(lyrics, lines);
    }
}

/// Mulai menerjemahkan bila lirik baru selesai dimuat atau pengguna mengganti bahasa arti.
fn translate(shared: &Arc<Mutex<State>>, platform: &dyn Platform, cache_dir: &Path) {
    let mut state = shared.lock().unwrap();
    if state.lines.is_empty() || state.meaning == state.translated_to {
        return;
    }
    state.cancel_translation();
    let State { lines, saved, .. } = &mut *state;
    let saved = saved.iter_mut().flat_map(|(_, lines)| lines);
    for (_, line) in lines.iter_mut().chain(saved) {
        line.meaning = None;
    }
    let Some(target) = state.meaning else {
        return;
    };
    state.translated_to = Some(target);
    let Some(helper) = platform.translator(target) else {
        return;
    };

    // Baris yang sedang dinyanyikan lebih dulu. Baris reff yang berulang cukup sekali.
    let position = state.playback.as_ref().map_or(0, Playback::position_ms);
    let current = lrc::index_at(&state.lines, position).unwrap_or(0);
    let (before, after) = state.lines.split_at(current);
    let mut seen = HashSet::new();
    let texts: Vec<String> = after
        .iter()
        .chain(before)
        .map(|(_, line)| &line.text)
        .filter(|text| !text.is_empty() && seen.insert(*text))
        .cloned()
        .collect();

    let total = texts.len();
    state.translation = Translation::Running { done: 0, total };
    let id = state.translation_id;
    let saved = lrc::saved_path(cache_dir, &state.track_id, &format!("{target}.toml"));
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        let mut done = 0;
        let result = translation::load(helper, &texts, &saved, |text, meaning| {
            let mut state = shared.lock().unwrap();
            if state.translation_id != id {
                return false;
            }
            done += 1;
            state.translation = Translation::Running { done, total };
            for (_, line) in &mut state.lines {
                if line.text == text && !meaning.is_empty() {
                    line.meaning = Some(meaning.to_string());
                }
            }
            true
        });
        let mut state = shared.lock().unwrap();
        if state.translation_id == id {
            state.translation = match result {
                Ok(()) => Translation::Idle,
                Err(translation::Error::NotInstalled) => Translation::NotInstalled,
                Err(translation::Error::Other(error)) => {
                    eprintln!("gagal menerjemahkan: {error}");
                    Translation::Failed
                }
            };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::music::Repeat;

    #[test]
    fn only_the_last_of_several_volumes_is_sent() {
        let (sender, commands) = mpsc::channel();
        for command in [
            Command::Volume(40),
            Command::Volume(45),
            Command::Next,
            Command::Volume(50),
            Command::Volume(55),
        ] {
            sender.send(command).unwrap();
        }
        let first = commands.recv().unwrap();
        let sent = [Command::Volume(45), Command::Next, Command::Volume(55)];
        assert_eq!(waiting(first, &commands), sent);
    }

    fn line(text: &str) -> Line {
        Line {
            text: text.into(),
            pinyin: None,
            meaning: None,
        }
    }

    /// Status yang dibaca 500 ms yang lalu.
    fn state(playing: bool, position_ms: i64) -> State {
        let track = Track {
            id: "a".into(),
            name: String::new(),
            artist: String::new(),
            album: String::new(),
            duration_ms: 60_000,
            artwork_url: "sampul-a".into(),
        };
        State {
            playback: Some(Playback {
                track,
                playing,
                app: String::new(),
                shuffling: false,
                repeat: Repeat::Off,
                can_repeat_one: true,
                unavailable: Vec::new(),
                volume: Some(50),
                favorite: None,
                artwork: None,
                read_ms: position_ms,
                read_at: Instant::now() - Duration::from_millis(500),
            }),
            lines: vec![(10_000, line("a")), (20_000, line("")), (30_000, line("b"))],
            ..State::default()
        }
    }

    fn text(state: &State, offset_ms: i64) -> Option<String> {
        let mut lines = state.content(offset_ms, 0).lines;
        lines.pop().map(|shown| shown.line.text)
    }

    /// Pemutar yang memutar lagu berikutnya setiap menerima perintah `Next`.
    struct Fake(std::cell::Cell<usize>);

    impl Player for Fake {
        fn read(&self, _previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
            let mut playback = state(true, 0).playback.unwrap();
            // Tanpa sampul dan dengan lirik di cache, supaya tidak ada yang diunduh.
            playback.track.artwork_url.clear();
            playback.track.id = format!("song-{}", self.0.get());
            Ok(Some(playback))
        }

        fn send(&self, command: Command) -> Result<(), Error> {
            assert_eq!(command, Command::Next);
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    struct FakePlatform;

    impl Platform for FakePlatform {
        fn player(&self, _source: Source) -> Box<dyn Player> {
            Box::new(Fake(std::cell::Cell::new(0)))
        }
    }

    #[test]
    fn a_fake_player_drives_the_state() {
        let cache = std::env::temp_dir().join(format!("notch-tail-sync-{}", std::process::id()));
        lrc::save(&cache, "song-0", "[00:00.00]satu").unwrap();
        lrc::save(&cache, "song-1", "[00:00.00]dua").unwrap();
        let (shared, commands) = start(Arc::new(FakePlatform), cache.clone());
        let wait_for = |expected: &str| {
            let started = Instant::now();
            while text(&shared.lock().unwrap(), 0).as_deref() != Some(expected) {
                assert!(started.elapsed() < Duration::from_secs(20), "{expected}");
                thread::sleep(Duration::from_millis(20));
            }
        };
        wait_for("satu");
        commands.send(Command::Next).unwrap();
        wait_for("dua");
        let state = shared.lock().unwrap();
        assert_eq!(state.playback().unwrap().track.id, "song-1");
        assert_eq!(state.translation, Translation::Idle, "tanpa penerjemah");
        drop(state);
        std::fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn paused_song_keeps_its_line() {
        let state = state(false, 19_900);
        assert_eq!(text(&state, 0).as_deref(), Some("a"));
    }

    #[test]
    fn playing_song_moves_on_between_polls() {
        assert_eq!(text(&state(true, 9_000), 0), None);
        assert_eq!(text(&state(true, 9_600), 0).as_deref(), Some("a"));
    }

    #[test]
    fn empty_during_gaps_and_when_the_player_is_closed() {
        let mut state = state(false, 25_000);
        assert_eq!(text(&state, 0), None, "bagian instrumental");
        state.playback = None;
        assert_eq!(text(&state, 5_000), None, "pemutar tertutup");
    }

    #[test]
    fn seeking_moves_the_line_right_away() {
        let mut state = state(false, 10_000);
        state.seek(30_000);
        assert_eq!(text(&state, 0).as_deref(), Some("b"));
        let song = state.playback.as_mut().unwrap();
        song.unavailable.push(Control::Back);
        state.seek(10_000);
        assert_eq!(text(&state, 0).as_deref(), Some("b"), "pemutarnya menolak");
    }

    #[test]
    fn edited_lyrics_replace_the_ones_shown() {
        let mut state = state(false, 10_000);
        state.track_id = "a".into();
        state.translated_to = Some("id");
        let shared = Mutex::new(state);
        show_lyrics("lagu lain", "[00:10.00]salah", &shared);
        assert_eq!(text(&shared.lock().unwrap(), 0).as_deref(), Some("a"));
        show_lyrics("a", &lrc::tagged(None, "[00:10.00]baru"), &shared);
        let mut state = shared.into_inner().unwrap();
        assert_eq!(text(&state, 0).as_deref(), Some("baru"));
        assert_eq!(state.lyrics, Lyrics::Found(None));
        assert_eq!(state.translated_to, None, "diterjemahkan lagi");
        state.reload();
        assert_eq!(text(&state, 0), None);
    }

    /// Lagu yang liriknya sudah dimuat, dan sudah ada artinya.
    fn translated() -> State {
        let mut state = state(false, 10_000);
        state.track_id = "a".into();
        state.lyrics = Lyrics::Found(Some(Service::NetEase));
        (state.meaning, state.translated_to) = (Some("id"), Some("id"));
        for (_, line) in &mut state.lines {
            line.meaning = Some(format!("arti {}", line.text));
        }
        state
    }

    #[test]
    fn lyrics_being_edited_are_shown_before_they_are_saved() {
        let mut state = translated();
        let edited = vec![(10_000, line("baru")), (30_000, line("b"))];
        state.preview("lagu lain", edited.clone());
        assert_eq!(text(&state, 0).as_deref(), Some("a"));
        state.preview("a", edited);
        assert_eq!(text(&state, 0).as_deref(), Some("baru"));
        let meanings = state.lines.iter().map(|(_, line)| line.meaning.as_deref());
        assert_eq!(meanings.collect::<Vec<_>>(), [None, Some("arti b")]);
        assert_eq!(state.translated_to, Some("id"), "tidak diterjemahkan lagi");

        state.preview("a", vec![(9_000, line("lain lagi"))]);
        assert_eq!(text(&state, 0).as_deref(), Some("lain lagi"));
        for _ in 0..2 {
            state.end_preview();
            assert_eq!(text(&state, 0).as_deref(), Some("a"), "yang tersimpan");
            assert_eq!(state.lines[0].1.meaning.as_deref(), Some("arti a"));
            assert_eq!(state.lyrics, Lyrics::Found(Some(Service::NetEase)));
        }
    }

    /// Notch yang terbuka hanya menampilkan lirik yang ditemukan.
    #[test]
    fn a_song_without_lyrics_shows_the_ones_being_written() {
        let mut state = translated();
        (state.lyrics, state.lines) = (Lyrics::NotFound, Vec::new());
        state.preview("a", vec![(1_000, line("baru"))]);
        assert_eq!(state.lyrics, Lyrics::Found(None));
        state.preview("a", Vec::new());
        assert_eq!(state.lyrics, Lyrics::NotFound);
        state.end_preview();
        assert_eq!((state.lyrics, state.lines.len()), (Lyrics::NotFound, 0));
    }

    #[test]
    fn a_lost_connection_leaves_the_lyrics_being_written() {
        let mut state = translated();
        (state.lyrics, state.lines) = (Lyrics::Searching, Vec::new());
        state.preview("a", vec![(1_000, line("baru"))]);
        assert_eq!(state.saved_lyrics(), Lyrics::Searching);
        state.set_lyrics(Lyrics::Offline);
        assert_eq!(state.lyrics, Lyrics::Found(None));
        assert_eq!(state.saved_lyrics(), Lyrics::Offline);
        state.end_preview();
        assert_eq!(state.lyrics, Lyrics::Offline);
        state.set_lyrics(Lyrics::NotFound);
        assert_eq!(state.saved_lyrics(), Lyrics::NotFound);
    }

    #[test]
    fn newly_loaded_lyrics_end_the_preview() {
        let mut state = translated();
        state.preview("a", vec![(9_000, line("baru"))]);
        let before = state.revision();
        let shared = Mutex::new(state);
        show_lyrics("a", "[00:10.00]dimuat", &shared);
        let mut state = shared.into_inner().unwrap();
        assert_ne!(state.revision(), before);
        state.end_preview();
        assert_eq!(text(&state, 0).as_deref(), Some("dimuat"));

        state.preview("a", vec![(9_000, line("baru"))]);
        let before = state.revision();
        state.reload();
        assert_ne!(state.revision(), before);
        state.end_preview();
        assert_eq!(text(&state, 0), None, "sedang dicari lagi");
    }

    #[test]
    fn meanings_found_during_a_preview_are_kept() {
        let mut state = translated();
        for (_, line) in &mut state.lines {
            line.meaning = None;
        }
        state.preview("a", vec![(9_000, line("baru")), (30_000, line("b"))]);
        state.lines[1].1.meaning = Some("arti b".into());
        state.end_preview();
        assert_eq!(state.lines[2].1.meaning.as_deref(), Some("arti b"));
    }

    #[test]
    fn another_language_during_a_preview_replaces_all_meanings() {
        let mut state = translated();
        state.preview("a", vec![(10_000, line("baru"))]);
        state.meaning = Some("en");
        let shared = Arc::new(Mutex::new(state));
        translate(&shared, &FakePlatform, Path::new(""));
        let mut state = shared.lock().unwrap();
        state.end_preview();
        assert_eq!(text(&state, 0).as_deref(), Some("a"));
        assert_eq!(state.lines[0].1.meaning, None, "bahasa yang lama");
        assert_eq!(state.translated_to, None, "diterjemahkan lagi");
    }

    #[test]
    fn artwork_of_the_previous_song_is_not_shown() {
        let mut state = state(true, 0);
        let artwork = |url: &str| {
            Some(Arc::new(Artwork {
                url: url.into(),
                data: Vec::new(),
            }))
        };
        state.artwork = artwork("sampul-lama");
        assert!(state.artwork().is_none());
        state.artwork = artwork("sampul-a");
        assert!(state.artwork().is_some());
    }

    #[test]
    fn positive_offset_shows_lines_sooner() {
        let state = state(false, 29_900);
        assert_eq!(text(&state, 0), None);
        assert_eq!(text(&state, 100).as_deref(), Some("b"));
    }

    #[test]
    fn progress_covers_the_current_line() {
        let lines = [(10_000, line("a")), (14_000, line("b"))];
        assert_eq!(progress(&lines, 5_000), 0.0);
        assert_eq!(progress(&lines, 11_000), 0.25);
        assert_eq!(progress(&lines, 14_000), 0.0);
        assert_eq!(
            progress(&lines, 14_000 + LONGEST_LINE_MS),
            1.0,
            "baris terakhir"
        );
        assert_eq!(progress(&lines, 60_000), 1.0);
    }

    #[test]
    fn upcoming_lines_follow_the_current_one() {
        let lines = [
            (10_000, line("a")),
            (14_000, line("b")),
            (18_000, line("")),
            (21_000, line("c")),
            (25_000, line("")),
            (40_000, line("d")),
        ];
        // Teks di setiap slot, dipisah spasi; "-" berarti tidak ada baris yang sedang dinyanyikan.
        let at = |position, next_lines| {
            let shown = visible(&lines, position, next_lines);
            let current = shown.first().is_some_and(|shown| shown.slot == 0);
            let texts = shown.iter().map(|shown| shown.line.text.as_str());
            let prefix = (!current).then_some("-");
            prefix
                .into_iter()
                .chain(texts)
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(at(10_000, 0), "a");
        assert_eq!(at(10_000, 1), "a b");
        assert_eq!(at(10_000, 2), "a b c", "jeda pendek dilewati");
        assert_eq!(at(10_000, 3), "a b c", "jeda panjang tidak dilewati");
        assert_eq!(at(18_500, 1), "- c", "aba-aba selama jeda pendek");
        assert_eq!(at(21_000, 1), "c");
        assert_eq!(at(30_000, 1), "-", "bagian instrumental");
        assert_eq!(at(35_000, 1), "- d", "aba-aba sebelum mulai lagi");
        assert_eq!(at(4_000, 2), "-", "intro");
        assert_eq!(at(5_000, 2), "- a b");
        assert_eq!(at(99_000, 2), "d", "setelah baris terakhir");
    }
}
