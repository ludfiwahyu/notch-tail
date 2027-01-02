//! Video YouTube di browser. Lagunya dibaca dari laporan browser ke sistem, lalu dicocokkan dengan
//! tab yang sedang terbuka supaya media dari halaman lain tidak ikut tampil.
//!
//! Sebuah browser hanya melaporkan satu media, yaitu yang terakhir diputar. Selama tab yang diikuti
//! masih berbunyi tetapi tidak dilaporkan lagi, lagunya diteruskan dari laporan terakhirnya.

use std::cell::RefCell;
use std::mem;
use std::time::{Duration, Instant};

use crate::features::music::{Command, Error, Playback, Player, Tab, track_id};
use crate::settings::{Control, YoutubeTab};

/// Judul tab berganti sebentar sesudah lagunya. Selama itu lagu sebelumnya tetap tampil, dan lagu yang
/// judulnya tidak ada di tab mana pun belum dianggap milik siapa-siapa.
const SETTLE: Duration = Duration::from_secs(3);
const SITE: &str = "YouTube";
/// Pemisah antara judul halaman dan yang ditulis browser sesudahnya, di berbagai bahasa.
const SEPARATORS: [&str; 4] = [" - ", " – ", " — ", ": "];

/// Tab yang sedang membuka YouTube, seperti yang ditulis browsernya.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub tab: Tab,
    /// Yang ditulis browser di samping judulnya, misalnya bahwa tab itu sedang berbunyi. Bahasanya
    /// mengikuti browsernya, jadi artinya tidak diketahui. `None` bila browsernya tidak menulisnya.
    pub marks: Option<Vec<String>>,
}

/// Browser yang tabnya bisa dibaca.
#[derive(Clone, Debug, PartialEq)]
pub struct Browser {
    pub name: String,
    pub pages: Vec<Page>,
}

/// Yang sedang dilaporkan sebuah browser ke sistem.
#[derive(Clone, Debug)]
pub struct Report {
    /// Sama dengan `Browser::name`.
    pub browser: String,
    pub song: Playback,
}

/// Semua browser di sebuah platform. Hanya dipakai di thread yang membuatnya.
pub trait Browsers {
    /// Yang dilaporkan setiap browser, mulai dari yang dipilih sistemnya. Dipanggil sebelum `open`.
    fn reports(&self) -> Result<Vec<Report>, Error>;

    /// Tab YouTube di setiap browser. Browser yang tabnya tidak bisa dibaca tidak ada di sini.
    /// `None` bila belum selesai dibaca untuk pertama kalinya.
    fn open(&self) -> Option<Vec<Browser>>;

    /// Judul sebuah tab pasti baru berganti, jadi jangan menunggu pembacaan berikutnya.
    fn reread(&self) {}

    /// Mengisi sampul lagu yang sedang dilaporkan, bila laporannya tidak memuatnya.
    fn fill_artwork(&self, _song: &mut Playback, _previous: Option<&Playback>) {}

    /// Volume aplikasi itu, bila bisa diatur.
    fn volume(&self, _app: &str) -> Option<i64> {
        None
    }

    /// Mengendalikan media yang sedang dilaporkan aplikasi itu.
    fn send(&self, app: &str, command: Command) -> Result<(), Error>;

    /// Sama seperti `Player::has_drifted`.
    fn has_drifted(&self, song: &Playback) -> bool;
}

impl Page {
    /// `name` adalah nama tab di browser, misalnya `(3) Judul video - YouTube - Pemutaran audio`.
    /// `None` bila halamannya bukan YouTube.
    pub fn of_tab(id: String, name: &str) -> Option<Self> {
        let ends = |rest: &str| {
            let separated = SEPARATORS.iter().any(|mark| rest.starts_with(mark));
            rest.is_empty() || separated
        };
        let (title, rest) = split(name, ends)?;
        Some(Self {
            tab: Tab::new(id, title),
            marks: Some(marks(rest)),
        })
    }

    /// Tab yang tampil di sebuah jendela, dari judul jendelanya. Nama browser sesudahnya ditulis
    /// dengan berbagai cara, misalnya `Judul video - YouTube and 3 more pages - Microsoft Edge`.
    pub fn of_window(id: String, name: &str) -> Option<Self> {
        let ends = |rest: &str| !rest.starts_with(char::is_alphanumeric);
        let (title, _) = split(name, ends)?;
        Some(Self {
            tab: Tab::new(id, title),
            marks: None,
        })
    }

