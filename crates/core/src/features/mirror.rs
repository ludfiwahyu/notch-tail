//! Cermin: gambar kamera di samping pemutar.
//!
//! Kamera tidak pernah menyala selama notch tertutup.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

/// Alasan kamera tidak menyala.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    /// Pengguna tidak mengizinkannya.
    Denied,
    /// Tidak ada kamera, atau kameranya tidak bisa dipakai.
    Missing,
}

/// Kamera yang sedang menyala, dan mati begitu dilepas.
pub trait Camera: Sized + Send + 'static {
    /// Meminta izin bila belum pernah ditanyakan, dan menunggu jawabannya.
    fn ask() {}

    /// Bisa makan waktu sedetik.
    fn open() -> Result<Self, Failure>;

    /// `false` setelah kameranya mati sendiri, misalnya karena dicabut.
    fn is_running(&self) -> bool {
        true
    }
}

/// Kamera yang sedang dinyalakan. `None` berarti izinnya sudah dijawab.
type Starting<C> = Receiver<Option<Result<C, Failure>>>;

pub struct Mirror<C> {
    expanded: bool,
    starting: Option<Starting<C>>,
    camera: Option<C>,
    denied: bool,
}

impl<C> Default for Mirror<C> {
    fn default() -> Self {
        Self {
            expanded: false,
            starting: None,
            camera: None,
            denied: false,
        }
    }
}

impl<C: Camera> Mirror<C> {
    /// `None` selama kameranya mati atau baru dinyalakan.
    pub fn camera(&self) -> Option<&C> {
        self.camera.as_ref()
    }

    /// Kamera terakhir kali tidak diizinkan.
    pub fn is_denied(&self) -> bool {
        self.denied
    }

