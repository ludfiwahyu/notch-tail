//! Memasang versi baru dengan menukar "Notch Tail.app".

pub use notch_tail_core::features::update::*;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, io, process};

use swap::{remove, swap};

/// Nama file di setiap release, sama dengan yang diunggah `.github/workflows/release.yml`.
const ASSET: &str = "notch-tail-macos-arm64.dmg";
/// Nama aplikasinya di dalam dmg, walaupun pengguna mengganti nama yang terpasang.
const APP: &str = "Notch Tail.app";

/// Aplikasi yang terpasang.
#[derive(Clone, Default)]
pub struct Bundle(PathBuf);

impl Bundle {
    /// `None` bila binary-nya dijalankan tanpa bundle, misalnya dengan `cargo run`.
    pub fn running() -> Option<Self> {
        let exe = env::current_exe().ok()?;
        // Notch Tail.app/Contents/MacOS/notch-tail
        let app = exe.ancestors().nth(3)?;
        let is_bundle = app.extension().is_some_and(|extension| extension == "app");
        is_bundle.then(|| Self(app.to_path_buf()))
    }

    /// Versi sebelumnya, disimpan di folder yang sama sampai versi baru berjalan. Namanya diawali
    /// titik, jadi tidak terlihat di Finder.
    pub fn old(&self) -> PathBuf {
        self.0.with_file_name(".Notch Tail.old.app")
    }

    /// Membuka aplikasinya lagi setelah proses ini selesai. Selama proses ini masih ada, `open`
    /// hanya mengaktifkan aplikasi yang sedang berjalan.
    pub fn open_after_exit(&self) -> io::Result<()> {
        const SCRIPT: &str = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; open \"$2\"";
        Command::new("/bin/sh")
            .args(["-c", SCRIPT, "notch-tail", &process::id().to_string()])
            .arg(&self.0)
            .spawn()
            .map(drop)
    }
}

impl Installer for Bundle {
    fn asset(&self) -> &'static str {
        ASSET
    }

    fn install(&self, file: &Path) -> Result<(), String> {
        // Di disk yang sama dengan aplikasinya, supaya cukup ditukar namanya.
        let folder = self.0.with_file_name(".Notch Tail.new");
        let installed = self.install_from(file, &folder);
        // Mungkin belum sempat dibuat.
        let _ = remove(&folder);
        installed
    }
}

impl Bundle {
    fn install_from(&self, file: &Path, folder: &Path) -> Result<(), String> {
        // Mungkin ada sisa pembaruan yang terputus.
        remove(folder)
            .and_then(|()| fs::create_dir(folder))
            .map_err(|error| error.to_string())?;
        let new = folder.join(APP);
        copy_from(file, &new)?;
        run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&new))?;
        swap(&new, &self.0, &self.old())
            .map_err(|error| format!("{} tidak bisa diperbarui: {error}", self.0.display()))
    }
}

/// Menyalin aplikasinya dari `dmg` ke `to`.
fn copy_from(dmg: &Path, to: &Path) -> Result<(), String> {
    // Di sebelah unduhannya, supaya tidak terlihat di Finder.
    let volume = dmg.with_extension("volume");
    fs::create_dir(&volume).map_err(|error| error.to_string())?;
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .args([&*volume, dmg]))?;
    let copied = run(Command::new("/usr/bin/ditto").args([&volume.join(APP), to]));
    // Dipaksa, karena macOS bisa masih memeriksa isinya. Isinya tidak pernah ditulis.
    let detached = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&volume));
    copied.and(detached)
}

fn run(command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let program = command.get_program().display();
    let error = String::from_utf8_lossy(&output.stderr);
    Err(format!("{program}: {}", error.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.notch-tail.tes</string>
<key>CFBundleExecutable</key><string>notch-tail</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>"#;

    struct Folder(PathBuf);

    impl Folder {
        /// Berisi aplikasi versi 1 yang terpasang.
        fn new(name: &str) -> (Self, Bundle) {
            let folder = env::temp_dir().join(format!("notch-tail-{name}-{}", process::id()));
            remove(&folder).unwrap();
            let app = folder.join("terpasang").join(APP);
            bundle(&app, "1");
            (Self(folder), Bundle(app))
        }

        /// Dmg berisi aplikasi versi 2. `damage` mengubahnya setelah ditandatangani.
        fn download(&self, damage: bool) -> PathBuf {
            let app = self.0.join("unduhan").join(APP);
            bundle(&app, "2");
            run(Command::new("codesign")
                .args(["--force", "--sign", "-"])
                .arg(&app))
            .unwrap();
            if damage {
                fs::write(app.join("Contents/Resources/versi"), "3").unwrap();
            }
            let dmg = self.0.join(ASSET);
            let script = concat!(env!("CARGO_MANIFEST_DIR"), "/package/dmg.sh");
            run(Command::new(script).args([&app, &dmg])).unwrap();
            dmg
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            remove(&self.0).unwrap();
        }
    }

    fn bundle(app: &Path, version: &str) {
        let contents = app.join("Contents");
        for folder in ["MacOS", "Resources"] {
            fs::create_dir_all(contents.join(folder)).unwrap();
        }
        // Tanda tangannya butuh program sungguhan.
        fs::copy(
            env::current_exe().unwrap(),
            contents.join("MacOS/notch-tail"),
        )
        .unwrap();
        fs::write(contents.join("Info.plist"), PLIST).unwrap();
        fs::write(contents.join("Resources/versi"), version).unwrap();
    }

    fn version(app: &Path) -> String {
        fs::read_to_string(app.join("Contents/Resources/versi")).unwrap()
    }

    #[test]
    fn the_app_is_replaced_and_the_old_one_is_kept() {
        let (folder, app) = Folder::new("tukar");
        app.install(&folder.download(false)).unwrap();
        assert_eq!(version(&app.0), "2");
        assert_eq!(version(&app.old()), "1");
        assert!(!app.0.with_file_name(".Notch Tail.new").exists());
        let volume = folder.0.join(ASSET).with_extension("volume").join(APP);
        assert!(!volume.exists(), "dmg-nya masih terpasang");
    }

    #[test]
    fn a_damaged_app_is_refused() {
        let (folder, app) = Folder::new("rusak");
        assert!(app.install(&folder.download(true)).is_err());
        assert_eq!(version(&app.0), "1");
        assert!(!app.old().exists());
        assert!(!app.0.with_file_name(".Notch Tail.new").exists());
    }
}
