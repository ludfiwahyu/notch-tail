//! Browser di macOS: medianya dari Now Playing, dan tab YouTube-nya dari Apple Event.
//!
//! Hanya browser yang sudah memutar sesuatu yang ditanyai, karena setiap browser memunculkan dialog
//! izinnya sendiri. Yang dibaca hanya nama tabnya, tidak pernah isi halamannya.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::{mem, process};

use notch_tail_core::features::music::sources::tabs::{Ids, Place, Watch};
use notch_tail_core::features::music::sources::youtube::{self, Browser, Page, Report};
use objc2::rc::autoreleasepool;
use objc2_foundation::NSAppleEventDescriptor;

use crate::features::music::sources::apple_event::{
    App, Descriptor, PERMISSION_TIMEOUT_SECONDS, TIMEOUT_SECONDS, every, items, property_of, text,
};
use crate::features::music::sources::now_playing::Reader;
use crate::features::music::{Command, Error, Playback, Player};

const WINDOW: &[u8; 4] = b"cwin";
const ID: &[u8; 4] = b"ID  ";
const NAME: &[u8; 4] = b"pnam";
/// Kode dari scripting.sdef milik Chromium.
const CHROMIUM_TAB: &[u8; 4] = b"CrTb";
const PLAYING_AUDIO: &[u8; 4] = b"CrAu";
/// Kode dari Safari.sdef.
const SAFARI_TAB: &[u8; 4] = b"bTab";
/// Tanda untuk tab yang sedang berbunyi.
const SOUND: &str = "audio";

/// Istilah AppleScript yang dipakai sebuah browser.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Terms {
    Chromium,
    Safari,
    /// Tabnya tidak bisa dibaca.
    None,
}

#[derive(Debug)]
struct Known {
    id: &'static str,
    terms: Terms,
}

const KNOWN: [Known; 13] = [
    browser("com.google.Chrome", Terms::Chromium),
    browser("com.google.Chrome.beta", Terms::Chromium),
    browser("com.google.Chrome.dev", Terms::Chromium),
    browser("com.google.Chrome.canary", Terms::Chromium),
    browser("org.chromium.Chromium", Terms::Chromium),
    browser("com.microsoft.edgemac", Terms::Chromium),
    browser("com.brave.Browser", Terms::Chromium),
    browser("com.vivaldi.Vivaldi", Terms::Chromium),
    browser("com.operasoftware.Opera", Terms::Chromium),
    browser("company.thebrowser.Browser", Terms::Chromium),
    browser("com.apple.Safari", Terms::Safari),
    browser("com.apple.SafariTechnologyPreview", Terms::Safari),
    browser("org.mozilla.firefox", Terms::None),
];

const fn browser(id: &'static str, terms: Terms) -> Known {
    Known { id, terms }
}

/// Browser pemilik aplikasi itu. ID situs yang dipasang sebagai aplikasi diawali ID browsernya,
/// misalnya `com.google.Chrome.app.cinhimbnkkaeohfgghhklpknlkffjgod`.
fn known(app: &str) -> Option<&'static Known> {
    let owns = |known: &&Known| {
        let rest = app.strip_prefix(known.id);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let owners = KNOWN.iter().filter(owns);
    owners.max_by_key(|known| known.id.len())
}

pub struct Browsers {
    media: Reader,
    /// Browser yang pernah memutar sesuatu.
    used: Arc<Mutex<Vec<&'static Known>>>,
    tabs: Watch<Vec<Reading>>,
}

/// Tab YouTube di sebuah browser, atau `None` bila tidak bisa dibaca.
#[derive(Clone)]
struct Reading {
    id: &'static str,
    pages: Option<Vec<Page>>,
}

impl Browsers {
    pub fn watch() -> Self {
        let used = Arc::<Mutex<Vec<_>>>::default();
        let shared = Arc::clone(&used);
        Self {
            media: Reader::start(),
            used,
            tabs: Watch::start(move || {
                let mut tabs = Tabs::default();
                move || {
                    let used = shared.lock().unwrap().clone();
                    autoreleasepool(|_| tabs.read(&used))
                }
            }),
        }
    }
}