    fn is_marked(&self) -> bool {
        self.marks.as_ref().is_some_and(|marks| !marks.is_empty())
    }
}

/// Judul videonya dan yang ditulis sesudah nama YouTube, yang harus diterima `ends`. Judulnya kosong
/// di halaman depan YouTube.
fn split(name: &str, ends: impl Fn(&str) -> bool) -> Option<(&str, &str)> {
    let name = without_count(name.trim());
    // Mulai dari yang terakhir, karena judul videonya sendiri bisa memuat nama YouTube.
    let mut places = name.rmatch_indices(SITE);
    places.find_map(|(start, site)| {
        let (before, rest) = (&name[..start], &name[start + site.len()..]);
        let rest = rest.strip_prefix(" Music").unwrap_or(rest);
        let separated = before.strip_suffix(" - ").or(before.strip_suffix(" | "));
        let title = separated.or(before.is_empty().then_some(""))?;
        ends(rest).then_some((title, rest))
    })
}

/// Tanpa jumlah pemberitahuan di depan judulnya, misalnya `(93) `.
fn without_count(name: &str) -> &str {
    let rest = name.strip_prefix('(').and_then(|rest| {
        let (count, rest) = rest.split_once(") ")?;
        let is_count = !count.is_empty() && count.chars().all(|c| c.is_numeric() || c == '+');
        is_count.then_some(rest)
    });
    rest.unwrap_or(name)
}

/// Keterangan di belakang nama tab. Yang memuat angka, misalnya pemakaian memorinya, selalu berubah
/// dan tidak berguna.
fn marks(rest: &str) -> Vec<String> {
    let mut parts = vec![rest];
    for separator in SEPARATORS {
        parts = parts
            .iter()
            .flat_map(|part| part.split(separator))
            .collect();
    }
    let useful = |part: &&str| !part.is_empty() && !part.contains(char::is_numeric);
    let parts = parts.into_iter().map(str::trim).filter(useful);
    parts.map(String::from).collect()
}

/// Judul yang sama walaupun spasi, tanda baca, atau jumlah pemberitahuannya ditulis berbeda.
fn is_same(title: &str, other: &str) -> bool {
    let plain = |title: &str| -> String {
        let title = without_count(title.trim());
        let letters: String = title.chars().filter(|c| c.is_alphanumeric()).collect();
        if letters.is_empty() {
            title.to_string()
        } else {
            letters
        }
    };
    plain(title) == plain(other)
}

/// Halaman tanpa keterangan lagu dilaporkan dengan judul tabnya dan alamat situsnya.
fn cleaned(mut song: Playback) -> Playback {
    let track = &mut song.track;
    let Some((title, _)) = split(&track.name, str::is_empty) else {
        return song;
    };
    if !title.is_empty() {
        track.name = title.to_string();
        if track.artist.ends_with("youtube.com") {
            track.artist.clear();
        }
        track.id = track_id(&track.name, &track.artist, &track.album);
    }
    song
}

pub struct Youtube<B> {
    browsers: B,
    following: RefCell<Following>,
}

/// Tab yang sedang diikuti.
#[derive(Default)]
struct Following {
    wanted: YoutubeTab,
    last: Option<Last>,
    /// Tab yang judulnya pernah sama dengan lagunya, jadi sedang membuka halaman video itu sendiri.
    watched: Vec<Tab>,
    /// ID lagu yang judulnya tidak ada di tab mana pun, dan sejak kapan.
    unmatched: Vec<(String, Instant)>,
    /// Semua tab YouTube yang terbuka.
    tabs: Vec<Tab>,
}

/// Lagu yang terakhir dilaporkan dan tampil.
struct Last {
    song: Playback,
    /// Tab yang memutarnya. `None` bila tab browsernya tidak bisa dibaca.
    tab: Option<Tab>,
    /// Tanda di tab itu selama lagunya diputar.
    marks: Vec<String>,
    /// Browsernya sekarang melaporkan media lain.
    lost: bool,
}

/// Yang tampil sekarang.
enum Shown<'a> {
    Reported(Option<&'a Page>, Playback),
    /// Tidak dilaporkan lagi, tetapi tabnya masih memutarnya.
    Held(Playback),
    Nothing,
}

