//! Memasang versi baru dengan mengganti file exe-nya.

pub use notch_tail_core::features::update::*;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, io};

use swap::{remove, swap};

/// Versi portable di setiap release, sama dengan yang diunggah `.github/workflows/release.yml`. Versi
/// yang terpasang mengambil exe barunya dari sini, jadi installernya tidak perlu dijalankan lagi.
const ASSET: &str = "notch-tail-windows-x64-portable.zip";
/// Letak exe-nya di zip itu, sama dengan yang dibuat `package/bundle.sh`.
const EXE: &str = "Notch Tail/notch-tail.exe";

/// Exe yang terpasang.
#[derive(Clone)]
pub struct Exe(PathBuf);

impl Exe {
    pub fn running() -> io::Result<Self> {
        env::current_exe().map(Self)
    }

    /// Versi sebelumnya, disimpan di folder yang sama sampai versi baru berjalan.
    pub fn old(&self) -> PathBuf {
        self.0.with_extension("old.exe")
    }

    pub fn open(&self) -> io::Result<()> {
        Command::new(&self.0).spawn().map(drop)
    }
}

impl Installer for Exe {
    fn asset(&self) -> &'static str {
        ASSET
    }

    /// Windows mengizinkan exe yang sedang berjalan diganti namanya, tetapi tidak ditimpa.
    fn install(&self, file: &Path) -> Result<(), String> {
        let new = self.0.with_extension("new.exe");
        // Di folder yang sama dengan exe-nya, supaya cukup ditukar namanya.
        let installed = extract(file, EXE, &new).and_then(|()| swap(&new, &self.0, &self.old()));
        installed.map_err(|error| {
            // Mungkin belum sempat dibuat.
            let _ = remove(&new);
            let folder = self.0.parent().unwrap_or(&self.0);
            format!("{} tidak bisa diperbarui: {error}", folder.display())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notch_tail_core::features::shelf::archive;
    use std::fs::{self, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;

    fn files(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    /// Folder berisi exe versi 1, dan zip berisi versi 2 yang baru diunduh.
    fn installed() -> (PathBuf, Exe, PathBuf) {
        let name = std::thread::current().name().unwrap().replace("::", "-");
        let folder = env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let app = folder.join("app");
        fs::create_dir_all(&app).unwrap();
        let exe = app.join("notch-tail.exe");
        fs::write(&exe, "1").unwrap();
        let download = zip(&folder, "notch-tail.exe", "2");
        (folder, Exe(exe), download)
    }

    /// Susunannya sama dengan zip portable yang dibuat `package/bundle.sh`.
    fn zip(folder: &Path, name: &str, content: &str) -> PathBuf {
        let app = folder.join("Notch Tail");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join(name), content).unwrap();
        let zip = archive::compress(std::slice::from_ref(&app), |_| None).unwrap();
        fs::remove_dir_all(app).unwrap();
        zip
    }

    #[test]
    fn the_exe_is_replaced_and_the_old_one_is_kept() {
        let (folder, exe, download) = installed();
        exe.install(&download).unwrap();
        assert_eq!(fs::read_to_string(&exe.0).unwrap(), "2");
        assert_eq!(fs::read_to_string(exe.old()).unwrap(), "1");
        let app = folder.join("app");
        assert_eq!(files(&app), ["notch-tail.exe", "notch-tail.old.exe"]);
        swap::clean(exe.old()).unwrap().join().unwrap();
        assert_eq!(files(&app), ["notch-tail.exe"]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_zip_without_the_app_changes_nothing() {
        let (folder, exe, _) = installed();
        let other = zip(&folder, "LICENSE", "GPL");
        assert!(exe.install(&other).is_err());
        assert_eq!(files(&folder.join("app")), ["notch-tail.exe"]);
        assert_eq!(fs::read_to_string(&exe.0).unwrap(), "1");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_second_update_replaces_the_one_that_was_never_opened() {
        let (folder, exe, download) = installed();
        exe.install(&download).unwrap();
        // Versi 1 masih berjalan, jadi filenya tidak bisa dihapus.
        let running = OpenOptions::new().read(true).share_mode(1).open(exe.old());
        let running = running.unwrap();
        exe.install(&zip(&folder, "notch-tail.exe", "3")).unwrap();
        assert_eq!(fs::read_to_string(&exe.0).unwrap(), "3");
        drop(running);
        assert_eq!(fs::read_to_string(exe.old()).unwrap(), "1");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_reported() {
        let (folder, exe, download) = installed();
        // File exe-nya sedang dikunci program lain.
        let locked = OpenOptions::new().read(true).share_mode(1).open(&exe.0);
        let locked = locked.unwrap();
        let error = exe.install(&download).unwrap_err();
        let app = folder.join("app");
        assert!(error.contains(&app.display().to_string()), "{error}");
        assert_eq!(files(&app), ["notch-tail.exe"], "tidak ada sisa");
        drop(locked);
        assert_eq!(fs::read_to_string(&exe.0).unwrap(), "1");
        let missing = Exe(folder.join("tidak-ada").join("notch-tail.exe"));
        assert!(missing.install(&download).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
