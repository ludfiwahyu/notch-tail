//! Editor lirik: lagu yang liriknya diedit, pencarian di semua layanan, dan penyimpanannya.
//!
//! Barisnya ada di `sheet`, tampilannya di `page`, dan hubungannya dengan jendela di setiap platform
//! di `host`. Setiap perubahan langsung terlihat di notch, tetapi baru dipakai seterusnya setelah
//! disimpan.

pub mod host;
pub mod page;
pub mod sheet;

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use super::search::{self, Candidate, Service};
use super::{lrc, pinyin};
use crate::features::lyrics::Line;
use crate::features::music::sync::{self, Lyrics};
use crate::features::music::{Command, Playback, Track};
use crate::strings::Strings;
use crate::utils::time;
use page::Action;
use sheet::{Origin, Sheet};

/// Geseran waktu, dari yang membuat lirik muncul lebih cepat.
pub const SHIFTS_MS: [i64; 4] = [-500, -100, 100, 500];

type Found = (Service, Result<Vec<Candidate>, ureq::Error>);
type Downloaded = Result<Option<String>, ureq::Error>;

/// Satu hasil pencarian: judulnya, lalu durasi, layanan, dan artisnya.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub details: String,
}

/// Satu baris lirik di editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verse {
    pub time: Option<i64>,
    pub text: String,
    pub pinyin: Option<String>,
    /// Ikut tampil di notch, tidak seperti kredit dan baris yang belum punya waktu.
    pub is_shown: bool,
    /// Waktunya lebih awal daripada sebuah baris di atasnya.
    pub is_early: bool,
}

/// Keadaan lirik yang sedang dibuka.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mark {
    /// Tidak ada liriknya.
    #[default]
    Nothing,
    Saved,
    Unsaved,
    /// Lirik lain sedang diambil.
    Busy,
}

/// Yang tertulis di jendelanya.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Lagu yang diedit, dan durasinya di dalam kurung.
    pub song: String,
    pub duration: String,
    /// Lirik mana yang sedang dibuka, dan keadaannya.
    pub opened: String,
    pub mark: Mark,
    /// Kabar terakhir, dan jumlah barisnya.
    pub status: String,

    pub search_status: String,
    pub results: Rc<[Row]>,
    /// Hasil yang terakhir dipilih, dan yang liriknya sedang dibuka.
    pub chosen: Option<usize>,
    pub open: Option<usize>,

    pub verses: Rc<[Verse]>,
    /// Baris yang sedang diedit, dan yang sedang dinyanyikan.
    pub selected: Option<usize>,
    pub current: Option<usize>,
    /// Geseran semua baris sejak liriknya dibuka atau disimpan, dalam milidetik.
    pub shifted: i64,
    /// Berganti setiap kali lirik lain dibuka.
    pub edition: u64,

    /// Posisi lagunya. Kosong bila lagu lain yang diputar.
    pub position: String,
    /// Pemutarnya sedang memutar lagu itu.
    pub playing: bool,
    pub has_song: bool,
    /// Lagu yang diedit adalah lagu di pemutar.
    pub is_current: bool,
    /// Ada perubahan yang belum disimpan.
    pub is_edited: bool,
    /// Lirik dari hasil yang dipilih masih diambil.
    pub is_fetching: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

pub struct Draft {
    text: &'static Strings,
    sync: Arc<Mutex<sync::State>>,
    /// Dikirim ke pemutar oleh thread background.
    commands: Sender<Command>,
    cache_dir: PathBuf,
    offset_ms: i64,

    /// Lagu yang liriknya sedang diedit.
    track: Option<Track>,
    sheet: Sheet,
    /// Baris yang isinya ada di kotak teks, dan isinya.
    typed: Option<(usize, String)>,
    /// Isi `sheet` saat terakhir dimuat atau disimpan, dan layanan asalnya.
    saved: String,
    saved_from: Option<Service>,
    /// `State::revision` saat terakhir dimuat.
    loaded: u64,
    edition: u64,
    /// Kabar terakhir untuk pengguna, sampai isinya berubah atau tombol lain ditekan.
    message: &'static str,

    /// `Sheet::version` saat ketiga isi di bawahnya disusun.
    prepared: Option<u64>,
    /// Yang akan tampil di notch.
    lines: Vec<(i64, Line)>,
    verses: Rc<[Verse]>,
    rows: Rc<[Row]>,
    /// `Sheet::version` dan `State::revision` saat terakhir ditampilkan di notch sebelum disimpan.
    previewed: Option<(u64, u64)>,

