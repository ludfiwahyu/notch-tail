//! Editor lirik: lagu yang liriknya diedit, pencarian di semua layanan, dan penyimpanannya.
//!
//! Kotak teksnya milik setiap platform. Isinya dikirim ke sini, dan yang harus diubah di sana
//! dikembalikan. Letak di dalam teksnya memakai satuan UTF-16.

pub mod page;

use std::mem;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use super::lrc;
use super::search::{self, Candidate, Service};
use crate::features::music::sync::{self, Lyrics};
use crate::features::music::{Command, Playback, Track};
use crate::strings::Strings;
use crate::utils::time;

/// Geseran semua waktu, dari yang membuat lirik muncul lebih cepat.
pub const SHIFTS_MS: [i64; 4] = [-500, -100, 100, 500];

type Found = (Service, Result<Vec<Candidate>, ureq::Error>);
type Downloaded = Result<Option<String>, ureq::Error>;

/// Yang harus dipasang di kotak teks dan daftar hasilnya.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// Lagu lain sedang diedit. Judul dan artisnya menjadi isi kolom pencarian.
    pub track: Option<Track>,
    /// Isi yang baru dimuat. Tidak bisa di-undo.
    pub loaded: Option<String>,
    /// Isi dari hasil yang dipilih, yang bisa di-undo seperti ketikan.
    pub picked: Option<String>,
    /// Daftar hasilnya berubah.
    pub results: bool,
}

/// Satu hasil pencarian: judulnya, lalu durasi, layanan, dan artisnya.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub title: String,
    pub details: String,
}

/// Yang tertulis di sekitar kotak teksnya.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Lagu yang diedit, dan durasinya di dalam kurung.
    pub song: String,
    pub duration: String,
    /// Kabar terakhir, dan jumlah barisnya.
    pub status: String,
    pub search_status: String,
    pub results: Rc<[Row]>,
    pub chosen: Option<usize>,
    /// Posisi lagunya. Kosong bila lagu lain yang diputar.
    pub position: String,
    /// Pemutarnya sedang memutar lagu itu.
    pub playing: bool,
    /// Lagu yang diedit adalah lagu di pemutar.
    pub is_current: bool,
    /// Ada perubahan yang belum disimpan.
    pub is_edited: bool,
}

pub struct Draft {
    text: &'static Strings,
    sync: Arc<Mutex<sync::State>>,
    /// Dikirim ke pemutar oleh thread background.
    commands: Sender<Command>,
    cache_dir: PathBuf,

    /// Lagu yang liriknya sedang diedit.
    track: Option<Track>,
    /// Lagu itu masih di pemutar.
    is_current: bool,
    /// Lirik lagu itu masih dicari di background.
    is_loading: bool,
    offset_ms: i64,
    /// Isi kotak teks saat terakhir dimuat atau disimpan.
    saved: String,
    /// Isi kotak teks saat kabarnya ditulis.
    described: String,
    /// Kabar terakhir untuk pengguna, sampai teksnya berubah.
    message: &'static str,

    /// Hasil dari setiap layanan selama pencarian berjalan.
    found: Option<Receiver<Found>>,
    /// Judul dan artis yang dicari.
    wanted: Option<Track>,
    candidates: Vec<Candidate>,
    rows: Rc<[Row]>,
    failed: Vec<Service>,
    search_status: String,
    /// Isi `rows` berubah sejak `follow` terakhir.
    has_new_rows: bool,
    chosen: Option<Candidate>,
    /// Lirik hasil yang dipilih, selama masih diambil.
    download: Option<Receiver<Downloaded>>,
    /// Hasil yang ternyata tidak punya lirik.
    empty: Vec<Candidate>,
    /// Teks dari hasil yang dipilih, untuk mengetahui apakah pengguna mengubahnya.
    picked: Option<(Service, String)>,
}

