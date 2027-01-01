//! Browser di Windows: medianya dari sesi media, dan tab YouTube-nya dari UI Automation.
//!
//! Yang dibaca hanya bingkai jendelanya, tidak pernah isi halamannya. Menanyakan jenis atau nama
//! sesuatu di dalam halaman membuat browser mengira ada pembaca layar, lalu semua halaman ikut lambat.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use notch_tail_core::features::music::sources::tabs::Watch;
use notch_tail_core::features::music::sources::youtube::{self, Browser, Page, Report};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetUBound};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition,
    IUIAutomationElement, IUIAutomationElementArray, TreeScope_Children, TreeScope_Descendants,
    UIA_ClassNamePropertyId, UIA_ControlTypePropertyId, UIA_NamePropertyId,
    UIA_NativeWindowHandlePropertyId, UIA_PROPERTY_ID, UIA_TabItemControlTypeId,
};
use windows::core::{Result, init_mta};

use crate::features::music::sources::now_playing::{self, NowPlaying};
use crate::features::music::{Command, Error, Playback};
use crate::utils::{apps, audio};

/// Jendela yang bagian tabnya tidak ditemukan dicari lagi setelah selama ini.
const RETRY: Duration = Duration::from_secs(20);
/// Browser yang tidak menjawab dalam sekian milidetik dilewati.
const TIMEOUT_MS: u32 = 1_000;
/// Bagian tab Chrome ditemukan jauh sebelum sebanyak ini.
const MOST_ELEMENTS: usize = 600;

struct Known {
    /// Nama programnya, dengan huruf kecil dan tanpa `.exe`.
    program: &'static str,
    /// Bagian dari ID sesi medianya, juga dengan huruf kecil.
    id: &'static str,
    /// Bagian tabnya dibuat Chromium, jadi bisa dibaca. Firefox menyalakan mode aksesibilitasnya
    /// begitu ditanya apa pun, dan yang lain menggambar tabnya sendiri.
    has_strip: bool,
}

const KNOWN: [Known; 10] = [
    browser("chrome", "chrome", true),
    browser("msedge", "msedge", true),
    browser("brave", "brave", true),
    browser("chromium", "chromium", true),
    browser("thorium", "thorium", true),
    browser("vivaldi", "vivaldi", false),
    browser("opera", "opera", false),
    browser("arc", "browsercompany", false),
    browser("duckduckgo", "duckduckgo", false),
    browser("firefox", "firefox", false),
];

const fn browser(program: &'static str, id: &'static str, has_strip: bool) -> Known {
    Known {
        program,
        id,
        has_strip,
    }
}

/// Nama browser pemilik sesi media itu.
fn name_of(app: &str) -> Option<&'static str> {
    let app = app.to_lowercase();
    // ID Firefox dan turunannya adalah hash folder pemasangannya, misalnya `308046B0AF4A39CB`.
    if app.len() == 16 && app.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Some("firefox");
    }
    let known = KNOWN.iter().find(|known| app.contains(known.id));
    known.map(|known| known.program)
}

pub struct Browsers {
    media: NowPlaying,
    tabs: Watch<Vec<Browser>>,
}

impl Browsers {
    pub fn watch() -> Self {
        Self {
            media: NowPlaying::new(|app| name_of(app).is_some()),
            tabs: Watch::start(|| {
                let mut reader = Reader::new()
                    .inspect_err(|error| eprintln!("tab browser tidak bisa dibaca: {error}"))
                    .ok();
                move || reader.as_mut().map_or(Vec::new(), Reader::read)
            }),
        }
    }
}

impl youtube::Browsers for Browsers {
    fn reports(&self) -> std::result::Result<Vec<Report>, Error> {
        let mut reports = Vec::new();
        for session in self.media.sessions() {
            if let Some(song) = now_playing::playback(&session)?
                && let Some(browser) = name_of(&song.app)
            {
                let browser = browser.to_string();
                reports.push(Report { browser, song });
            }
        }
        Ok(reports)
    }

    fn open(&self) -> Option<Vec<Browser>> {
        self.tabs.latest()
    }

    fn reread(&self) {
        self.tabs.reread();
    }

    fn fill_artwork(&self, song: &mut Playback, previous: Option<&Playback>) {
        if let Some(session) = self.media.session_of(&song.app) {
            self.media.fill_artwork(song, previous, &session);
        }
    }

    fn volume(&self, app: &str) -> Option<i64> {
        audio::volume(app)
    }

    fn send(&self, app: &str, command: Command) -> std::result::Result<(), Error> {
        let session = self.media.session_of(app).ok_or(Error::Other(0))?;
        now_playing::send(&session, command)
    }

    fn has_drifted(&self, song: &Playback) -> bool {
        let session = self.media.session_of(&song.app);
        session.is_none_or(|session| now_playing::has_drifted(&session, song))
    }
}

/// Bagian jendela yang berisi semua tabnya.
struct Strip {
    /// `None` bila tidak ditemukan.
    element: Option<IUIAutomationElement>,
    searched_at: Instant,
}