impl youtube::Browsers for Browsers {
    fn reports(&self) -> Result<Vec<Report>, Error> {
        let report = self.media.latest();
        let report = report.and_then(|song| Some((known(&song.app)?, song)));
        let Some((known, song)) = report else {
            return Ok(Vec::new());
        };
        let is_new = {
            let mut used = self.used.lock().unwrap();
            let is_new = used.iter().all(|used| used.id != known.id);
            if is_new {
                used.push(known);
            }
            is_new
        };
        if is_new {
            self.tabs.reread();
        }
        // Ditunggu sampai tabnya dibaca, supaya media dari halaman lain tidak sempat tampil.
        let readings = self.tabs.latest().unwrap_or_default();
        let is_read = readings.iter().any(|reading| reading.id == known.id);
        let report = is_read.then(|| Report {
            browser: known.id.into(),
            song,
        });
        Ok(report.into_iter().collect())
    }

    fn open(&self) -> Option<Vec<Browser>> {
        let browser = |reading: Reading| {
            Some(Browser {
                name: reading.id.into(),
                pages: reading.pages?,
            })
        };
        let readings = self.tabs.latest()?;
        Some(readings.into_iter().filter_map(browser).collect())
    }

    fn reread(&self) {
        self.tabs.reread();
    }

    fn send(&self, _app: &str, command: Command) -> Result<(), Error> {
        self.media.send(command)
    }

    /// Laporannya sudah ada di memori, jadi murah dibaca seluruhnya.
    fn has_drifted(&self, _song: &Playback) -> bool {
        true
    }
}

/// Pembaca tab. Hanya dipakai di threadnya sendiri.
#[derive(Default)]
struct Tabs {
    /// Proses yang pernah ditanyai, dan apakah pengguna menjawab dialog izinnya.
    asked: HashMap<i32, bool>,
    /// Pengenal tab Safari untuk setiap prosesnya.
    ids: HashMap<i32, Ids>,
    last: Vec<Reading>,
}