impl<B: Browsers> Youtube<B> {
    pub fn new(browsers: B) -> Self {
        Self {
            browsers,
            following: RefCell::default(),
        }
    }
}

impl<B: Browsers> Player for Youtube<B> {
    fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error> {
        // Tabnya tidak boleh lebih lama daripada laporannya.
        let reports = self.browsers.reports()?;
        let Some(open) = self.browsers.open() else {
            return Ok(None);
        };
        let mut following = self.following.borrow_mut();
        let pages = open.iter().flat_map(|browser| &browser.pages);
        following.tabs = pages.map(|page| page.tab.clone()).collect();
        let now = Instant::now();
        let shown = following.choose(reports, &open, now);
        if following.waits(now) {
            self.browsers.reread();
        }
        let mut song = match shown {
            Shown::Reported(page, mut song) => {
                self.browsers.fill_artwork(&mut song, previous);
                following.remember(page, &song);
                song
            }
            Shown::Held(song) => song,
            Shown::Nothing => return Ok(None),
        };
        song.volume = self.browsers.volume(&song.app).or(song.volume);
        Ok(Some(song))
    }

    fn send(&self, command: Command) -> Result<(), Error> {
        let following = self.following.borrow();
        let last = following.last.as_ref().ok_or(Error::Other(0))?;
        // Yang dikendalikan browsernya sekarang media lain. Volumenya milik seluruh browser.
        if last.lost && !matches!(command, Command::Volume(_)) {
            return Err(Error::Other(0));
        }
        self.browsers.send(&last.song.app, command)
    }

    fn has_drifted(&self, song: &Playback) -> bool {
        let following = self.following.borrow();
        let is_lost = following.last.as_ref().is_some_and(|last| last.lost);
        following.waits(Instant::now()) || !is_lost && self.browsers.has_drifted(song)
    }

    fn follow(&self, tab: &YoutubeTab) {
        self.following.borrow_mut().wanted = tab.clone();
    }

    fn tabs(&self) -> Vec<Tab> {
        self.following.borrow().tabs.clone()
    }
}