impl Draft {
    pub fn new(
        text: &'static Strings,
        sync: Arc<Mutex<sync::State>>,
        commands: Sender<Command>,
        cache_dir: PathBuf,
    ) -> Self {
        Self {
            text,
            sync,
            commands,
            cache_dir,
            track: None,
            is_current: false,
            is_loading: false,
            offset_ms: 0,
            saved: String::new(),
            described: String::new(),
            message: "",
            found: None,
            wanted: None,
            candidates: Vec::new(),
            rows: Rc::default(),
            failed: Vec::new(),
            search_status: String::new(),
            has_new_rows: false,
            chosen: None,
            download: None,
            empty: Vec::new(),
            picked: None,
        }
    }

    /// Dipanggil tiap tick dengan isi kotak teksnya. Mengikuti lagu yang sedang diputar, kecuali
    /// masih ada perubahan yang belum disimpan.
    pub fn follow(
        &mut self,
        current: &str,
        playback: Option<&Playback>,
        lyrics: Lyrics,
        offset_ms: i64,
    ) -> Changes {
        self.offset_ms = offset_ms;
        // Tidak semua platform memberi tahu saat teksnya berubah, misalnya setelah di-undo.
        if current != self.described {
            self.say("", current);
        }
        self.receive_candidates();
        let picked = self.receive_lyrics(current);
        let mut changes = Changes {
            picked,
            results: mem::take(&mut self.has_new_rows),
            ..Changes::default()
        };
        let is_loading = matches!(lyrics, Lyrics::Searching | Lyrics::Offline);
        let mut is_current = self.current(playback).is_some();
        if let Some(playback) = playback
            && changes.picked.is_none()
            && !self.is_edited(current)
            && (!is_current || self.is_loading != is_loading)
        {
            self.is_loading = is_loading;
            self.load(&playback.track, current, &mut changes);
            is_current = true;
        }
        self.is_current = is_current;
        changes
    }