/// Semua objeknya hanya dipakai di thread yang membuatnya.
struct Reader {
    automation: IUIAutomation2,
    anything: IUIAutomationCondition,
    is_tab: IUIAutomationCondition,
    /// Yang ikut dibaca bersama elemennya: pegangan jendelanya, rupanya, atau namanya.
    handle: IUIAutomationCacheRequest,
    look: IUIAutomationCacheRequest,
    name: IUIAutomationCacheRequest,
    strips: HashMap<isize, Strip>,
}

impl Reader {
    fn new() -> Result<Self> {
        init_mta()?;
        // SAFETY: COM sudah dimulai, dan objeknya tetap di thread ini.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(TIMEOUT_MS)?;
            automation.SetTransactionTimeout(TIMEOUT_MS)?;
            let request = |properties: &[UIA_PROPERTY_ID]| {
                let request = automation.CreateCacheRequest()?;
                // Tampilan lainnya menanyakan jenis setiap elemen, juga yang di dalam halaman.
                request.SetTreeFilter(&automation.RawViewCondition()?)?;
                for property in properties {
                    request.AddProperty(*property)?;
                }
                Result::Ok(request)
            };
            let tab = VARIANT::from(UIA_TabItemControlTypeId.0);
            Ok(Self {
                anything: automation.CreateTrueCondition()?,
                is_tab: automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &tab)?,
                handle: request(&[UIA_NativeWindowHandlePropertyId])?,
                look: request(&[UIA_ClassNamePropertyId, UIA_ControlTypePropertyId])?,
                name: request(&[UIA_NamePropertyId])?,
                strips: HashMap::new(),
                automation,
            })
        }
    }

    fn read(&mut self) -> Vec<Browser> {
        let mut browsers: Vec<Browser> = Vec::new();
        let windows = apps::windows();
        self.strips
            .retain(|strip, _| windows.iter().any(|window| window.0 as isize == *strip));
        for window in windows {
            let path = apps::path(window);
            let program = path.as_deref().map_or("", apps::program).to_lowercase();
            let Some(known) = KNOWN.iter().find(|known| known.program == program) else {
                continue;
            };
            let tabs = known.has_strip.then(|| self.tabs(window)).flatten();
            let is_read = tabs.is_some();
            let mut pages = tabs.unwrap_or_default();
            if pages.is_empty() {
                // Di layar penuh hanya tab yang tampil yang diketahui, dari judul jendelanya.
                let id = format!("window:{}", window.0 as isize);
                pages.extend(Page::of_window(id, &apps::title(window)));
            }
            let name = known.program;
            if let Some(browser) = browsers.iter_mut().find(|browser| browser.name == name) {
                browser.pages.extend(pages);
            } else if is_read || !pages.is_empty() {
                let name = name.to_string();
                browsers.push(Browser { name, pages });
            }
        }
        browsers
    }

    /// Tab YouTube di jendela itu. `None` bila bagian tabnya tidak bisa dibaca.
    fn tabs(&mut self, window: HWND) -> Option<Vec<Page>> {
        let key = window.0 as isize;
        let waits = |strip: &Strip| strip.element.is_some() || strip.searched_at.elapsed() < RETRY;
        if !self.strips.get(&key).is_some_and(waits) {
            let strip = Strip {
                element: self.search(window).ok().flatten(),
                searched_at: Instant::now(),
            };
            self.strips.insert(key, strip);
        }
        let strip = self.strips.get(&key)?;
        let pages = self.pages(strip.element.as_ref()?);
        if pages.is_err() {
            // Jendelanya sibuk atau bagian tabnya diganti browsernya.
            self.strips.get_mut(&key)?.element = None;
        }
        pages.ok()
    }

    fn pages(&self, strip: &IUIAutomationElement) -> Result<Vec<Page>> {
        let mut pages = Vec::new();
        for tab in self.tabs_in(strip)? {
            // SAFETY: elemennya milik thread ini.
            let name = unsafe { tab.CachedName()? };
            // ID dibaca satu per satu, jadi hanya untuk tab YouTube.
            if let Some(mut page) = Page::of_tab(String::new(), &String::from_utf16_lossy(&name)) {
                page.tab.id = id(&tab)?;
                pages.push(page);
            }
        }
        Ok(pages)
    }

    fn tabs_in(&self, strip: &IUIAutomationElement) -> Result<Vec<IUIAutomationElement>> {
        // SAFETY: elemennya milik thread ini.
        unsafe {
            elements(&strip.FindAllBuildCache(TreeScope_Descendants, &self.is_tab, &self.name)?)
        }
    }

    /// Mencari bagian jendela yang berisi tabnya, tanpa masuk ke halamannya.
    fn search(&self, window: HWND) -> Result<Option<IUIAutomationElement>> {
        // SAFETY: elemennya milik thread ini. Jendela yang sudah tidak ada membuat fungsinya gagal.
        unsafe {
            let top = self.automation.ElementFromHandle(window)?;
            let children =
                top.FindAllBuildCache(TreeScope_Children, &self.anything, &self.handle)?;
            // Jendela anak berisi halamannya, jadi bahkan jenisnya tidak ditanyakan.
            let is_frame = |child: &IUIAutomationElement| {
                let window = child.CachedNativeWindowHandle();
                window.is_ok_and(|window| window.is_invalid())
            };
            let mut queue: VecDeque<_> =
                elements(&children)?.into_iter().filter(is_frame).collect();
            let mut seen = 0;
            while let Some(parent) = queue.pop_front() {
                let children =
                    parent.FindAllBuildCache(TreeScope_Children, &self.anything, &self.look)?;
                for child in elements(&children)? {
                    seen += 1;
                    if child.CachedControlType()? == UIA_TabItemControlTypeId {
                        return Ok(Some(parent));
                    }
                    let class = String::from_utf16_lossy(&child.CachedClassName()?);
                    if class.contains("TabStrip") && !self.tabs_in(&child)?.is_empty() {
                        return Ok(Some(child));
                    }
                    // Isi elemen ini adalah halaman web.
                    if !class.contains("Web") {
                        queue.push_back(child);
                    }
                }
                if seen > MOST_ELEMENTS {
                    break;
                }
            }
        }
        Ok(None)
    }
}