impl Following {
    fn choose<'a>(&mut self, reports: Vec<Report>, open: &'a [Browser], now: Instant) -> Shown<'a> {
        let page = |id: &str| {
            let mut pages = open.iter().flat_map(|browser| &browser.pages);
            pages.find(|page| page.tab.id == id)
        };
        let is_open = |tab: &Tab| page(&tab.id).is_some_and(|page| page.tab == *tab);
        self.watched.retain(is_open);
        let unmatched = mem::take(&mut self.unmatched);
        let mut songs: Vec<(Option<&Page>, Playback)> = Vec::new();
        for report in reports {
            let song = cleaned(report.song);
            let mut browsers = open.iter();
            let Some(browser) = browsers.find(|browser| browser.name == report.browser) else {
                // Tidak diketahui halaman mana yang memutarnya, jadi laporannya dipercaya.
                songs.push((None, song));
                continue;
            };
            let titled = self.titled(&song, &browser.pages);
            let known = titled.or_else(|| self.continued(&song, &browser.pages));
            let owner = known.or_else(|| {
                let id = &song.track.id;
                let known = unmatched.iter().find(|(unmatched, _)| unmatched == id);
                let since = known.map_or(now, |(_, since)| *since);
                self.unmatched.push((id.clone(), since));
                let settled = now.saturating_duration_since(since) >= SETTLE;
                settled.then(|| self.sounding(&song, &browser.pages))?
            });
            if let Some(page) = owner {
                songs.push((Some(page), song));
            }
        }
        songs.sort_by_key(|(_, song)| !song.playing);
        let of = |id: &str| {
            let is = |page: &&Page| page.tab.id == id;
            songs
                .iter()
                .position(|(page, _)| page.as_ref().is_some_and(is))
        };

        // Tab pilihan yang sudah ditutup sama seperti tidak memilih tab.
        let chosen = match &self.wanted {
            YoutubeTab::One(id) => page(id),
            YoutubeTab::Playing | YoutubeTab::Latest => None,
        };
        let first = (!songs.is_empty()).then_some(0);
        let last = self.last.as_ref().and_then(|last| {
            let page = page(&last.tab.as_ref()?.id)?;
            Some((last, page))
        });
        let index = match (chosen, last) {
            (Some(page), _) => of(&page.tab.id),
            (None, Some((last, page))) if self.wanted != YoutubeTab::Latest => {
                let same = of(&page.tab.id).filter(|index| songs[*index].1.playing);
                let first = first.filter(|_| !last.still_plays(page));
                same.or(first)
            }
            _ => first,
        };
        if let Some(index) = index {
            let (page, song) = songs.swap_remove(index);
            return Shown::Reported(page, song);
        }
        let page = last.map(|(_, page)| page);
        let held = match (chosen, page) {
            (Some(chosen), Some(page)) if chosen.tab.id != page.tab.id => None,
            (_, page) => page,
        };
        let waits = self.waits(now);
        let held = held.zip(self.last.as_mut());
        let held = held.and_then(|(page, last)| last.hold(page, chosen.is_some(), waits));
        held.map_or(Shown::Nothing, Shown::Held)
    }

    /// Tab yang judulnya judul lagu itu.
    fn titled<'a>(&mut self, song: &Playback, pages: &'a [Page]) -> Option<&'a Page> {
        let page = self.best(pages, |page| is_same(&page.tab.title, &song.track.name))?;
        if !self.watched.contains(&page.tab) {
            self.watched.push(page.tab.clone());
        }
        Some(page)
    }

    /// Tab yang tadi sudah memutar lagu itu. Halamannya sudah berganti, sedangkan videonya diteruskan
    /// di pemutar kecil YouTube.
    fn continued<'a>(&self, song: &Playback, pages: &'a [Page]) -> Option<&'a Page> {
        let last = self.last.as_ref();
        let last = last.filter(|last| last.song.track.id == song.track.id)?;
        pages.iter().find(|page| last.is_in(page))
    }

    /// Tab yang mungkin memutar lagu itu di pemutar kecil YouTube, yaitu yang berbunyi padahal tidak
    /// sedang membuka halaman videonya. `None` bila yang memutarnya halaman lain.
    fn sounding<'a>(&self, song: &Playback, pages: &'a [Page]) -> Option<&'a Page> {
        self.best(pages, |page| {
            let may_sound = page.marks.is_none() || page.is_marked();
            song.playing && may_sound && !self.watched.contains(&page.tab)
        })
    }

    /// Dari tab yang memenuhi `fits`, yang paling mungkin: yang berbunyi, lalu pilihan pengguna, lalu
    /// yang sedang diikuti, lalu yang paling kiri.
    fn best<'a>(&self, pages: &'a [Page], fits: impl Fn(&Page) -> bool) -> Option<&'a Page> {
        let fitting = pages.iter().filter(|page| fits(page));
        fitting.rev().max_by_key(|page| {
            let is_wanted = matches!(&self.wanted, YoutubeTab::One(id) if *id == page.tab.id);
            let is_followed = self.last.as_ref().is_some_and(|last| last.is_in(page));
            (page.is_marked(), is_wanted, is_followed)
        })
    }

    /// Judul tabnya belum menyusul lagunya.
    fn waits(&self, now: Instant) -> bool {
        let recent = |since: &Instant| now.saturating_duration_since(*since) < SETTLE;
        self.unmatched.iter().any(|(_, since)| recent(since))
    }

    fn remember(&mut self, page: Option<&Page>, song: &Playback) {
        let tab = page.map(|page| page.tab.clone());
        let id = tab.as_ref().map(|tab| &tab.id);
        let old = self.last.take().filter(|last| {
            let old = last.tab.as_ref().map(|tab| &tab.id);
            id.is_some() && old == id
        });
        // Selama dijeda tandanya hilang, padahal masih dibutuhkan setelah diputar lagi.
        let playing = page.filter(|page| song.playing && page.is_marked());
        let marks = playing.and_then(|page| page.marks.clone());
        self.last = Some(Last {
            song: song.clone(),
            tab,
            marks: marks.unwrap_or_else(|| old.map_or(Vec::new(), |old| old.marks)),
            lost: false,
        });
    }
}

impl Last {
    fn is_in(&self, page: &Page) -> bool {
        self.tab.as_ref().is_some_and(|tab| tab.id == page.tab.id)
    }

    /// Tab itu masih berbunyi seperti saat lagunya dilaporkan. `None` bila tidak diketahui.
    fn sounds(&self, page: &Page) -> Option<bool> {
        let marks = page.marks.as_ref().filter(|_| !self.marks.is_empty())?;
        Some(self.marks.iter().all(|mark| marks.contains(mark)))
    }