    /// Tombol di atas notch.
    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
        if self.expanded {
            self.start();
        } else {
            self.stop();
        }
    }

    /// Klik di cerminnya. Mengembalikan `true` bila izinnya harus diubah di pengaturan sistem.
    pub fn tap(&mut self) -> bool {
        if self.camera.is_some() {
            self.stop();
            return false;
        }
        // Setelah izinnya diubah, klik berikutnya mencoba lagi.
        let denied = std::mem::take(&mut self.denied);
        if !denied {
            self.start();
        }
        denied
    }

    fn start(&mut self) {
        if self.starting.is_some() || self.camera.is_some() {
            return;
        }
        self.denied = false;
        let (sender, starting) = mpsc::channel();
        self.starting = Some(starting);
        thread::spawn(move || {
            C::ask();
            // Gagal bila cerminnya sudah ditutup lagi sebelum dijawab.
            if sender.send(None).is_ok() {
                // Kamera yang tidak jadi dipakai langsung dilepas.
                let _ = sender.send(Some(C::open()));
            }
        });
    }

    /// Mematikan kameranya. Tempatnya di notch yang terbuka tetap ada.
    pub fn stop(&mut self) {
        self.starting = None;
        self.camera = None;
    }

    /// Dipanggil tiap tick selama pemutar terbuka. Mengembalikan apakah cerminnya tampil.
    pub fn follow(&mut self, enabled: bool) -> bool {
        if !enabled {
            self.stop();
            return false;
        }
        self.camera = self.camera.take().filter(C::is_running);
        while let Some(starting) = &self.starting {
            match starting.try_recv() {
                Ok(None) => continue,
                Ok(Some(Ok(camera))) => self.camera = Some(camera),
                Ok(Some(Err(failure))) => self.denied = failure == Failure::Denied,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {}
            }
            self.starting = None;
        }
        self.expanded
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn wait(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// Mengikuti cerminnya sampai kameranya menyala atau gagal.
    fn settle<C: Camera>(mirror: &mut Mirror<C>) {
        wait("kameranya tidak menjawab", || {
            mirror.follow(true);
            mirror.starting.is_none()
        });
    }

    #[test]
    fn the_camera_is_only_on_while_the_mirror_is_used() {
        static ON: AtomicUsize = AtomicUsize::new(0);
        static PLUGGED_IN: AtomicBool = AtomicBool::new(true);
        struct Working;
        impl Camera for Working {
            fn open() -> Result<Self, Failure> {
                ON.fetch_add(1, Ordering::SeqCst);
                Ok(Self)
            }

            fn is_running(&self) -> bool {
                PLUGGED_IN.load(Ordering::SeqCst)
            }
        }
        impl Drop for Working {
            fn drop(&mut self) {
                ON.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let on = || ON.load(Ordering::SeqCst);

        let mut mirror = Mirror::<Working>::default();
        assert!(!mirror.follow(true));
        assert_eq!(on(), 0);
        mirror.toggle();
        settle(&mut mirror);
        assert!(mirror.camera().is_some() && mirror.follow(true));
        assert_eq!(on(), 1);

        // Notch-nya ditutup. Cerminnya tetap punya tempat, dan menyala lagi bila diklik.
        mirror.stop();
        assert_eq!(on(), 0);
        assert!(mirror.follow(true));
        assert!(!mirror.tap());
        settle(&mut mirror);
        assert_eq!(on(), 1);
        assert!(!mirror.tap(), "klik berikutnya mematikannya");
        assert_eq!(on(), 0);

        mirror.tap();
        settle(&mut mirror);
        PLUGGED_IN.store(false, Ordering::SeqCst);
        mirror.follow(true);
        assert!(mirror.camera().is_none(), "kameranya dicabut");
        PLUGGED_IN.store(true, Ordering::SeqCst);

        mirror.tap();
        settle(&mut mirror);
        assert!(!mirror.follow(false), "tombolnya dimatikan di pengaturan");
        assert_eq!(on(), 0);
        mirror.toggle();
        assert!(!mirror.follow(true));
        assert_eq!(on(), 0);
    }

    #[test]
    fn a_refused_camera_leads_to_the_system_settings_once() {
        static ALLOWED: AtomicBool = AtomicBool::new(false);
        struct Private;
        impl Camera for Private {
            fn open() -> Result<Self, Failure> {
                let allowed = ALLOWED.load(Ordering::SeqCst);
                allowed.then_some(Self).ok_or(Failure::Denied)
            }
        }
        let mut mirror = Mirror::<Private>::default();
        mirror.toggle();
        settle(&mut mirror);
        assert!(mirror.is_denied() && mirror.camera().is_none());
        assert!(mirror.tap(), "izinnya harus diubah dulu");
        ALLOWED.store(true, Ordering::SeqCst);
        assert!(!mirror.tap(), "lalu dicoba lagi");
        settle(&mut mirror);
        assert!(!mirror.is_denied() && mirror.camera().is_some());
    }

    #[test]
    fn a_computer_without_a_camera_is_not_a_refusal() {
        struct Nothing;
        impl Camera for Nothing {
            fn open() -> Result<Self, Failure> {
                Err(Failure::Missing)
            }
        }
        let mut mirror = Mirror::<Nothing>::default();
        mirror.toggle();
        settle(&mut mirror);
        assert!(mirror.camera().is_none() && !mirror.is_denied());
        assert!(!mirror.tap());
    }

    #[test]
    fn the_camera_stays_off_if_the_mirror_closes_before_the_answer() {
        static ANSWER: Mutex<()> = Mutex::new(());
        static ASKED: AtomicBool = AtomicBool::new(false);
        static ANSWERED: AtomicBool = AtomicBool::new(false);
        static OPENED: AtomicBool = AtomicBool::new(false);
        struct Slow;
        impl Camera for Slow {
            fn ask() {
                ASKED.store(true, Ordering::SeqCst);
                drop(ANSWER.lock());
                ANSWERED.store(true, Ordering::SeqCst);
            }

            fn open() -> Result<Self, Failure> {
                OPENED.store(true, Ordering::SeqCst);
                Ok(Self)
            }
        }
        let question = ANSWER.lock().unwrap();
        let mut mirror = Mirror::<Slow>::default();
        mirror.toggle();
        wait("izinnya tidak ditanyakan", || ASKED.load(Ordering::SeqCst));
        mirror.stop();
        drop(question);
        wait("tidak dijawab", || ANSWERED.load(Ordering::SeqCst));
        thread::sleep(Duration::from_millis(50));
        assert!(!OPENED.load(Ordering::SeqCst));
    }
}