impl Tabs {
    fn read(&mut self, browsers: &[&'static Known]) -> Vec<Reading> {
        let old = mem::take(&mut self.last);
        for known in browsers {
            let pages = match self.pages(known) {
                Ok(pages) => Some(pages),
                // Browsernya hanya lambat menjawab, jadi tabnya dianggap masih sama.
                Err(Error::Timeout) => {
                    let old = old.iter().find(|old| old.id == known.id);
                    old.and_then(|old| old.pages.clone())
                }
                Err(_) => None,
            };
            let id = known.id;
            self.last.push(Reading { id, pages });
        }
        self.last.clone()
    }

    fn pages(&mut self, known: &Known) -> Result<Vec<Page>, Error> {
        let app = App::running(known.id).ok_or(Error::Other(0))?;
        match known.terms {
            Terms::Chromium => self.chromium(app),
            Terms::Safari => self.safari(app),
            Terms::None => Err(Error::Other(0)),
        }
    }

    fn chromium(&mut self, app: App) -> Result<Vec<Page>, Error> {
        let tabs = every(CHROMIUM_TAB, &every(WINDOW, &everything()));
        let names = flat(&self.ask(app, &property_of(NAME, &tabs))?);
        let ids = flat(&self.ask(app, &property_of(ID, &tabs))?);
        let sounds = match self.ask(app, &property_of(PLAYING_AUDIO, &tabs)) {
            Ok(sounds) => Some(flat(&sounds)),
            Err(Error::Timeout) => return Err(Error::Timeout),
            // Hanya ada di versi yang baru.
            Err(_) => None,
        };
        // Sebuah tab dibuka atau ditutup di antara dua pertanyaannya.
        let count = sounds.as_ref().map_or(names.len(), Vec::len);
        if ids.len() != names.len() || count != names.len() {
            return Err(Error::Timeout);
        }
        let page = |(index, name): (usize, &Descriptor)| {
            let id = format!("{}.{}", app.process(), text(&ids[index]));
            let marks = sounds.as_ref().map(|sounds| {
                let sounds = sounds[index].booleanValue() != 0;
                sounds.then(|| SOUND.to_string()).into_iter().collect()
            });
            let page = Page::of_tab(id, &text(name))?;
            Some(Page { marks, ..page })
        };
        Ok(names.iter().enumerate().filter_map(page).collect())
    }

    /// Safari tidak memberi pengenal ke tabnya, dan tidak memberi tahu tab mana yang berbunyi.
    fn safari(&mut self, app: App) -> Result<Vec<Page>, Error> {
        let windows = every(WINDOW, &everything());
        let tabs = every(SAFARI_TAB, &windows);
        let windows = self.ask(app, &property_of(ID, &windows))?;
        let names = self.ask(app, &property_of(NAME, &tabs))?;
        // Sebuah jendela dibuka atau ditutup di antara dua pertanyaannya.
        if windows.len() != names.len() {
            return Err(Error::Timeout);
        }
        let mut places = Vec::new();
        for (window, names) in windows.iter().zip(&names) {
            let window = text(window);
            places.extend(items(names).iter().enumerate().map(|(index, name)| Place {
                window: window.clone(),
                index,
                title: text(name),
            }));
        }
        let prefix = || Ids::new(format!("{}.{}", process::id(), app.process()));
        let ids = self.ids.entry(app.process()).or_insert_with(prefix);
        let ids = ids.of(&places).into_iter();
        let page = |(id, place): (String, &Place)| {
            let page = Page::of_tab(id, &place.title)?;
            Some(Page {
                marks: None,
                ..page
            })
        };
        Ok(ids.zip(&places).filter_map(page).collect())
    }

    /// Nilai `object` di setiap jendela. Permintaan pertama ke sebuah browser memunculkan dialog
    /// izinnya, jadi jawabannya ditunggu lebih lama. Dialog yang dibiarkan pengguna tidak dimunculkan
    /// lagi.
    fn ask(&mut self, app: App, object: &NSAppleEventDescriptor) -> Result<Vec<Descriptor>, Error> {
        let answer = match self.asked.get(&app.process()) {
            Some(true) => app.get_object(TIMEOUT_SECONDS, object),
            Some(false) => Err(Error::NotPermitted),
            None => {
                let answer = app.get_object(PERMISSION_TIMEOUT_SECONDS, object);
                let is_ignored = matches!(answer, Err(Error::Timeout));
                self.asked.insert(app.process(), !is_ignored);
                answer
            }
        };
        answer.map(|windows| items(&windows))
    }
}

/// Aplikasinya sendiri, sebagai wadah semua jendelanya.
fn everything() -> Descriptor {
    NSAppleEventDescriptor::nullDescriptor()
}

/// Semua tab, dari jawaban yang dikelompokkan per jendela.
fn flat(windows: &[Descriptor]) -> Vec<Descriptor> {
    windows.iter().flat_map(|window| items(window)).collect()
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;
    use notch_tail_core::features::music::sources::youtube::Browsers as _;

    #[test]
    fn apps_belong_to_the_browser_that_installed_them() {
        for (app, id) in [
            ("com.google.Chrome", "com.google.Chrome"),
            ("com.google.Chrome.beta", "com.google.Chrome.beta"),
            ("com.google.Chrome.app.cinhimbnkkae", "com.google.Chrome"),
            ("com.apple.Safari", "com.apple.Safari"),
            (
                "com.apple.SafariTechnologyPreview",
                "com.apple.SafariTechnologyPreview",
            ),
        ] {
            assert_eq!(known(app).map(|known| known.id), Some(id), "{app}");
        }
        for app in ["com.spotify.client", "com.google.ChromeRemoteDesktop", ""] {
            assert!(known(app).is_none(), "{app}");
        }
    }

    /// Cek manual: putar sebuah video YouTube. Hanya tab YouTube yang ditulis.
    /// `cargo test print_tabs -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh browser yang sedang memutar YouTube, dan izin Automation"]
    fn print_tabs() {
        let browsers = Browsers::watch();
        for _ in 0..10 {
            for report in browsers.reports().unwrap() {
                println!("{}: {}", report.browser, report.song.track.name);
            }
            for browser in browsers.open().unwrap_or_default() {
                println!("{}:", browser.name);
                for page in browser.pages {
                    println!("  {page:?}");
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}