    /// Lagu di pemutar, bila lirik lagu itu yang sedang diedit.
    fn current<'a>(&self, playback: Option<&'a Playback>) -> Option<&'a Playback> {
        playback.filter(|playback| self.is_editing(&playback.track.id))
    }

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.track
            .as_ref()
            .is_some_and(|track| track.id == track_id)
    }

    pub fn is_edited(&self, current: &str) -> bool {
        current != self.saved
    }

    /// Isi kotak teksnya tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    pub fn discard(&mut self, current: &str) {
        self.saved = current.to_string();
    }

    fn load(&mut self, track: &Track, current: &str, changes: &mut Changes) {
        let lrc = lrc::saved(&self.cache_dir, &track.id).unwrap_or_default();
        let text = lrc::editable(&lrc);
        let is_new = !self.is_editing(&track.id);
        if is_new || text != current {
            changes.loaded = Some(text.clone());
        }
        self.say("", &text);
        self.saved = text;
        if is_new {
            self.forget_results();
            self.wanted = None;
            self.found = None;
            self.picked = None;
            self.search_status.clear();
            self.track = Some(track.clone());
            changes.track = Some(track.clone());
            changes.results = true;
        }
    }

    pub fn save(&mut self, current: &str) {
        let Some(id) = self.track.as_ref().map(|track| track.id.clone()) else {
            return;
        };
        let picked = self.picked.as_ref().filter(|(_, text)| text == current);
        let lrc = lrc::tagged(picked.map(|(service, _)| *service), current);
        let message = match sync::save_lyrics(id, lrc, &self.sync, &self.cache_dir) {
            Ok(()) => {
                self.saved = current.to_string();
                match lrc::count(current) {
                    (0, _) => self.text.saved_empty,
                    (lines, untimed) if lines == untimed => self.text.saved_untimed,
                    _ => self.text.saved,
                }
            }
            Err(error) => {
                eprintln!("gagal menyimpan lirik: {error}");
                self.text.save_failed
            }
        };
        self.say(message, current);
    }

    fn say(&mut self, message: &'static str, current: &str) {
        self.message = message;
        self.described = current.to_string();
    }

    // Waktu setiap barisnya.

    /// Memutar lagunya dari waktu di baris tempat kursor teksnya berada.
    pub fn play_from(&mut self, current: &str, cursor: usize) {
        let (_, line) = line_at(current, cursor);
        let Some(time) = lrc::time_of(line) else {
            self.say(self.text.line_without_time, current);
            return;
        };
        let playing = {
            let mut state = self.sync.lock().unwrap();
            state.seek(time);
            state.playback().is_some_and(|playback| playback.playing)
        };
        self.send(Command::Seek(time));
        if !playing {
            self.send(Command::PlayPause);
        }
    }

    fn send(&self, command: Command) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.commands.send(command);
    }

    /// Letak baris di `cursor`, dan penggantinya dengan posisi lagunya sekarang, supaya muncul di
    /// notch tepat saat ini.
    pub fn stamped(&self, current: &str, cursor: usize) -> Option<(Range<usize>, String)> {
        let state = self.sync.lock().unwrap();
        let position = state.playback()?.position_ms();
        let (range, line) = line_at(current, cursor);
        Some((range, lrc::stamp(line, position + self.offset_ms)))
    }

    // Pencariannya.

    /// Mencari di semua layanan. Hasilnya datang di `follow`.
    pub fn search(&mut self, name: &str, artist: &str) {
        let (name, artist) = (name.trim(), artist.trim());
        let Some(mut wanted) = self.track.clone().filter(|_| !name.is_empty()) else {
            return;
        };
        (wanted.name, wanted.artist) = (name.to_string(), artist.to_string());
        let query = search::query(&wanted);
        let (sender, receiver) = mpsc::channel();
        for service in Service::ALL {
            let (sender, query) = (sender.clone(), query.clone());
            // Penerimanya hilang bila pencarian baru dimulai.
            thread::spawn(move || sender.send((service, service.search(&query))));
        }
        self.forget_results();
        self.found = Some(receiver);
        self.wanted = Some(wanted);
        self.search_status = self.text.searching.to_string();
    }

    fn forget_results(&mut self) {
        self.candidates.clear();
        self.rows = Rc::default();
        self.failed.clear();
        self.chosen = None;
        self.download = None;
        self.empty.clear();
    }

    fn receive_candidates(&mut self) {
        let (Some(receiver), Some(wanted)) = (&self.found, &self.wanted) else {
            return;
        };
        let mut has_changed = false;
        let is_done = loop {
            match receiver.try_recv() {
                Ok((_, Ok(candidates))) => self.candidates.extend(candidates),
                Ok((service, Err(error))) => {
                    eprintln!("{service} gagal: {error}");
                    self.failed.push(service);
                }
                Err(error) => break error == mpsc::TryRecvError::Disconnected,
            }
            has_changed = true;
        };
        if has_changed {
            search::rank(&mut self.candidates, wanted);
            self.fill_rows();
        }
        if is_done {
            self.found = None;
            self.search_status = match self.candidates.len() {
                0 => self.text.no_results.to_string(),
                count => format!("{count} {}", self.text.results),
            };
            for service in &self.failed {
                self.search_status += &format!(", {service} {}", self.text.unreachable);
            }
        }
    }

    fn fill_rows(&mut self) {
        let row = |candidate| self.describe(candidate);
        self.rows = self.candidates.iter().map(row).collect();
        self.has_new_rows = true;
    }

    fn describe(&self, candidate: &Candidate) -> Row {
        let text = self.text;
        let duration = time::clock(candidate.duration_ms);
        let details = format!("{duration}, {}, {}", candidate.service, candidate.artist);
        let details = if self.download.is_some() && self.chosen.as_ref() == Some(candidate) {
            text.fetching.to_string()
        } else if self.empty.contains(candidate) {
            format!("{}, {details}", text.no_lyrics)
        } else if candidate.is_unsynced() {
            format!("{}, {details}", text.no_times)
        } else {
            details
        };
        Row {
            title: candidate.title.clone(),
            details,
        }
    }

    /// Mengambil lirik hasil ke-`index`, yang datang di `follow`. Hasil yang sama boleh dipilih lagi
    /// setelah gagal diambil, atau setelah teksnya diubah.
    pub fn choose(&mut self, index: usize) {
        let Some(candidate) = self.candidates.get(index).cloned() else {
            return;
        };
        let picked = self.picked.as_ref().map(|(_, text)| text);
        let is_done = self.download.is_some() || picked == Some(&self.described);
        if is_done && self.chosen.as_ref() == Some(&candidate) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.download = Some(receiver);
        self.chosen = Some(candidate.clone());
        self.fill_rows();
        thread::spawn(move || sender.send(candidate.download()));
    }

    /// Letak hasil yang dipilih di daftarnya.
    pub fn chosen(&self) -> Option<usize> {
        let chosen = self.chosen.as_ref()?;
        self.candidates
            .iter()
            .position(|candidate| candidate == chosen)
    }

    fn receive_lyrics(&mut self, current: &str) -> Option<String> {
        let received = self.download.as_ref()?.try_recv().ok()?;
        self.download = None;
        let chosen = self.chosen.clone()?;
        let picked = match received {
            Ok(Some(lrc)) => {
                let text = lrc::editable(&lrc);
                let message = if text == current {
                    self.text.same_lyrics
                } else if text == self.saved {
                    ""
                } else {
                    self.text.save_to_use
                };
                self.say(message, &text);
                self.picked = Some((chosen.service, text.clone()));
                Some(text)
            }
            Ok(None) => {
                self.empty.push(chosen);
                self.say(self.text.no_lyrics_here, current);
                None
            }
            Err(error) => {
                eprintln!("gagal mengambil lirik pilihan: {error}");
                self.say(self.text.fetch_failed, current);
                None
            }
        };
        self.fill_rows();
        picked
    }

    // Tulisannya.

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn shown(&self, current: &str, playback: Option<&Playback>) -> Shown {
        let text = self.text;
        let playback = self.current(playback);
        let position = playback.map_or(String::new(), |playback| {
            let position = playback.position_ms().max(0);
            format!("{}.{}", time::clock(position), position % 1000 / 100)
        });
        let (song, duration) = self.track.as_ref().map_or_else(
            || (text.nothing_playing.to_string(), String::new()),
            |track| {
                let duration = format!("({})", time::clock(track.duration_ms));
                (format!("{} — {}", track.name, track.artist), duration)
            },
        );
        Shown {
            song,
            duration,
            status: self.status(current),
            search_status: self.search_status.clone(),
            results: Rc::clone(&self.rows),
            chosen: self.chosen(),
            position,
            playing: playback.is_some_and(|playback| playback.playing),
            is_current: self.is_current,
            is_edited: self.is_edited(current),
        }
    }

    fn status(&self, current: &str) -> String {
        let text = self.text;
        let (lines, untimed) = lrc::count(current);
        let mut status = Vec::new();
        if self.download.is_some() {
            status.push(text.fetching.to_string());
        } else if !self.message.is_empty() {
            status.push(self.message.to_string());
        } else if self.track.is_some() && !self.is_current {
            status.push(text.other_song.to_string());
        } else if self.is_loading && lines == 0 {
            status.push(text.searching.to_string());
        }
        if lines > 0 {
            let mut count = format!("{lines} {}", text.lines);
            if untimed > 0 {
                count += &format!(", {untimed} {}", text.untimed);
            }
            status.push(count);
        }
        status.join(". ")
    }
}