    /// Hasil dari setiap layanan selama pencarian berjalan.
    found: Option<Receiver<Found>>,
    /// Judul dan artis yang dicari.
    wanted: Option<Track>,
    candidates: Vec<Candidate>,
    failed: Vec<Service>,
    search_status: String,
    /// Hasil yang terakhir dipilih.
    chosen: Option<Rc<Candidate>>,
    /// Liriknya, selama masih diambil.
    download: Option<Receiver<Downloaded>>,
    /// Hasil yang ternyata tidak punya lirik.
    empty: Vec<Rc<Candidate>>,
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
            offset_ms: 0,
            track: None,
            sheet: Sheet::default(),
            typed: None,
            saved: String::new(),
            saved_from: None,
            loaded: 0,
            edition: 0,
            message: "",
            prepared: None,
            lines: Vec::new(),
            verses: Rc::default(),
            rows: Rc::default(),
            previewed: None,
            found: None,
            wanted: None,
            candidates: Vec::new(),
            failed: Vec::new(),
            search_status: String::new(),
            chosen: None,
            download: None,
            empty: Vec::new(),
        }
    }

    // Lagunya.

    /// Dipanggil tiap tick. Mengikuti lagu yang sedang diputar, kecuali masih ada perubahan yang
    /// belum disimpan. Lagu yang baru dibuka dikembalikan, untuk isi kolom pencariannya.
    pub fn follow(&mut self, offset_ms: i64) -> Option<Track> {
        self.offset_ms = offset_ms;
        self.receive_candidates();
        self.receive_lyrics();
        let opened = self.follow_song();
        self.preview();
        opened
    }

    fn follow_song(&mut self) -> Option<Track> {
        let (track, revision) = {
            let state = self.sync.lock().unwrap();
            (state.playback()?.track.clone(), state.revision())
        };
        let is_new = !self.is_editing(&track.id);
        if self.is_edited() || !is_new && self.loaded == revision {
            return None;
        }
        self.loaded = revision;
        if is_new {
            self.forget_results();
            self.wanted = None;
            self.found = None;
            self.search_status.clear();
            self.sheet.open("", Origin::Saved);
            self.edition += 1;
            self.message = "";
            self.track = Some(track.clone());
        }
        self.load();
        is_new.then_some(track)
    }

    /// Membuka lirik yang tersimpan, kecuali isinya memang sudah itu.
    fn load(&mut self) {
        let lrc = self.read();
        let rows = lrc::rows(&lrc);
        self.saved = lrc::written(rows.iter().map(|(time, text)| (*time, text.as_str())));
        if self.saved != self.sheet.lrc() {
            self.sheet.open(&lrc, Origin::Saved);
            self.edition += 1;
            self.message = "";
        }
    }

    /// Lirik yang tersimpan untuk lagu ini.
    fn read(&mut self) -> String {
        let track = self.track.as_ref();
        let lrc = track.and_then(|track| lrc::saved(&self.cache_dir, &track.id));
        let lrc = lrc.unwrap_or_default();
        self.saved_from = lrc::origin(&lrc);
        lrc
    }

    /// Lagu di pemutar, bila lirik lagu itu yang sedang diedit.
    fn playback(&self) -> Option<Playback> {
        let state = self.sync.lock().unwrap();
        let playback = state.playback()?;
        self.is_editing(&playback.track.id)
            .then(|| playback.clone())
    }

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.track
            .as_ref()
            .is_some_and(|track| track.id == track_id)
    }

    /// Ada perubahan yang belum disimpan.
    pub fn is_edited(&self) -> bool {
        self.sheet.lrc() != self.saved
    }

    // Yang dilakukan pengguna.

    /// Menjalankan yang diminta pengguna. Yang dikembalikan diurus platformnya.
    pub fn perform(&mut self, action: Action) -> Option<Action> {
        self.message = "";
        match action {
            Action::Close | Action::Search | Action::Paste | Action::Copy | Action::Refetch => {
                return Some(action);
            }
            Action::Choose(index) => self.choose(index),
            Action::PlayPause => self.send(Command::PlayPause),
            Action::PlayFrom(index) => self.play_from(index),
            Action::Select(index) => self.sheet.select(index),
            Action::Stamp => {
                // Supaya muncul di notch tepat saat ini.
                if let Some(playback) = self.playback() {
                    self.sheet.stamp(playback.position_ms() + self.offset_ms);
                }
            }
            Action::ShiftLine(change_ms) => self.sheet.shift(change_ms),
            Action::ShiftAll(change_ms) => self.sheet.shift_all(change_ms),
            Action::Add => self.sheet.add(),
            Action::Delete => self.sheet.delete(),
            Action::Break(at) => self.sheet.break_line(at),
            Action::Join => self.sheet.join(),
            Action::Undo => self.travel(Sheet::undo),
            Action::Redo => self.travel(Sheet::redo),
            Action::Revert => {
                let lrc = self.read();
                self.replace(&lrc, Origin::Saved);
                self.saved = self.sheet.lrc();
            }
            Action::Save => self.save(),
        }
        None
    }

    /// Mengurungkan atau mengulang satu perubahan, yang bisa membawa lirik lain.
    fn travel(&mut self, change: fn(&mut Sheet)) {
        let before = self.sheet.origin().clone();
        change(&mut self.sheet);
        if *self.sheet.origin() != before {
            self.edition += 1;
        }
    }

    /// Membuka lirik lain, yang bisa diurungkan.
    fn replace(&mut self, lrc: &str, origin: Origin) {
        self.message = self.text.same_lyrics;
        if self.sheet.replace(lrc, origin) {
            self.edition += 1;
            self.message = "";
        }
    }

    /// Mengganti semua liriknya dengan isi papan klip.
    pub fn paste(&mut self, text: &str) {
        if lrc::rows(text).is_empty() {
            self.message = self.text.nothing_to_paste;
        } else {
            self.replace(text, Origin::Pasted);
        }
    }

    /// Semua liriknya, untuk papan klip.
    pub fn lrc(&self) -> String {
        self.sheet.lrc()
    }

    /// Liriknya sudah ada di papan klip.
    pub fn did_copy(&mut self) {
        self.message = self.text.copied;
    }

    /// Menaruh beberapa baris di bawah baris yang dipilih.
    pub fn insert(&mut self, text: &str) {
        self.sheet.paste(text);
        self.message = "";
    }

    /// Kotak teksnya diketik.
    pub fn type_text(&mut self, text: &str) {
        let before = self.sheet.version();
        self.sheet.type_text(text);
        if self.sheet.version() != before {
            self.message = "";
        }
        let selected = self.sheet.selected();
        self.typed = selected.map(|index| (index, text.to_string()));
    }

    /// Isi kotak teks barisnya bila harus diganti, dan letak kursornya dalam UTF-16.
    pub fn line_to_load(&mut self) -> Option<(String, usize)> {
        let cursor = self.sheet.take_cursor();
        let line = self.sheet.selected().and_then(|index| {
            let text = self.sheet.lines().get(index)?.text.clone();
            Some((index, text))
        });
        if line == self.typed && cursor.is_none() {
            return None;
        }
        self.typed.clone_from(&line);
        let (_, text) = line?;
        let cursor = cursor.unwrap_or_else(|| text.encode_utf16().count());
        Some((text, cursor))
    }

    /// Memutar lagunya dari saat baris itu muncul di notch.
    fn play_from(&mut self, index: usize) {
        let Some(playback) = self.playback() else {
            return;
        };
        let Some(time) = self.sheet.time(index) else {
            self.message = self.text.line_without_time;
            return;
        };
        let position = (time - self.offset_ms).max(0);
        self.sync.lock().unwrap().seek(position);
        self.send(Command::Seek(position));
        if !playback.playing {
            self.send(Command::PlayPause);
        }
    }

    fn send(&self, command: Command) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.commands.send(command);
    }

    // Menyimpannya.

    pub fn save(&mut self) {
        let Some(id) = self.track.as_ref().map(|track| track.id.clone()) else {
            return;
        };
        let from = match self.sheet.origin() {
            Origin::Found(candidate) if self.sheet.is_original() => Some(candidate.service),
            _ => None,
        };
        let text = self.sheet.lrc();
        let lrc = lrc::tagged(from, &text);
        self.message = match sync::save_lyrics(id, lrc, &self.sync, &self.cache_dir) {
            Ok(()) => {
                (self.saved, self.saved_from) = (text, from);
                self.sheet.settle();
                // Yang tampil di notch sudah sama, dan dimuat ulang di background.
                self.previewed = None;
                match self.count() {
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
    }

    /// Membuang perubahan yang belum disimpan. Dipanggil juga saat jendelanya ditutup.
    pub fn discard(&mut self) {
        self.load();
        self.sheet.select(None);
        self.end_preview();
    }

    /// Menampilkan perubahan yang belum disimpan di notch.
    fn preview(&mut self) {
        if !self.is_edited() {
            self.end_preview();
            return;
        }
        self.prepare();
        let Some(track) = &self.track else {
            return;
        };
        let mut state = self.sync.lock().unwrap();
        let wanted = Some((self.sheet.version(), state.revision()));
        if self.previewed != wanted {
            self.previewed = wanted;
            state.preview(&track.id, self.lines.clone());
        }
    }

    fn end_preview(&mut self) {
        if self.previewed.take().is_some() {
            self.sync.lock().unwrap().end_preview();
        }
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
    }

    fn describe(&self, candidate: &Candidate) -> Row {
        let text = self.text;
        let duration = time::clock(candidate.duration_ms);
        let details = format!("{duration}, {}, {}", candidate.service, candidate.artist);
        let details = if self.download.is_some() && self.chosen.as_deref() == Some(candidate) {
            text.fetching.to_string()
        } else if self.is_open(candidate) {
            format!("{}, {details}", text.opened)
        } else if self.empty.iter().any(|empty| **empty == *candidate) {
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

    /// Lirik hasil itu sedang dibuka, walaupun sudah diubah.
    fn is_open(&self, candidate: &Candidate) -> bool {
        matches!(self.sheet.origin(), Origin::Found(open) if **open == *candidate)
    }

    /// Mengambil lirik hasil ke-`index`, yang datang di `follow`. Hasil yang sama boleh dipilih lagi
    /// setelah gagal diambil, atau setelah isinya diubah.
    fn choose(&mut self, index: usize) {
        let Some(candidate) = self.candidates.get(index).cloned() else {
            return;
        };
        if self.download.is_some() && self.chosen.as_deref() == Some(&candidate) {
            return;
        }
        self.chosen = Some(Rc::new(candidate.clone()));
        self.download = None;
        if !self.is_open(&candidate) || !self.sheet.is_original() {
            let (sender, receiver) = mpsc::channel();
            self.download = Some(receiver);
            thread::spawn(move || sender.send(download(&candidate)));
        }
        self.fill_rows();
    }

    fn receive_lyrics(&mut self) {
        let received = self.download.as_ref().map(Receiver::try_recv);
        let (Some(Ok(received)), Some(chosen)) = (received, self.chosen.clone()) else {
            return;
        };
        self.download = None;
        match received {
            Ok(Some(lrc)) => self.replace(&lrc, Origin::Found(chosen)),
            Ok(None) => {
                self.empty.push(chosen);
                self.message = self.text.no_lyrics_here;
            }
            Err(error) => {
                eprintln!("gagal mengambil lirik pilihan: {error}");
                self.message = self.text.fetch_failed;
            }
        }
        self.fill_rows();
    }

    // Tulisannya.

    /// Menyusun baris-barisnya lagi bila isinya berubah.
    fn prepare(&mut self) {
        if self.prepared == Some(self.sheet.version()) {
            return;
        }
        self.prepared = Some(self.sheet.version());
        self.lines = pinyin::annotate(lrc::parse(&self.sheet.lrc()));
        let in_notch = self.lines.iter();
        let in_notch: HashSet<_> = in_notch
            .map(|(time, line)| (*time, line.text.as_str()))
            .collect();
        let texts = self.sheet.lines().iter();
        let texts = texts.map(|line| (0, line.text.clone())).collect();
        let mut latest = 0;
        let verses = pinyin::annotate(texts).into_iter().enumerate();
        let verses = verses.map(|(index, (_, line))| {
            let time = self.sheet.time(index);
            let is_shown = time.is_some_and(|time| in_notch.contains(&(time, &line.text)));
            let is_early = time.is_some_and(|time| time < latest);
            latest = latest.max(time.unwrap_or(0));
            Verse {
                time,
                // Kredit tidak perlu dibaca.
                pinyin: line.pinyin.filter(|_| is_shown || time.is_none()),
                text: line.text,
                is_shown,
                is_early,
            }
        });
        self.verses = verses.collect();
        self.fill_rows();
    }

    /// Jumlah baris yang berisi teks, dan yang belum punya waktu.
    fn count(&self) -> (usize, usize) {
        let lines = self.sheet.lines().iter().enumerate();
        let filled = lines.filter(|(_, line)| !line.text.is_empty());
        let times = filled.map(|(index, _)| self.sheet.time(index));
        times.fold((0, 0), |(lines, untimed), time| {
            (lines + 1, untimed + usize::from(time.is_none()))
        })
    }

    pub fn shown(&mut self) -> Shown {
        self.prepare();
        let text = self.text;
        let playback = self.playback();
        let position = playback.as_ref().map(|playback| playback.position_ms());
        let (song, duration) = self.track.as_ref().map_or_else(
            || (text.nothing_playing.to_string(), String::new()),
            |track| {
                let duration = format!("({})", time::clock(track.duration_ms));
                (format!("{} — {}", track.name, track.artist), duration)
            },
        );
        let (mark, opened) = self.opened();
        let index = |is: &dyn Fn(&Candidate) -> bool| self.candidates.iter().position(is);
        Shown {
            song,
            duration,
            opened,
            mark,
            status: self.status(playback.is_some()),
            search_status: self.search_status.clone(),
            results: Rc::clone(&self.rows),
            chosen: index(&|candidate| self.chosen.as_deref() == Some(candidate)),
            open: index(&|candidate| self.is_open(candidate)),
            verses: Rc::clone(&self.verses),
            selected: self.sheet.selected(),
            current: position.and_then(|position| self.sung_at(position + self.offset_ms)),
            shifted: self.sheet.shifted(),
            edition: self.edition,
            position: position.map_or(String::new(), |position| {
                let position = position.max(0);
                format!("{}.{}", time::clock(position), position % 1000 / 100)
            }),
            playing: playback.as_ref().is_some_and(|playback| playback.playing),
            has_song: self.track.is_some(),
            is_current: playback.is_some(),
            is_edited: self.is_edited(),
            is_fetching: self.download.is_some(),
            can_undo: self.sheet.can_undo(),
            can_redo: self.sheet.can_redo(),
        }
    }

    /// Baris yang dinyanyikan saat itu. Urutannya di editor boleh tidak menurut waktunya.
    fn sung_at(&self, position_ms: i64) -> Option<usize> {
        let verses = self.verses.iter().enumerate();
        let sung = verses.filter(|(_, verse)| verse.is_shown);
        let sung = sung.filter_map(|(index, verse)| Some((verse.time?, index)));
        let last = sung.filter(|(time, _)| *time <= position_ms).max();
        last.map(|(_, index)| index)
    }

    /// Lirik mana yang sedang dibuka, dan keadaannya.
    fn opened(&self) -> (Mark, String) {
        let text = self.text;
        if self.track.is_none() {
            return (Mark::Nothing, String::new());
        }
        if self.download.is_some()
            && let Some(chosen) = &self.chosen
        {
            let opened = format!("{} {}", text.fetching_from, chosen.service);
            return (Mark::Busy, opened);
        }
        if !self.is_edited() {
            return match self.saved_from {
                _ if self.saved.is_empty() => (Mark::Nothing, text.no_lyrics_yet.into()),
                Some(service) => (Mark::Saved, format!("{} {service}", text.saved_from)),
                None => (Mark::Saved, text.saved_edit.into()),
            };
        }
        let is_changed = !self.sheet.is_original();
        let (opened, is_changed) = match self.sheet.origin() {
            Origin::Found(candidate) => {
                let opened = format!("{} {}", text.result_from, candidate.service);
                (opened, is_changed)
            }
            Origin::Pasted => (text.pasted_lyrics.to_string(), is_changed),
            Origin::Saved if self.saved.is_empty() => (text.new_lyrics.to_string(), false),
            Origin::Saved => (text.saved_lyrics.to_string(), true),
        };
        let state = if is_changed {
            text.changed
        } else {
            text.not_saved
        };
        (Mark::Unsaved, format!("{opened}, {state}"))
    }

    fn status(&self, is_current: bool) -> String {
        let text = self.text;
        if self.download.is_some() {
            return text.fetching.to_string();
        }
        let (lines, untimed) = self.count();
        let lyrics = self.sync.lock().unwrap().saved_lyrics();
        let message = if !self.message.is_empty() {
            self.message
        } else if self.track.is_none() {
            ""
        } else if !is_current {
            text.other_song
        } else if self.is_edited() {
            // Yang semua barisnya belum punya waktu belum terlihat.
            if self.lines.is_empty() {
                ""
            } else {
                text.save_to_keep
            }
        } else if lines == 0 && matches!(lyrics, Lyrics::Searching | Lyrics::Offline) {
            lyrics.note(text)
        } else {
            ""
        };
        let mut status = Vec::new();
        if !message.is_empty() {
            status.push(message.to_string());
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

fn download(candidate: &Candidate) -> Downloaded {
    let lrc = candidate.download()?;
    // Kamus pinyin dimuat saat pertama kali dipakai. Jendelanya tidak boleh ikut menunggu.
    if let Some(lrc) = &lrc {
        pinyin::annotate(lrc::parse(lrc));
    }
    Ok(lrc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::lyrics::search::Body;
    use crate::features::music::Repeat;
    use crate::settings::Language;
    use std::time::{Duration, Instant};
    use std::{env, fs, mem, process};

    const LRC: &str = "[00:01.00]satu\n[00:02.00]dua";

    /// Lagu yang dijeda di 1,234 detik.
    pub fn song(id: &str) -> Playback {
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
            repeat: Repeat::Off,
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
    pub struct Desk {
        draft: Draft,
        pub sync: Arc<Mutex<sync::State>>,
        pub folder: PathBuf,
        commands: Receiver<Command>,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    impl Desk {
        pub fn new() -> Self {
            let id = thread::current().id();
            let name = format!("notch-tail-editor-{}-{id:?}", process::id());
            let folder = env::temp_dir().join(name);
            let (sender, commands) = mpsc::channel();
            let text = Language::Indonesian.strings();
            let sync = Arc::<Mutex<sync::State>>::default();
            Self {
                draft: Draft::new(text, Arc::clone(&sync), sender, folder.clone()),
                sync,
                folder,
                commands,
            }
        }

        /// Editornya, untuk dipasang di sebuah jendela.
        pub fn take(&mut self) -> Draft {
            let (text, sync) = (self.draft.text, Arc::clone(&self.sync));
            let (sender, _) = mpsc::channel();
            let empty = Draft::new(text, sync, sender, PathBuf::new());
            mem::replace(&mut self.draft, empty)
        }

        /// Editor yang membuka lirik lagu `a`.
        fn with(lrc: &str) -> Self {
            let mut desk = Self::new();
            desk.play("a");
            desk.find("a", lrc);
            desk
        }

        fn play(&mut self, id: &str) -> Option<Track> {
            self.sync.lock().unwrap().play(song(id));
            self.draft.follow(0)
        }

        /// Liriknya ditemukan di background.
        fn find(&mut self, id: &str, lrc: &str) {
            let before = self.sync.lock().unwrap().revision();
            sync::save_lyrics(id.into(), lrc.into(), &self.sync, &self.folder).unwrap();
            self.wait(|state| state.revision() != before);
            self.draft.follow(0);
        }

        fn wait(&self, is_done: impl Fn(&sync::State) -> bool) {
            let started = Instant::now();
            while !is_done(&self.sync.lock().unwrap()) {
                assert!(started.elapsed() < Duration::from_secs(20));
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn perform(&mut self, action: Action) {
            assert_eq!(self.draft.perform(action), None);
            self.draft.follow(0);
        }

        /// Mengetik di baris ke-`index`.
        fn write(&mut self, index: usize, text: &str) {
            self.perform(Action::Select(Some(index)));
            self.draft.type_text(text);
            self.draft.follow(0);
        }

        /// Baris yang tampil di notch saat ini.
        fn notch(&self) -> String {
            let content = self.sync.lock().unwrap().content(0, 0);
            let lines = content.lines.into_iter().map(|shown| shown.line.text);
            lines.collect::<Vec<_>>().join("\n")
        }

        fn status(&mut self) -> String {
            self.draft.shown().status
        }

        /// Lirik yang sedang dibuka, dan apakah sudah disimpan.
        fn opened(&mut self) -> (Mark, String) {
            let shown = self.draft.shown();
            (shown.mark, shown.opened)
        }

        fn texts(&mut self) -> Vec<String> {
            let verses = self.draft.shown().verses;
            verses.iter().map(|verse| verse.text.clone()).collect()
        }

        /// Hasil pencarian yang semuanya berjudul sama.
        fn results(&mut self, bodies: &[&str]) {
            let candidate = |body: &&str| Candidate {
                service: Service::NetEase,
                title: "Judul".into(),
                artist: "Artis".into(),
                duration_ms: 61_000,
                body: Body::Text(body.to_string()),
            };
            let (sender, receiver) = mpsc::channel();
            self.draft.found = Some(receiver);
            self.draft.wanted = self.draft.track.clone();
            let found = bodies.iter().map(candidate).collect();
            sender.send((Service::NetEase, Ok(found))).unwrap();
            drop(sender);
            self.draft.follow(0);
        }

        /// Jawaban unduhannya, menggantikan yang dari jaringan.
        fn answer(&mut self, answer: Downloaded) {
            let (sender, receiver) = mpsc::channel();
            self.draft.download = Some(receiver);
            sender.send(answer).unwrap();
            self.draft.follow(0);
        }

        /// Tanpa `follow`, supaya unduhan yang sebenarnya tidak mendahului `answer`.
        fn choose(&mut self, index: usize) {
            assert_eq!(self.draft.perform(Action::Choose(index)), None);
        }

        fn pick(&mut self, index: usize, lrc: &str) {
            self.choose(index);
            self.answer(Ok(Some(lrc.into())));
        }

        fn details(&mut self, index: usize) -> String {
            self.draft.shown().results[index].details.clone()
        }
    }

    #[test]
    fn follows_the_song_until_something_is_changed() {
        let mut desk = Desk::new();
        lrc::save(&desk.folder, "a", LRC).unwrap();
        let opened = desk.play("a");
        assert_eq!(opened.map(|track| track.id), Some("a".into()));
        assert_eq!(desk.play("a"), None);
        let shown = desk.draft.shown();
        assert_eq!(shown.song, "Judul — Artis");
        assert_eq!(shown.duration, "(1:01)");
        assert_eq!(shown.position, "0:01.2");
        assert!(shown.has_song && shown.is_current && !shown.is_edited);
        assert_eq!(desk.texts(), ["satu", "dua"]);

        desk.write(1, "tiga");
        assert_eq!(desk.play("b"), None, "perubahannya belum disimpan");
        assert!(desk.draft.is_editing("a"));
        let shown = desk.draft.shown();
        assert!(!shown.is_current && shown.is_edited);
        assert_eq!((shown.position.as_str(), shown.current), ("", None));
        assert!(shown.status.starts_with("Lagu ini sudah tidak diputar. "));
        desk.draft.discard();
        assert!(desk.play("b").is_some());
        assert!(desk.draft.is_editing("b"));
        assert_eq!(desk.draft.shown().verses.len(), 0);
    }

    #[test]
    fn lyrics_found_later_are_loaded() {
        let mut desk = Desk::new();
        desk.play("a");
        assert_eq!(desk.texts(), [""; 0]);
        assert_eq!(desk.status(), "Mencari lirik…");
        let edition = desk.draft.shown().edition;
        desk.find("a", LRC);
        assert_eq!(desk.texts(), ["satu", "dua"]);
        assert_eq!(desk.status(), "2 baris");
        assert_ne!(desk.draft.shown().edition, edition);

        // Dicari lagi, tanpa yang tersimpan.
        lrc::forget(&desk.folder, "a").unwrap();
        desk.draft.discard();
        desk.sync.lock().unwrap().reload();
        desk.draft.follow(0);
        assert_eq!(desk.texts(), [""; 0]);
    }

    #[test]
    fn every_change_is_in_the_notch_right_away() {
        let mut desk = Desk::with(LRC);
        assert_eq!(desk.notch(), "satu");
        desk.write(0, "satu!");
        assert_eq!(desk.notch(), "satu!", "baris yang sedang dinyanyikan");
        desk.perform(Action::ShiftLine(500));
        assert_eq!(desk.notch(), "", "muncul lebih lambat");
        desk.perform(Action::ShiftLine(-500));
        desk.perform(Action::ShiftAll(-1_000));
        assert_eq!(desk.notch(), "dua");
        assert_eq!(desk.draft.shown().shifted, -1_000);
        desk.perform(Action::Undo);
        assert_eq!(desk.notch(), "satu!");
        assert_eq!(
            lrc::saved(&desk.folder, "a").unwrap(),
            LRC,
            "belum disimpan"
        );
        assert_eq!(
            desk.status(),
            "Sudah tampil di notch. Simpan supaya tidak hilang. 2 baris"
        );

        desk.draft.discard();
        assert_eq!(desk.notch(), "satu", "editornya ditutup");
        assert_eq!(desk.draft.shown().selected, None);
    }

    #[test]
    fn undoing_every_change_ends_the_preview() {
        let mut desk = Desk::with(LRC);
        desk.write(0, "satu!");
        desk.perform(Action::Undo);
        assert!(!desk.draft.is_edited());
        assert_eq!(desk.notch(), "satu");
        assert_eq!(
            desk.sync.lock().unwrap().lyrics,
            Lyrics::Found(Some(Service::Lrclib)),
            "bukan hasil edit"
        );
    }

    #[test]
    fn saved_changes_stay_in_the_notch() {
        let mut desk = Desk::with(LRC);
        desk.write(0, "satu!");
        let before = desk.sync.lock().unwrap().revision();
        assert_eq!(desk.draft.perform(Action::Save), None);
        desk.draft.follow(0);
        assert_eq!(desk.notch(), "satu!", "sebelum dimuat ulang");
        desk.wait(|state| state.revision() != before);
        desk.draft.follow(0);
        assert_eq!(desk.notch(), "satu!");
        let shown = desk.draft.shown();
        assert!(!shown.is_edited && shown.can_undo);
        assert_eq!(shown.selected, Some(0), "barisnya tetap dipilih");
        assert!(shown.status.starts_with("Tersimpan. "), "{}", shown.status);

        desk.perform(Action::Undo);
        assert!(desk.draft.is_edited());
        assert_eq!(desk.notch(), "satu");
        desk.draft.discard();
        assert_eq!(desk.notch(), "satu!", "yang tersimpan");
    }

    #[test]
    fn saving_tells_what_was_saved() {
        let mut desk = Desk::with("[00:09.00]lama");
        for (text, message) in [
            (
                "satu",
                "Tersimpan, tetapi baru tampil setelah barisnya punya waktu. 1 baris, 1 belum \
                 punya waktu",
            ),
            (LRC, "Tersimpan. 2 baris"),
        ] {
            desk.draft.paste(text);
            desk.perform(Action::Save);
            assert!(!desk.draft.is_edited());
            assert_eq!(desk.status(), message);
            let saved = lrc::saved(&desk.folder, "a").unwrap();
            assert_eq!(saved, lrc::tagged(None, text));
        }
        for _ in 0..2 {
            desk.perform(Action::Select(Some(0)));
            desk.perform(Action::Delete);
        }
        desk.perform(Action::Save);
        assert_eq!(desk.status(), "Tersimpan sebagai lagu tanpa lirik");
        desk.perform(Action::Undo);
        assert_eq!(
            desk.status(),
            "Sudah tampil di notch. Simpan supaya tidak hilang. 1 baris"
        );
    }

    #[test]
    fn tells_which_lyrics_are_open() {
        let mut desk = Desk::new();
        assert_eq!(desk.opened(), (Mark::Nothing, String::new()));
        desk.play("a");
        let none = (Mark::Nothing, "lagu ini belum punya lirik".to_string());
        assert_eq!(desk.opened(), none);
        desk.perform(Action::Add);
        assert_eq!(desk.opened(), none, "barisnya masih kosong");
        desk.write(0, "satu");
        let unsaved = |text: &str| (Mark::Unsaved, text.to_string());
        assert_eq!(desk.opened(), unsaved("lirik baru, belum disimpan"));
        desk.perform(Action::Save);
        let saved = |text: &str| (Mark::Saved, text.to_string());
        let edited = saved("lirik tersimpan, hasil edit sendiri");
        assert_eq!(desk.opened(), edited);

        desk.results(&[LRC, "[00:05.00]lain"]);
        desk.choose(0);
        let busy = (Mark::Busy, "mengambil hasil dari NetEase".to_string());
        assert_eq!(desk.opened(), busy);
        let shown = desk.draft.shown();
        assert!(shown.is_fetching);
        assert_eq!((shown.chosen, shown.open), (Some(0), None));
        assert_eq!(desk.texts(), ["satu"], "yang lama masih terlihat");
        let edition = shown.edition;
        desk.answer(Ok(Some(LRC.into())));
        assert_eq!(desk.opened(), unsaved("hasil dari NetEase, belum disimpan"));
        let shown = desk.draft.shown();
        assert_eq!((shown.chosen, shown.open), (Some(0), Some(0)));
        assert_ne!(shown.edition, edition);
        assert_eq!(desk.details(0), "Sedang dibuka, 1:01, NetEase, Artis");
        assert_eq!(desk.details(1), "1:01, NetEase, Artis");

        desk.perform(Action::ShiftAll(100));
        let changed = unsaved("hasil dari NetEase, sudah diubah, belum disimpan");
        assert_eq!(desk.opened(), changed);
        desk.perform(Action::Undo);
        desk.perform(Action::Save);
        assert_eq!(desk.opened(), saved("lirik tersimpan dari NetEase"));
        assert_eq!(desk.draft.shown().open, Some(0), "masih yang dibuka");
        desk.perform(Action::ShiftAll(100));
        desk.perform(Action::Save);
        assert_eq!(desk.opened(), edited);

        desk.draft.paste("[00:07.00]ditempel");
        desk.draft.follow(0);
        let pasted = unsaved("lirik yang ditempel, belum disimpan");
        assert_eq!(desk.opened(), pasted);
        assert_eq!(desk.draft.shown().open, None);
        assert_eq!(desk.details(0), "1:01, NetEase, Artis");

        desk.perform(Action::Revert);
        assert_eq!(desk.opened(), edited);
        assert_eq!(desk.texts(), ["satu", "dua"]);
        desk.write(0, "SATU");
        let changed = unsaved("lirik tersimpan, sudah diubah, belum disimpan");
        assert_eq!(desk.opened(), changed);
    }

    #[test]
    fn a_picked_result_keeps_its_service_until_it_is_changed() {
        let mut desk = Desk::with("[00:09.00]lama");
        desk.results(&["[ar:A]\n[00:01.00]satu\n\n[00:02.00] dua"]);
        desk.choose(0);
        let started = Instant::now();
        while desk.draft.shown().is_fetching {
            assert!(started.elapsed() < Duration::from_secs(20));
            desk.draft.follow(0);
        }
        assert_eq!(desk.notch(), "satu", "sudah terlihat di notch");
        desk.perform(Action::Save);
        let saved = lrc::saved(&desk.folder, "a").unwrap();
        assert_eq!(saved, lrc::tagged(Some(Service::NetEase), LRC));
        desk.write(0, "satu!");
        desk.perform(Action::Save);
        let saved = lrc::saved(&desk.folder, "a").unwrap();
        assert_eq!(lrc::origin(&saved), None, "hasil edit pengguna");
    }

    #[test]
    fn a_picked_result_can_be_undone() {
        let mut desk = Desk::with("[00:01.00]lama");
        desk.write(0, "diubah");
        desk.results(&[LRC]);
        desk.pick(0, LRC);
        let edition = desk.draft.shown().edition;
        desk.perform(Action::Undo);
        assert_eq!(
            (desk.texts(), desk.notch()),
            (vec!["diubah".into()], "diubah".into())
        );
        let shown = desk.draft.shown();
        assert_eq!((shown.chosen, shown.open), (Some(0), None));
        assert_ne!(shown.edition, edition, "daftarnya berganti");
        assert_eq!(desk.details(0), "1:01, NetEase, Artis");
        desk.perform(Action::Redo);
        assert_eq!(desk.draft.shown().open, Some(0));
    }

    #[test]
    fn results_are_listed_with_what_is_known_about_them() {
        let mut desk = Desk::with(LRC);
        desk.results(&[LRC, "   ", "tanpa waktu"]);
        let shown = desk.draft.shown();
        assert_eq!(shown.search_status, "3 hasil");
        let untimed = shown.results.iter().filter(|row| {
            let details = &row.details;
            assert!(details.ends_with("1:01, NetEase, Artis"), "{details}");
            details.starts_with("Tanpa waktu, ")
        });
        assert_eq!(untimed.count(), 2);
    }

    #[test]
    fn a_result_without_lyrics_says_so_where_it_was_chosen() {
        let mut desk = Desk::with("[00:09.00]lama");
        desk.results(&[LRC, "[00:05.00]lain"]);
        desk.choose(1);
        assert_eq!(desk.details(1), "Mengambil lirik…");
        assert_eq!(desk.status(), "Mengambil lirik…");
        desk.answer(Ok(None));
        assert_eq!(desk.texts(), ["lama"], "tidak ada yang diganti");
        assert_eq!(desk.details(1), "Tanpa lirik, 1:01, NetEase, Artis");
        assert_eq!(desk.details(0), "1:01, NetEase, Artis");
        assert!(desk.status().starts_with("Hasil ini tidak punya lirik"));
        assert_eq!(desk.opened().1, "lirik tersimpan dari LRCLIB");
    }

    #[test]
    fn a_failed_download_can_be_tried_again() {
        let mut desk = Desk::with("[00:09.00]lama");
        desk.results(&[LRC]);
        desk.choose(0);
        desk.answer(Err(ureq::Error::ConnectionFailed));
        assert!(desk.status().starts_with("Liriknya gagal diambil"));
        assert_eq!(desk.details(0), "1:01, NetEase, Artis");
        desk.choose(0);
        assert!(desk.draft.shown().is_fetching);
        desk.answer(Ok(Some(LRC.into())));
        assert_eq!(desk.texts(), ["satu", "dua"]);

        desk.choose(0);
        assert!(!desk.draft.shown().is_fetching, "isinya sudah terpasang");
        desk.write(0, "satu!");
        desk.choose(0);
        assert!(desk.draft.shown().is_fetching, "isinya sudah diubah");
        desk.answer(Ok(Some(LRC.into())));
        assert_eq!(desk.texts(), ["satu", "dua"]);
    }

    #[test]
    fn a_result_with_the_same_lyrics_says_so() {
        let mut desk = Desk::with(LRC);
        desk.results(&[LRC]);
        desk.perform(Action::Select(Some(1)));
        desk.pick(0, LRC);
        assert_eq!(desk.status(), "Isinya sama dengan yang sekarang. 2 baris");
        let shown = desk.draft.shown();
        assert!(!shown.can_undo && !shown.is_edited);
        assert_eq!((shown.open, shown.selected), (Some(0), Some(1)));
    }

    #[test]
    fn rows_tell_what_becomes_of_them() {
        let mut desk = Desk::with(
            "[00:00.00]作词 : 方文山\n[00:01.00]今天\n[00:01.00]hari ini\n我们\n[00:05.00]\n\
             [00:04.00]唱歌\n[00:06.00]Oh",
        );
        let verse = |time, text: &str, pinyin: Option<&str>, is_shown, is_early| Verse {
            time,
            text: text.into(),
            pinyin: pinyin.map(str::to_string),
            is_shown,
            is_early,
        };
        assert_eq!(
            *desk.draft.shown().verses,
            [
                verse(Some(0), "作词 : 方文山", None, false, false),
                verse(Some(1_000), "今天", Some("Jīntiān"), true, false),
                verse(Some(1_000), "hari ini", None, false, false),
                verse(None, "我们", Some("Wǒmen"), false, false),
                verse(Some(5_000), "", None, true, false),
                verse(Some(4_000), "唱歌", Some("Chànggē"), true, true),
                verse(Some(6_000), "Oh", None, true, false),
            ]
        );
        let verses = desk.draft.shown().verses;
        assert!(Rc::ptr_eq(&verses, &desk.draft.shown().verses));
        desk.write(6, "Oh 你");
        assert_eq!(
            desk.draft.shown().verses[6].pinyin.as_deref(),
            Some("Oh nǐ")
        );
    }

    #[test]
    fn the_sung_row_follows_the_song_and_the_offset() {
        let mut desk = Desk::with("[00:01.00]satu\n[00:03.00]tiga\n[00:02.00]dua");
        let current = |desk: &mut Desk, offset_ms: i64| {
            desk.draft.follow(offset_ms);
            desk.draft.shown().current
        };
        assert_eq!(current(&mut desk, 0), Some(0));
        assert_eq!(current(&mut desk, -500), None, "belum mulai");
        assert_eq!(current(&mut desk, 1_000), Some(2), "menurut waktunya");
        assert_eq!(current(&mut desk, 9_000), Some(1));
    }

    #[test]
    fn playing_a_line_starts_when_it_appears() {
        let mut desk = Desk::with("tanpa waktu\n[00:02.00]dua");
        desk.perform(Action::PlayFrom(0));
        assert!(desk.status().starts_with("Baris ini belum punya waktu. "));
        assert!(desk.commands.try_recv().is_err());
        desk.draft.follow(300);
        desk.draft.perform(Action::PlayFrom(1));
        let sent: Vec<_> = desk.commands.try_iter().collect();
        assert_eq!(sent, [Command::Seek(1_700), Command::PlayPause]);
        desk.draft.follow(300);
        let shown = desk.draft.shown();
        assert_eq!(
            (shown.current, shown.position.as_str()),
            (Some(1), "0:01.7")
        );

        desk.perform(Action::PlayPause);
        assert_eq!(desk.commands.try_recv(), Ok(Command::PlayPause));
        desk.write(1, "DUA");
        desk.play("b");
        desk.perform(Action::PlayFrom(1));
        assert!(desk.commands.try_recv().is_err(), "lagu lain");
    }

    #[test]
    fn a_stamped_line_appears_at_that_moment() {
        let mut desk = Desk::with("satu\ndua");
        desk.perform(Action::Select(Some(0)));
        desk.draft.follow(300);
        assert_eq!(desk.draft.perform(Action::Stamp), None);
        let shown = desk.draft.shown();
        assert_eq!(shown.verses[0].time, Some(1_530));
        assert_eq!(shown.selected, Some(1));
        desk.play("b");
        desk.perform(Action::Stamp);
        assert_eq!(desk.draft.shown().verses[1].time, None, "lagu lain");
    }

    #[test]
    fn lyrics_can_be_pasted_and_copied_whole() {
        let mut desk = Desk::with("[00:09.00]lama");
        for action in [Action::Paste, Action::Copy, Action::Search, Action::Refetch] {
            assert_eq!(desk.draft.perform(action), Some(action), "urusan platform");
        }
        desk.draft.paste(" \n");
        assert!(desk.status().starts_with("Papan klip tidak berisi teks"));
        assert!(!desk.draft.is_edited());
        desk.draft.paste(LRC);
        desk.draft.follow(0);
        assert_eq!(
            (desk.notch().as_str(), desk.draft.lrc()),
            ("satu", LRC.into())
        );
        assert!(!desk.status().starts_with("Semua lirik disalin"));
        desk.draft.did_copy();
        assert!(desk.status().starts_with("Semua lirik disalin"));
        desk.perform(Action::Select(None));
        assert!(!desk.status().starts_with("Semua"), "{}", desk.status());

        desk.perform(Action::Select(Some(0)));
        desk.draft.insert("x\ny");
        assert_eq!(desk.texts(), ["satu", "x", "y", "dua"]);
        assert_eq!(desk.draft.line_to_load(), Some(("y".into(), 1)));
    }

    /// Isi kotak teks dan letak kursornya setelah `action`, bila harus diganti.
    fn loaded(desk: &mut Desk, action: Action) -> Option<(String, usize)> {
        desk.perform(action);
        let loaded = desk.draft.line_to_load();
        assert_eq!(desk.draft.line_to_load(), None, "cukup sekali");
        loaded
    }

    #[test]
    fn rows_are_split_and_joined_at_the_cursor() {
        let mut desk = Desk::with(LRC);
        let select = Action::Select(Some(0));
        assert_eq!(loaded(&mut desk, select), Some(("satu".into(), 4)));
        let split = Action::Break(2);
        assert_eq!(loaded(&mut desk, split), Some(("tu".into(), 0)));
        let joined = Some(("satu".into(), 2));
        assert_eq!(loaded(&mut desk, Action::Join), joined);
    }

    /// Kotak teks yang isinya sudah benar tidak disentuh, supaya huruf yang sedang dirangkai tidak
    /// terputus.
    #[test]
    fn typing_never_touches_the_text_box() {
        let mut desk = Desk::with("[00:01.00]今天\n[00:02.00]sama\n[00:03.00]sama");
        let select = |index| Action::Select(Some(index));
        assert_eq!(loaded(&mut desk, select(0)), Some(("今天".into(), 2)));
        desk.draft.type_text("今天你");
        assert_eq!(desk.draft.line_to_load(), None);
        assert_eq!(loaded(&mut desk, Action::ShiftLine(100)), None);
        assert_eq!(loaded(&mut desk, Action::Undo), None, "hanya waktunya");
        let before = Some(("今天".into(), 2));
        assert_eq!(loaded(&mut desk, Action::Undo), before);

        // Riwayat dan kursor kotak teksnya milik baris yang lama.
        let same = Some(("sama".into(), 4));
        assert_eq!(loaded(&mut desk, select(1)), same);
        assert_eq!(loaded(&mut desk, select(2)), same);
        assert_eq!(loaded(&mut desk, Action::Select(None)), None);
        assert_eq!(loaded(&mut desk, select(2)), same);
    }
}
