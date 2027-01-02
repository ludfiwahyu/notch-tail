//! Menukar aplikasi yang terpasang dengan versi barunya, dan menghapus versi lamanya.

use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{fs, io};

/// Versi lama mungkin masih menutup dirinya saat versi baru dibuka.
const ATTEMPTS: u32 = 20;
const ATTEMPT_DELAY: Duration = Duration::from_millis(500);
/// Notch tidak dipakai selama ini sebelum aplikasinya dibuka lagi dengan versi baru.
const QUIET: Duration = Duration::from_secs(60);

/// Memindahkan `new` ke tempat `installed`, yang disimpan sebagai `old` sampai versi baru berjalan.
/// Ketiganya harus berada di disk yang sama. Bila gagal, `installed` tetap seperti semula.
pub fn swap(new: &Path, installed: &Path, old: &Path) -> io::Result<()> {
    // Windows tidak bisa menghapus exe yang sedang berjalan. Berarti itulah yang sudah disimpan
    // pembaruan sebelumnya, dan `installed` belum pernah dibuka, jadi boleh langsung diganti.
    if remove(old).is_err() {
        return fs::rename(new, installed);
    }
    fs::rename(installed, old)?;
    fs::rename(new, installed).inspect_err(|_| {
        if let Err(error) = fs::rename(old, installed) {
            eprintln!("versi lama tertinggal di {}: {error}", old.display());
        }
    })
}

/// Menghapus versi lama yang disimpan `swap`, di thread background. Dipanggil oleh versi baru.
pub fn clean(old: PathBuf) -> Option<JoinHandle<()>> {
    old.exists().then(|| {
        thread::spawn(move || {
            for _ in 0..ATTEMPTS {
                if remove(&old).is_ok() {
                    return;
                }
                thread::sleep(ATTEMPT_DELAY);
            }
            eprintln!("versi lama tidak bisa dihapus: {}", old.display());
        })
    })
}

/// File atau folder. Yang sudah tidak ada dianggap berhasil dihapus.
pub fn remove(path: &Path) -> io::Result<()> {
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Memilih saat yang tidak mengganggu untuk membuka versi yang baru dipasang.
#[derive(Debug, Default)]
pub struct Quiet {
    since: Option<Instant>,
}

impl Quiet {
    /// `busy` berarti ada lagu yang diputar atau pengguna sedang memakai aplikasinya.
    pub fn is_due(&mut self, ready: bool, busy: bool, now: Instant) -> bool {
        if !ready || busy {
            self.since = None;
            return false;
        }
        now - *self.since.get_or_insert(now) >= QUIET
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder {
        dir: tempfile::TempDir,
        installed: PathBuf,
        new: PathBuf,
        old: PathBuf,
    }

    impl Folder {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let [installed, new, old] = ["app", "app.new", "app.old"].map(|n| dir.path().join(n));
            fs::write(&installed, "1").unwrap();
            fs::write(&new, "2").unwrap();
            Self {
                dir,
                installed,
                new,
                old,
            }
        }
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_new_version_takes_the_old_name() {
        let folder = Folder::new();
        swap(&folder.new, &folder.installed, &folder.old).unwrap();
        assert_eq!(read(&folder.installed), "2");
        assert_eq!(read(&folder.old), "1");
        assert!(!folder.new.exists());
    }

    #[test]
    fn leftovers_of_an_earlier_update_do_not_get_in_the_way() {
        let folder = Folder::new();
        fs::write(&folder.old, "0").unwrap();
        swap(&folder.new, &folder.installed, &folder.old).unwrap();
        assert_eq!(read(&folder.installed), "2");
        assert_eq!(read(&folder.old), "1");
    }

    #[test]
    fn a_failed_swap_restores_the_old_version() {
        let folder = Folder::new();
        fs::remove_file(&folder.new).unwrap();
        assert!(swap(&folder.new, &folder.installed, &folder.old).is_err());
        assert_eq!(read(&folder.installed), "1");
        assert!(!folder.old.exists());
    }

    #[test]
    fn the_old_version_is_removed_on_the_next_start() {
        let folder = Folder::new();
        swap(&folder.new, &folder.installed, &folder.old).unwrap();
        clean(folder.old.clone())
            .expect("ada versi lama")
            .join()
            .unwrap();
        assert!(!folder.old.exists());
        assert_eq!(read(&folder.installed), "2");
        assert!(clean(folder.old).is_none(), "tidak ada lagi yang dihapus");
    }

    #[test]
    fn whole_folders_can_be_swapped() {
        let folder = Folder::new();
        let [installed, new, old] = ["A.app", "B.app", "C.app"].map(|n| folder.dir.path().join(n));
        for (path, text) in [(&installed, "1"), (&new, "2"), (&old, "0")] {
            fs::create_dir(path).unwrap();
            fs::write(path.join("isi"), text).unwrap();
        }
        swap(&new, &installed, &old).unwrap();
        assert_eq!(read(&installed.join("isi")), "2");
        assert_eq!(read(&old.join("isi")), "1");
        remove(&old).unwrap();
        assert!(!old.exists());
    }

    #[test]
    fn restarts_only_after_a_quiet_minute() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut quiet = Quiet::default();
        assert!(!quiet.is_due(true, false, at(0)));
        assert!(!quiet.is_due(true, false, at(59)));
        assert!(!quiet.is_due(true, true, at(60)), "lagunya diputar lagi");
        assert!(!quiet.is_due(true, false, at(61)));
        assert!(!quiet.is_due(true, false, at(120)));
        assert!(quiet.is_due(true, false, at(121)));
        assert!(!quiet.is_due(false, false, at(200)), "belum ada versi baru");
    }
}
