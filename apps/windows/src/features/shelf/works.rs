//! Aksi rak yang lama. Dijalankan di thread lain, dan hasilnya dititipkan di rak.

use std::cell::Cell;
use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use windows::core::init_mta;

/// File baru, atau nomor kesalahannya di `Strings::shelf_failures`.
pub type Outcome = Result<PathBuf, usize>;

pub struct Works {
    sender: Sender<Outcome>,
    finished: Receiver<Outcome>,
    /// Yang belum selesai, atau yang hasilnya belum diambil.
    running: Cell<usize>,
}

impl Works {
    pub fn new() -> Self {
        let (sender, finished) = mpsc::channel();
        Self {
            sender,
            finished,
            running: Cell::default(),
        }
    }

    /// `failure` adalah nomor kesalahannya bila `make` gagal.
    pub fn start<E: Error>(
        &self,
        failure: usize,
        make: impl FnOnce() -> Result<PathBuf, E> + Send + 'static,
    ) {
        self.running.set(self.running.get() + 1);
        let done = Done {
            sender: self.sender.clone(),
            outcome: Err(failure),
        };
        thread::spawn(move || {
            let mut done = done;
            // Gagal hanya bila memorinya habis, dan aksinya sendiri akan melaporkannya.
            let _apartment = init_mta();
            match make() {
                Ok(path) => done.outcome = Ok(path),
                Err(error) => eprintln!("aksi rak gagal: {error}"),
            }
        });
    }

    /// Hasil berikutnya, bila sudah ada.
    pub fn take(&self) -> Option<Outcome> {
        let outcome = self.finished.try_recv().ok()?;
        self.running.set(self.running.get() - 1);
        Some(outcome)
    }

    pub fn is_busy(&self) -> bool {
        self.running.get() > 0
    }
}

/// Mengirim hasilnya saat thread-nya selesai, juga bila berhenti karena kesalahan di programnya.
struct Done {
    sender: Sender<Outcome>,
    outcome: Outcome,
}

impl Drop for Done {
    fn drop(&mut self) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.sender.send(self.outcome.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::time::{Duration, Instant};

    #[test]
    fn every_action_reports_back() {
        let works = Works::new();
        assert!(!works.is_busy() && works.take().is_none());
        works.start(0, || Ok::<_, io::Error>("a.zip".into()));
        works.start(1, || Err(io::Error::other("percobaan")));
        works.start(2, || -> io::Result<PathBuf> { panic!("percobaan") });
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut outcomes = Vec::new();
        while works.is_busy() {
            assert!(Instant::now() < deadline, "hasilnya tidak pernah datang");
            outcomes.extend(works.take());
            thread::sleep(Duration::from_millis(5));
        }
        outcomes.sort();
        assert_eq!(outcomes, [Ok("a.zip".into()), Err(1), Err(2)]);
    }
}