fn elements(list: &IUIAutomationElementArray) -> Result<Vec<IUIAutomationElement>> {
    // SAFETY: indeksnya selalu lebih kecil dari panjangnya.
    unsafe {
        (0..list.Length()?)
            .map(|index| list.GetElement(index))
            .collect()
    }
}

/// Pengenal tab selama browsernya terbuka, misalnya `42.67334.4.0.0.93`.
fn id(tab: &IUIAutomationElement) -> Result<String> {
    // SAFETY: isinya selalu bilangan 32 bit, dan daftarnya dilepas setelah disalin.
    unsafe {
        let list = tab.GetRuntimeId()?;
        let part = |index: i32| {
            let mut part = 0i32;
            SafeArrayGetElement(list, &index, (&raw mut part).cast()).map(|()| part.to_string())
        };
        let parts: Result<Vec<_>> =
            SafeArrayGetUBound(list, 1).and_then(|last| (0..=last).map(part).collect());
        SafeArrayDestroy(list)?;
        Ok(parts?.join("."))
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::features::music::Player;
    use notch_tail_core::features::music::sources::youtube::Youtube;

    #[test]
    fn browsers_are_recognised_by_their_media_session() {
        for (app, name) in [
            ("Chrome", "chrome"),
            ("Chrome.UserData.Profile1", "chrome"),
            ("MSEdge", "msedge"),
            ("Brave", "brave"),
            ("OperaSoftware.OperaWebBrowser.1638", "opera"),
            ("TheBrowserCompany.Arc_ttt1ap7aakyb4!Arc", "arc"),
            ("308046B0AF4A39CB", "firefox"),
            ("Mozilla.Firefox_n80bbvh6b1yt2!App", "firefox"),
        ] {
            assert_eq!(name_of(app), Some(name), "{app}");
        }
        for app in [
            "Spotify.exe",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "",
        ] {
            assert_eq!(name_of(app), None, "{app}");
        }
        for known in &KNOWN {
            assert_eq!(known.program, known.program.to_lowercase());
            assert_eq!(known.id, known.id.to_lowercase());
        }
    }

    /// Cek manual: putar sebuah video YouTube. Hanya membaca.
    /// `cargo test -p notch-tail-windows print_followed_tab -- --ignored --nocapture`
    #[test]
    #[ignore = "tergantung video yang sedang diputar"]
    fn print_followed_tab() {
        init_mta().unwrap();
        let player = Youtube::new(Browsers::watch());
        let mut previous = None;
        for _ in 0..4 {
            thread::sleep(Duration::from_millis(700));
            let started = Instant::now();
            let song = player.read(previous.as_ref()).unwrap();
            let took = started.elapsed();
            match &song {
                Some(song) => println!(
                    "{took:?} {} — {}  {} / {} ms, diputar: {}, sampul: {}",
                    song.track.name,
                    song.track.artist,
                    song.position_ms(),
                    song.track.duration_ms,
                    song.playing,
                    song.artwork.is_some() || !song.track.artwork_url.is_empty(),
                ),
                None => println!("{took:?} tidak ada"),
            }
            previous = song;
        }
        println!("{:?}", player.tabs());
    }

    /// Cek manual: buka beberapa tab YouTube. Hanya membaca, dan hanya tab YouTube yang ditulis.
    /// `cargo test -p notch-tail-windows print_tabs -- --ignored --nocapture`
    #[test]
    #[ignore = "tergantung tab yang sedang terbuka"]
    fn print_tabs() {
        let mut reader = Reader::new().unwrap();
        for _ in 0..3 {
            let started = Instant::now();
            let browsers = reader.read();
            println!("{:?}", started.elapsed());
            for browser in browsers {
                println!("{}:", browser.name);
                for page in browser.pages {
                    println!("  {page:?}");
                }
            }
        }
    }
}