    /// Halamannya masih sama dan lagunya belum habis.
    fn continues(&self, page: &Page) -> bool {
        let duration = self.song.track.duration_ms;
        let ended = self.song.playing && duration > 0 && self.song.position_ms() >= duration;
        self.tab.as_ref() == Some(&page.tab) && !ended
    }

    fn still_plays(&self, page: &Page) -> bool {
        self.song.playing && self.sounds(page) == Some(true) && self.continues(page)
    }

    /// Meneruskan lagunya dari laporan terakhir, selama tabnya masih memutarnya atau selama judul
    /// tabnya masih ditunggu. Tab pilihan pengguna tetap tampil walaupun dijeda.
    fn hold(&mut self, page: &Page, is_chosen: bool, waits: bool) -> Option<Playback> {
        if waits && !self.lost {
            return Some(self.song.clone());
        }
        self.lost = true;
        if is_chosen {
            let sounds = self.sounds(page).unwrap_or(self.song.playing);
            if sounds != self.song.playing {
                self.song.read_ms = self.song.position_ms();
                self.song.read_at = Instant::now();
                self.song.playing = sounds;
            }
        }
        let held = if is_chosen {
            self.continues(page)
        } else {
            self.still_plays(page)
        };
        held.then(|| Playback {
            // Browsernya hanya bisa mengendalikan media yang dilaporkannya.
            unavailable: Control::ALL.into(),
            ..self.song.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use super::*;
    use crate::features::music::artwork::Artwork;
    use crate::features::music::{Repeat, Track};

    const SOUND: &str = "Pemutaran audio";

    fn song(name: &str, playing: bool) -> Playback {
        Playback {
            app: "Chrome".into(),
            track: Track {
                id: track_id(name, "Kanal", ""),
                name: name.into(),
                artist: "Kanal".into(),
                album: String::new(),
                duration_ms: 200_000,
                artwork_url: String::new(),
            },
            playing,
            shuffling: false,
            repeat: Repeat::Off,
            can_repeat_one: true,
            unavailable: vec![Control::Shuffle],
            volume: None,
            favorite: None,
            artwork: None,
            read_ms: 10_000,
            read_at: Instant::now(),
        }
    }

    fn page(id: &str, title: &str, sounds: bool) -> Page {
        let mark = if sounds {
            format!(" - {SOUND}")
        } else {
            String::new()
        };
        Page::of_tab(id.into(), &format!("(3) {title} - YouTube{mark}")).unwrap()
    }

    /// Satu browser, dengan tab dan laporan yang bisa diubah di antara dua pembacaan.
    struct Desk {
        following: Following,
        pages: Vec<Page>,
        reports: Vec<Playback>,
        now: Instant,
    }

    impl Desk {
        fn new(wanted: YoutubeTab, pages: Vec<Page>, report: Playback) -> Self {
            Self {
                following: Following {
                    wanted,
                    ..Following::default()
                },
                pages,
                reports: vec![report],
                now: Instant::now(),
            }
        }

        /// Judul yang tampil, atau "-". Diakhiri "||" bila dijeda, dan "x" bila tombolnya mati.
        fn shown(&mut self) -> String {
            let open = [Browser {
                name: "chrome".into(),
                pages: self.pages.clone(),
            }];
            let report = |song: &Playback| Report {
                browser: "chrome".into(),
                song: song.clone(),
            };
            let reports = self.reports.iter().map(report).collect();
            let song = match self.following.choose(reports, &open, self.now) {
                Shown::Reported(page, song) => {
                    self.following.remember(page, &song);
                    song
                }
                Shown::Held(song) => song,
                Shown::Nothing => return "-".into(),
            };
            let paused = if song.playing { "" } else { " ||" };
            let stuck = if song.supports(Control::PlayPause) {
                ""
            } else {
                " x"
            };
            format!("{}{paused}{stuck}", song.track.name)
        }

        fn wait(&mut self) {
            self.now += SETTLE;
        }
    }

    #[test]
    fn tab_names_are_read_in_any_language() {
        for (name, title, marks) in [
            (
                "(93) 下辈子 - YouTube - Pemutaran audio",
                "下辈子",
                &[SOUND][..],
            ),
            (
                "Lagu - YouTube – Audiowiedergabe",
                "Lagu",
                &["Audiowiedergabe"],
            ),
            (
                "Lagu - YouTube: воспроизводится",
                "Lagu",
                &["воспроизводится"],
            ),
            (
                "Lagu - YouTube - Pemutaran audio - Disematkan",
                "Lagu",
                &[SOUND, "Disematkan"],
            ),
            ("Lagu - YouTube - Memori - 93,5 MB", "Lagu", &["Memori"]),
            (
                "Trik - YouTube untuk pemula - YouTube",
                "Trik - YouTube untuk pemula",
                &[],
            ),
            ("Lagu - YouTube Music - Pemutaran audio", "Lagu", &[SOUND]),
            ("Album | YouTube Music", "Album", &[]),
            ("(99+) YouTube", "", &[]),
            ("YouTube - Pemutaran audio", "", &[SOUND]),
        ] {
            let page = Page::of_tab("7".into(), name).expect(name);
            assert_eq!(page.tab, Tab::new("7", title), "{name}");
            assert_eq!(page.marks.unwrap(), marks, "{name}");
        }
        for name in [
            "",
            "Google",
            "Kanal - YouTube Studio",
            "YouTubers - Google",
            "(3) Lagu",
        ] {
            assert_eq!(Page::of_tab("7".into(), name), None, "{name}");
        }
    }

    #[test]
    fn window_titles_end_with_the_browser() {
        for (name, title) in [
            ("(2) Lagu - YouTube - Google Chrome", "Lagu"),
            ("Lagu - YouTube — Mozilla Firefox", "Lagu"),
            (
                "Lagu - YouTube and 3 more pages - Personal - Microsoft Edge",
                "Lagu",
            ),
            ("YouTube - Google Chrome", ""),
        ] {
            let page = Page::of_window("7".into(), name).expect(name);
            assert_eq!(
                (page.tab.title.as_str(), page.marks),
                (title, None),
                "{name}"
            );
        }
        assert_eq!(
            Page::of_window("7".into(), "YouTubers - Google Chrome"),
            None
        );
    }

    #[test]
    fn titles_match_whatever_their_spacing() {
        assert!(is_same("【MV】 Lagu  (Official)", "【MV】Lagu (Official)"));
        assert!(
            is_same("(2) Lagu", "Lagu"),
            "angkanya dikira jumlah pemberitahuan"
        );
        assert!(is_same("!!!", "!!!"));
        assert!(!is_same("!!!", "???"));
        assert!(!is_same("Lagu", ""));
        assert!(!is_same("Lagu", "Lagu 2"));
    }

    #[test]
    fn media_from_other_pages_is_ignored() {
        let pages = vec![page("a", "Lagu", false)];
        let mut desk = Desk::new(YoutubeTab::Playing, pages, song("Video lain", true));
        assert_eq!(desk.shown(), "-");
        desk.wait();
        assert_eq!(desk.shown(), "-", "tab YouTube-nya tidak berbunyi");
        desk.reports = vec![song("Lagu", false)];
        assert_eq!(desk.shown(), "Lagu ||");
    }

    /// Lagunya berganti lebih dulu daripada judul tabnya.
    #[test]
    fn the_next_song_waits_for_the_title_of_its_tab() {
        let other = page("b", "Obrolan", true);
        let pages = vec![page("a", "Satu", true), other.clone()];
        let mut desk = Desk::new(YoutubeTab::Playing, pages, song("Satu", true));
        assert_eq!(desk.shown(), "Satu");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Satu", "tombolnya tetap bisa dipakai");
        assert!(desk.following.waits(desk.now));
        desk.pages = vec![page("a", "Dua", true), other];
        assert_eq!(desk.shown(), "Dua");
        assert!(!desk.following.waits(desk.now));
    }

    #[test]
    fn a_video_goes_on_while_its_tab_shows_another_page() {
        let pages = vec![page("a", "Satu", true)];
        let mut desk = Desk::new(YoutubeTab::Playing, pages, song("Satu", true));
        assert_eq!(desk.shown(), "Satu");
        desk.pages = vec![page("a", "hasil pencarian", true)];
        assert_eq!(desk.shown(), "Satu", "pemutar kecil");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Satu", "mungkin judul tabnya menyusul");
        desk.wait();
        assert_eq!(desk.shown(), "Dua");
        desk.reports = vec![song("Dua", false)];
        desk.pages = vec![page("a", "hasil pencarian", false)];
        assert_eq!(desk.shown(), "Dua ||");
    }

    #[test]
    fn automatic_stays_with_the_tab_that_plays() {
        let (first, second) = (page("a", "Satu", true), page("b", "Dua", true));
        let pages = vec![first, second.clone()];
        let mut desk = Desk::new(YoutubeTab::Playing, pages, song("Satu", true));
        assert_eq!(desk.shown(), "Satu");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Satu x", "tombolnya milik tab lain");
        desk.reports = vec![song("Video di situs lain", true)];
        desk.wait();
        assert_eq!(desk.shown(), "Satu x");
        desk.reports = vec![song("Dua", true)];
        desk.pages = vec![page("a", "Satu", false), second];
        assert_eq!(desk.shown(), "Dua", "tab pertama sudah berhenti");
    }

    #[test]
    fn a_paused_tab_makes_way_for_the_next_one() {
        let pages = vec![page("a", "Satu", true), page("b", "Dua", true)];
        let mut desk = Desk::new(YoutubeTab::Playing, pages, song("Satu", false));
        assert_eq!(desk.shown(), "Satu ||");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Dua", "tanda bunyi tab pertama belum hilang");
        desk.reports = vec![song("Satu", false), song("Dua", true)];
        assert_eq!(desk.shown(), "Dua", "dua browser");
    }

    #[test]
    fn the_last_tab_played_wins_when_asked() {
        let pages = vec![page("a", "Satu", true), page("b", "Dua", true)];
        let mut desk = Desk::new(YoutubeTab::Latest, pages, song("Satu", true));
        assert_eq!(desk.shown(), "Satu");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Dua");
        desk.reports = vec![song("Video di situs lain", true)];
        desk.wait();
        assert_eq!(desk.shown(), "Dua");
        desk.wait();
        assert_eq!(desk.shown(), "Dua x", "bukan YouTube");
    }

    #[test]
    fn only_the_chosen_tab_is_shown() {
        let pages = |first| vec![page("a", "Satu", first), page("b", "Dua", true)];
        let wanted = YoutubeTab::One("a".into());
        let mut desk = Desk::new(wanted, pages(true), song("Dua", true));
        assert_eq!(desk.shown(), "-", "belum pernah dilaporkan");
        desk.reports = vec![song("Satu", true)];
        assert_eq!(desk.shown(), "Satu");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Satu x");
        desk.pages = pages(false);
        assert_eq!(desk.shown(), "Satu || x", "tabnya dijeda");
        desk.pages = pages(true);
        assert_eq!(desk.shown(), "Satu x");
        desk.pages[0] = page("a", "Tiga", true);
        assert_eq!(desk.shown(), "-", "posisi lagu barunya tidak diketahui");
        desk.pages.remove(0);
        assert_eq!(desk.shown(), "Dua", "tabnya ditutup");
    }

    /// Dua tab membuka video yang sama.
    #[test]
    fn the_sounding_tab_owns_the_song() {
        let pages = vec![page("a", "Satu", false), page("b", "Satu", true)];
        let wanted = YoutubeTab::One("b".into());
        let mut desk = Desk::new(wanted, pages, song("Satu", true));
        assert_eq!(desk.shown(), "Satu");
        desk.following.wanted = YoutubeTab::One("a".into());
        assert_eq!(desk.shown(), "-");
    }

    #[test]
    fn a_song_ends_even_when_it_is_not_reported() {
        let pages = vec![page("a", "Satu", true), page("b", "Dua", true)];
        let mut ending = song("Satu", true);
        ending.read_ms = ending.track.duration_ms;
        let mut desk = Desk::new(YoutubeTab::Playing, pages, ending);
        assert_eq!(desk.shown(), "Satu");
        desk.reports = vec![song("Dua", true)];
        assert_eq!(desk.shown(), "Dua");
    }

    #[test]
    fn pages_without_song_details_are_cleaned() {
        let mut report = song("(5) Lagu - YouTube", true);
        report.track.artist = "www.youtube.com".into();
        let track = cleaned(report).track;
        assert_eq!((track.name.as_str(), track.artist.as_str()), ("Lagu", ""));
        assert_eq!(track.id, track_id("Lagu", "", ""), "tidak ikut berganti");
        let normal = cleaned(song("Lagu - YouTube untuk pemula", true)).track;
        assert_eq!(normal.name, "Lagu - YouTube untuk pemula");
        assert_eq!(normal.artist, "Kanal");
    }

    /// Browser palsu yang mencatat perintahnya.
    #[derive(Default)]
    struct Fake {
        open: RefCell<Option<Vec<Browser>>>,
        reports: RefCell<Vec<Report>>,
        sent: RefCell<Vec<(String, Command)>>,
        rereads: Cell<u32>,
    }

    impl Browsers for Fake {
        fn reports(&self) -> Result<Vec<Report>, Error> {
            Ok(self.reports.borrow().clone())
        }

        fn open(&self) -> Option<Vec<Browser>> {
            self.open.borrow().clone()
        }

        fn reread(&self) {
            self.rereads.set(self.rereads.get() + 1);
        }

        fn fill_artwork(&self, song: &mut Playback, _previous: Option<&Playback>) {
            song.artwork = Some(Arc::new(Artwork {
                url: song.track.name.clone(),
                data: Vec::new(),
            }));
        }

        fn volume(&self, _app: &str) -> Option<i64> {
            Some(40)
        }

        fn send(&self, app: &str, command: Command) -> Result<(), Error> {
            self.sent.borrow_mut().push((app.into(), command));
            Ok(())
        }

        fn has_drifted(&self, _song: &Playback) -> bool {
            true
        }
    }

    fn report(browser: &str, song: Playback) -> Report {
        Report {
            browser: browser.into(),
            song,
        }
    }

    #[test]
    fn buttons_do_not_reach_another_tab() {
        let player = Youtube::new(Fake::default());
        let fake = &player.browsers;
        assert!(player.read(None).unwrap().is_none(), "tabnya belum dibaca");
        let pages = vec![page("a", "Satu", true), page("b", "Dua", true)];
        let chrome = Browser {
            name: "chrome".into(),
            pages,
        };
        *fake.open.borrow_mut() = Some(vec![chrome]);
        *fake.reports.borrow_mut() = vec![report("chrome", song("Satu", true))];
        let first = player.read(None).unwrap().unwrap();
        assert_eq!(first.volume, Some(40));
        assert!(player.has_drifted(&first));
        assert_eq!(player.tabs(), [Tab::new("a", "Satu"), Tab::new("b", "Dua")]);
        player.send(Command::Next).unwrap();

        *fake.reports.borrow_mut() = vec![report("chrome", song("Dua", true))];
        let held = player.read(Some(&first)).unwrap().unwrap();
        assert_eq!(held.artwork.as_ref().unwrap().url, "Satu");
        assert!(!held.supports(Control::PlayPause) && held.supports(Control::Volume));
        assert!(!player.has_drifted(&held), "tidak ada yang perlu dibaca");
        assert!(player.send(Command::PlayPause).is_err());
        player.send(Command::Volume(20)).unwrap();
        let sent = [Command::Next, Command::Volume(20)];
        assert_eq!(
            *fake.sent.borrow(),
            sent.map(|sent| ("Chrome".into(), sent))
        );
        assert_eq!(fake.rereads.get(), 0);

        player.follow(&YoutubeTab::Latest);
        assert_eq!(player.read(None).unwrap().unwrap().track.name, "Dua");
        *fake.reports.borrow_mut() = vec![report("chrome", song("Tiga", true))];
        let waiting = player.read(None).unwrap().unwrap();
        assert_eq!(waiting.track.name, "Dua");
        assert_eq!(fake.rereads.get(), 1, "judul tabnya pasti baru berganti");
        assert!(player.has_drifted(&waiting));
    }

    #[test]
    fn browsers_that_cannot_be_read_are_trusted() {
        let player = Youtube::new(Fake::default());
        *player.browsers.open.borrow_mut() = Some(Vec::new());
        let reports = vec![report("firefox", song("Apa saja", true))];
        *player.browsers.reports.borrow_mut() = reports;
        let shown = player.read(None).unwrap().unwrap();
        assert_eq!(shown.track.name, "Apa saja");
        player.send(Command::PlayPause).unwrap();
        assert!(player.tabs().is_empty());
        player.browsers.reports.borrow_mut().clear();
        assert!(player.read(None).unwrap().is_none());
    }
}