/// Baris tempat `position` berada, tanpa ganti barisnya.
fn line_at(text: &str, position: usize) -> (Range<usize>, &str) {
    let mut start = 0;
    for whole in text.split('\n') {
        // Teks yang ditempel bisa memakai ganti baris Windows.
        let line = whole.trim_end_matches('\r');
        let end = start + whole.encode_utf16().count();
        if position <= end {
            return (start..start + line.encode_utf16().count(), line);
        }
        start = end + 1;
    }
    let end = start.saturating_sub(1);
    (end..end, "")
}

/// Awal baris berisi pertama setelah baris di `position`, atau akhir teksnya.
pub fn next_line(text: &str, position: usize) -> usize {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if start > position && !line.trim().is_empty() {
            return start;
        }
        start += line.encode_utf16().count();
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::lyrics::search::Body;
    use crate::settings::Language;
    use std::time::{Duration, Instant};
    use std::{env, fs, process};

    const LRC: &str = "[00:01.00]satu\n[00:02.00]dua";

    fn song(id: &str) -> Playback {
        Playback {
            app: "tes".into(),
            track: Track {
                id: id.into(),
                name: "Judul".into(),
                artist: "Artis".into(),
                album: String::new(),
                duration_ms: 61_000,
                artwork_url: String::new(),
            },
            playing: false,
            shuffling: false,
            repeat: crate::features::music::Repeat::Off,
            can_repeat_one: false,
            unavailable: Vec::new(),
            volume: None,
            favorite: None,
            artwork: None,
            read_ms: 1_234,
            read_at: Instant::now(),
        }
    }

    /// Editor dengan folder sendiri, yang dihapus lagi setelah tesnya.
    struct Desk {
        draft: Draft,
        folder: PathBuf,
        commands: Receiver<Command>,
        /// Isi kotak teksnya.
        text: String,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl Desk {
        fn new() -> Self {
            let id = thread::current().id();
            let name = format!("notch-tail-editor-{}-{id:?}", process::id());
            let folder = env::temp_dir().join(name);
            let (sender, commands) = mpsc::channel();
            let text = Language::Indonesian.strings();
            Self {
                draft: Draft::new(text, Arc::default(), sender, folder.clone()),
                folder,
                commands,
                text: String::new(),
            }
        }

        fn follow(&mut self, song: Option<&Playback>, lyrics: Lyrics) -> Changes {
            let changes = self.draft.follow(&self.text, song, lyrics, 0);
            for text in [&changes.loaded, &changes.picked].into_iter().flatten() {
                self.text.clone_from(text);
            }
            changes
        }

        fn status(&self) -> String {
            self.draft.shown(&self.text, None).status
        }
    }

    #[test]
    fn follows_the_song_until_something_is_changed() {
        let mut desk = Desk::new();
        lrc::save(&desk.folder, "a", LRC).unwrap();
        let (a, b) = (song("a"), song("b"));
        let changes = desk.follow(Some(&a), Lyrics::Found(None));
        assert_eq!(changes.track.map(|track| track.id), Some("a".into()));
        assert_eq!(desk.text, LRC);
        assert_eq!(
            desk.follow(Some(&a), Lyrics::Found(None)),
            Changes::default()
        );
        let shown = desk.draft.shown(&desk.text, Some(&a));
        assert_eq!(shown.song, "Judul — Artis");
        assert_eq!(shown.duration, "(1:01)");
        assert_eq!(shown.position, "0:01.2");
        assert!(shown.is_current && !shown.is_edited);

        desk.text.push_str("\ntiga");
        assert_eq!(
            desk.follow(Some(&b), Lyrics::NotFound),
            Changes::default(),
            "perubahannya belum disimpan"
        );
        assert!(desk.draft.is_editing("a"));
        assert!(!desk.draft.shown(&desk.text, Some(&b)).is_current);
        let text = desk.text.clone();
        desk.draft.discard(&text);
        desk.follow(Some(&b), Lyrics::NotFound);
        assert!(desk.draft.is_editing("b"));
        assert_eq!(desk.text, "");
    }

    #[test]
    fn lyrics_found_later_are_loaded() {
        let mut desk = Desk::new();
        let song = song("a");
        desk.follow(Some(&song), Lyrics::Searching);
        assert_eq!(desk.text, "");
        assert_eq!(desk.status(), "Mencari lirik…");
        lrc::save(&desk.folder, "a", LRC).unwrap();
        desk.follow(Some(&song), Lyrics::Found(None));
        assert_eq!(desk.text, LRC);
        assert_eq!(desk.status(), "2 baris");
    }

    #[test]
    fn saving_tells_what_was_saved() {
        let mut desk = Desk::new();
        let song = song("a");
        desk.follow(Some(&song), Lyrics::NotFound);
        for (text, message) in [
            ("", "Tersimpan sebagai lagu tanpa lirik"),
            (LRC, "Tersimpan. 2 baris"),
            (
                "satu",
                "Tersimpan, tetapi baru tampil setelah barisnya punya waktu. 1 baris, 1 belum \
                 punya waktu",
            ),
        ] {
            desk.text = text.into();
            desk.draft.save(text);
            assert!(!desk.draft.is_edited(text));
            assert_eq!(desk.status(), message);
            let saved = lrc::saved(&desk.folder, "a").unwrap();
            assert_eq!(lrc::origin(&saved), None, "hasil edit pengguna");
            assert_eq!(lrc::editable(&saved), text);
        }
        desk.text.push('!');
        desk.follow(Some(&song), Lyrics::NotFound);
        assert_eq!(desk.status(), "1 baris, 1 belum punya waktu");
    }

    #[test]
    fn a_chosen_result_replaces_the_text_and_keeps_its_service() {
        let mut desk = Desk::new();
        let song = song("a");
        desk.follow(Some(&song), Lyrics::NotFound);
        let candidate = |body: &str| Candidate {
            service: Service::Lrclib,
            title: "Judul".into(),
            artist: "Artis".into(),
            duration_ms: 61_000,
            body: Body::Text(body.into()),
        };
        let results = [candidate(LRC), candidate("   "), candidate("tanpa waktu")];
        let (sender, receiver) = mpsc::channel();
        desk.draft.found = Some(receiver);
        desk.draft.wanted = Some(song.track.clone());
        sender.send((Service::Lrclib, Ok(results.into()))).unwrap();
        drop(sender);
        assert!(desk.follow(Some(&song), Lyrics::NotFound).results);
        let shown = desk.draft.shown("", None);
        assert_eq!(shown.search_status, "3 hasil");
        let untimed = shown.results.iter().filter(|row| {
            let details = &row.details;
            assert!(details.ends_with("1:01, LRCLIB, Artis"), "{details}");
            details.starts_with("Tanpa waktu, ")
        });
        assert_eq!(untimed.count(), 2);

        let index = |draft: &Draft, body: &str| {
            let is = |candidate: &Candidate| candidate.body == Body::Text(body.into());
            draft.candidates.iter().position(is).unwrap()
        };
        let choose = |desk: &mut Desk, body: &str| {
            let index = index(&desk.draft, body);
            desk.draft.choose(index);
            assert_eq!(desk.draft.chosen(), Some(index));
            let deadline = Instant::now() + Duration::from_secs(10);
            while desk.draft.download.is_some() {
                assert!(Instant::now() < deadline);
                desk.follow(Some(&song), Lyrics::NotFound);
            }
        };
        choose(&mut desk, LRC);
        assert_eq!(desk.text, LRC);
        choose(&mut desk, "   ");
        assert_eq!(desk.text, LRC, "tidak ada yang diganti");
        assert!(desk.status().starts_with("Hasil ini tidak punya lirik"));
        let text = desk.text.clone();
        desk.draft.save(&text);
        let saved = lrc::saved(&desk.folder, "a").unwrap();
        assert_eq!(lrc::origin(&saved), Some(Service::Lrclib));
    }

    /// Hasil pencarian yang semuanya berjudul sama.
    fn searched(desk: &mut Desk, song: &Playback, bodies: &[&str]) {
        let candidate = |body: &&str| Candidate {
            service: Service::NetEase,
            title: "Judul".into(),
            artist: "Artis".into(),
            duration_ms: 61_000,
            body: Body::Text(body.to_string()),
        };
        desk.follow(Some(song), Lyrics::NotFound);
        let (sender, receiver) = mpsc::channel();
        desk.draft.found = Some(receiver);
        desk.draft.wanted = Some(song.track.clone());
        let found = bodies.iter().map(candidate).collect();
        sender.send((Service::NetEase, Ok(found))).unwrap();
        drop(sender);
        assert!(desk.follow(Some(song), Lyrics::NotFound).results);
    }

    /// Jawaban unduhannya, menggantikan yang dari jaringan.
    fn answer(desk: &mut Desk, song: &Playback, answer: Downloaded) -> Changes {
        let (sender, receiver) = mpsc::channel();
        desk.draft.download = Some(receiver);
        sender.send(answer).unwrap();
        desk.follow(Some(song), Lyrics::NotFound)
    }

    #[test]
    fn a_result_without_lyrics_says_so_where_it_was_chosen() {
        let mut desk = Desk::new();
        let song = song("a");
        searched(&mut desk, &song, &[LRC, "[00:05.00]lain"]);
        let details = |desk: &Desk, index: usize| desk.draft.rows()[index].details.clone();
        desk.draft.choose(1);
        assert_eq!(details(&desk, 1), "Mengambil lirik…");
        assert_eq!(desk.status(), "Mengambil lirik…");
        let changes = answer(&mut desk, &song, Ok(None));
        assert!(changes.results, "barisnya ditulis ulang");
        assert_eq!(changes.picked, None);
        assert_eq!(details(&desk, 1), "Tanpa lirik, 1:01, NetEase, Artis");
        assert_eq!(details(&desk, 0), "1:01, NetEase, Artis");
        assert!(desk.status().starts_with("Hasil ini tidak punya lirik"));
    }

    #[test]
    fn a_failed_download_can_be_tried_again() {
        let mut desk = Desk::new();
        let song = song("a");
        searched(&mut desk, &song, &[LRC]);
        desk.draft.choose(0);
        answer(&mut desk, &song, Err(ureq::Error::ConnectionFailed));
        assert!(desk.status().starts_with("Liriknya gagal diambil"));
        assert_eq!(desk.draft.rows()[0].details, "1:01, NetEase, Artis");
        desk.draft.choose(0);
        assert_eq!(desk.status(), "Mengambil lirik…");
        answer(&mut desk, &song, Ok(Some(LRC.into())));
        assert_eq!(desk.text, LRC);
        assert_eq!(desk.status(), "Simpan untuk memakai lirik ini. 2 baris");

        desk.draft.choose(0);
        assert!(desk.draft.download.is_none(), "isinya sudah terpasang");
        desk.text.push('!');
        desk.follow(Some(&song), Lyrics::NotFound);
        desk.draft.choose(0);
        assert!(desk.draft.download.is_some(), "isinya sudah diubah");
        answer(&mut desk, &song, Ok(Some(LRC.into())));
        answer(&mut desk, &song, Ok(Some(LRC.into())));
        assert_eq!(desk.status(), "Isinya sama dengan yang sekarang. 2 baris");
    }

    #[test]
    fn a_line_without_a_time_cannot_be_played() {
        let mut desk = Desk::new();
        desk.text = "tanpa waktu\n[00:02.00]dua".into();
        desk.draft.play_from(&desk.text, 3);
        assert!(desk.status().starts_with("Baris ini belum punya waktu. "));
        assert!(desk.commands.try_recv().is_err());
        desk.draft.play_from(&desk.text, 12);
        let sent: Vec<_> = desk.commands.try_iter().collect();
        assert!(matches!(
            sent[..],
            [Command::Seek(2_000), Command::PlayPause]
        ));
        assert_eq!(desk.draft.stamped("dua", 0), None, "tidak ada lagu");
    }

    #[test]
    fn finds_the_next_line_to_stamp() {
        let text = "你好\n\nb\n[00:10.00]\n";
        assert_eq!(next_line(text, 0), 4, "baris kosong dilewati");
        assert_eq!(next_line(text, 4), 6, "baris jeda tidak dilewati");
        assert_eq!(next_line(text, 6), 17, "akhir teks");
        assert_eq!(next_line("a", 0), 1);
    }

    #[test]
    fn finds_the_line_under_the_cursor() {
        let text = "你好\n\nb\n";
        assert_eq!(line_at(text, 0), (0..2, "你好"));
        assert_eq!(line_at(text, 2), (0..2, "你好"), "di akhir barisnya");
        assert_eq!(line_at(text, 3), (3..3, ""));
        assert_eq!(line_at(text, 5), (4..5, "b"));
        assert_eq!(line_at(text, 6), (6..6, ""), "setelah baris terakhir");
        assert_eq!(line_at(text, 90), (6..6, ""));
        assert_eq!(line_at("", 0), (0..0, ""));
        assert_eq!(line_at("a\r\nb", 2), (0..1, "a"), "ganti baris Windows");
        assert_eq!(line_at("a\r\nb", 3), (3..4, "b"));
    }
}
