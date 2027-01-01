//! Membaca tab browser: berkala di threadnya sendiri, dan dengan pengenal buatan untuk browser yang
//! tidak memberi pengenal ke tabnya.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_secs(1);

/// Hasil pembacaan terakhir. Dibaca di threadnya sendiri, karena browser yang sibuk bisa lama
/// menjawab. Thread itu berhenti saat ini dilepas.
pub struct Watch<T> {
    latest: Arc<Mutex<Option<T>>>,
    /// Membuat semuanya langsung dibaca lagi.
    wake: Sender<()>,
}

impl<T: Clone + Send + 'static> Watch<T> {
    /// `start` dijalankan di thread itu, dan menghasilkan fungsi yang membaca semuanya satu kali.
    pub fn start<R: FnMut() -> T>(start: impl FnOnce() -> R + Send + 'static) -> Self {
        Self::every(INTERVAL, start)
    }

    fn every<R: FnMut() -> T>(
        interval: Duration,
        start: impl FnOnce() -> R + Send + 'static,
    ) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (wake, woken) = mpsc::channel();
        let shared = Arc::clone(&latest);
        thread::spawn(move || {
            let mut read = start();
            loop {
                let result = read();
                *shared.lock().unwrap() = Some(result);
                if let Err(RecvTimeoutError::Disconnected) = woken.recv_timeout(interval) {
                    return;
                }
                while woken.try_recv().is_ok() {}
            }
        });
        Self { latest, wake }
    }

    /// `None` bila belum selesai dibaca untuk pertama kalinya.
    pub fn latest(&self) -> Option<T> {
        self.latest.lock().unwrap().clone()
    }

    /// Membaca lagi tanpa menunggu giliran berikutnya.
    pub fn reread(&self) {
        // Gagal hanya bila threadnya sudah berhenti.
        let _ = self.wake.send(());
    }
}

/// Letak sebuah tab di browsernya.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub window: String,
    /// Urutannya di jendela itu.
    pub index: usize,
    pub title: String,
}

/// Pengenal tab untuk browser yang tidak punya, misalnya Safari. Pengenalnya mengikuti tabnya saat
/// judulnya berganti, saat dipindah, dan saat tab lain ditutup.
pub struct Ids {
    /// Awal semua pengenalnya.
    prefix: String,
    made: u32,
    known: Vec<(String, Place)>,
}

impl Ids {
    /// `prefix` berbeda setiap kali aplikasi ini dibuka, supaya pengenal yang tersimpan di pengaturan
    /// tidak kebetulan menunjuk ke tab lain.
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            made: 0,
            known: Vec::new(),
        }
    }

    /// Pengenal semua tab yang sekarang terbuka.
    pub fn of(&mut self, places: &[Place]) -> Vec<String> {
        // Dari yang paling pasti. Tab yang judul dan letaknya berganti sekaligus dianggap tab baru.
        let rules: [fn(&Place, &Place) -> bool; 4] = [
            |new, old| new == old,
            |new, old| (&new.title, &new.window) == (&old.title, &old.window),
            |new, old| new.title == old.title,
            |new, old| (new.index, &new.window) == (old.index, &old.window),
        ];
        let mut ids: Vec<Option<String>> = vec![None; places.len()];
        for same in rules {
            let missing = ids.iter_mut().zip(places).filter(|(id, _)| id.is_none());
            for (id, place) in missing {
                let found = self.known.iter().position(|(_, old)| same(place, old));
                *id = found.map(|found| self.known.remove(found).0);
            }
        }
        let ids: Vec<String> = ids
            .into_iter()
            .map(|id| id.unwrap_or_else(|| self.make()))
            .collect();
        self.known = ids.iter().cloned().zip(places.iter().cloned()).collect();
        ids
    }

    fn make(&mut self) -> String {
        self.made += 1;
        format!("{}.{}", self.prefix, self.made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_read_again_when_asked_until_it_is_dropped() {
        const LONG: Duration = Duration::from_secs(3_600);
        const WAIT: Duration = Duration::from_secs(20);
        let (sender, reads) = mpsc::channel();
        let watch = Watch::every(LONG, move || {
            let mut count = 0;
            move || {
                count += 1;
                sender.send(count).unwrap();
                count
            }
        });
        assert_eq!(reads.recv_timeout(WAIT), Ok(1));
        watch.reread();
        assert_eq!(reads.recv_timeout(WAIT), Ok(2));
        assert!(watch.latest().is_some());
        drop(watch);
        let ended = reads.recv_timeout(WAIT);
        assert_eq!(ended, Err(RecvTimeoutError::Disconnected));
    }

    /// Tab di dua jendela, ditulis seperti `a:Satu Dua`.
    fn places(windows: &[&str]) -> Vec<Place> {
        let tabs = |line: &&str| {
            let (window, titles) = line.split_once(':').unwrap();
            let place = |(index, title): (usize, &str)| Place {
                window: window.into(),
                index,
                title: title.into(),
            };
            let titles = titles.split_whitespace().enumerate();
            titles.map(place).collect::<Vec<_>>()
        };
        windows.iter().flat_map(tabs).collect()
    }

    #[test]
    fn a_tab_keeps_its_id_wherever_it_goes() {
        let mut ids = Ids::new("x");
        for (windows, expected) in [
            (&["a:Satu Dua Tiga", "b:Satu"][..], "x.1 x.2 x.3 x.4"),
            // Videonya berganti.
            (&["a:Satu Empat Tiga", "b:Satu"], "x.1 x.2 x.3 x.4"),
            // Tab pertama ditutup.
            (&["a:Empat Tiga", "b:Satu"], "x.2 x.3 x.4"),
            // Jendela lain di depan, dan sebuah tab baru.
            (&["b:Satu Lima", "a:Empat Tiga"], "x.4 x.5 x.2 x.3"),
            // Dipindah ke jendela lain.
            (&["b:Satu Lima Tiga", "a:Empat"], "x.4 x.5 x.3 x.2"),
            (&["b:Lima Satu Tiga"], "x.5 x.4 x.3"),
            (&[], ""),
            (&["b:Lima"], "x.6"),
        ] {
            assert_eq!(ids.of(&places(windows)).join(" "), expected, "{windows:?}");
        }
    }
}
