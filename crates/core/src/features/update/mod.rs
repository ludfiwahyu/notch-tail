//! Auto-update: mencari release baru di GitHub, mengunduhnya, memeriksa isinya, lalu menyerahkannya
//! kepada platformnya untuk dipasang.

pub mod swap;
#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fmt, thread};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::strings::Strings;

/// Hanya release dari repo ini yang pernah dipasang.
pub const ENDPOINT: &str = "https://api.github.com/repos/ludfiwahyu/notch-tail/releases/latest";
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Aplikasinya jauh lebih kecil dari ini.
const MAX_SIZE: u64 = 200 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// "1.2.3" atau "v1.2.3".
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }

    /// Nomor release aplikasi ini. `None` untuk build lokal, yang tidak pernah memperbarui dirinya.
    pub fn current() -> Option<Self> {
        option_env!("NOTCH_TAIL_VERSION").and_then(Self::parse)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Versi yang ditampilkan kepada pengguna.
pub fn version_name(portable: bool) -> String {
    let (version, is_local) = match Version::current() {
        Some(version) => (version.to_string(), false),
        None => (env!("CARGO_PKG_VERSION").to_string(), true),
    };
    match (is_local, portable) {
        (false, false) => version,
        (false, true) => format!("{version} (portable)"),
        (true, false) => format!("{version} (build lokal)"),
        (true, true) => format!("{version} (build lokal, portable)"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    /// Nama filenya di release.
    pub asset: String,
    pub url: String,
    /// 64 digit heksadesimal huruf kecil.
    pub sha256: String,
    pub size: u64,
}

/// Memasang versi baru dengan cara platformnya.
pub trait Installer: Send + 'static {
    /// Nama file untuk platform ini di setiap release.
    fn asset(&self) -> &'static str;

    /// Mengganti aplikasi yang terpasang dengan isi `file`, yang sudah diperiksa. Bila gagal, versi
    /// yang lama harus tetap utuh.
    fn install(&self, file: &Path) -> Result<(), String>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Downloading(Version),
    /// Sudah terpasang, dan berlaku setelah aplikasinya dibuka lagi.
    Ready(Version),
    Failed(String),
}

impl Status {
    /// Keterangannya di menu. `None` bila belum ada yang perlu diberitahukan.
    pub fn note(&self, text: &Strings) -> Option<String> {
        let text = &text.update;
        Some(match self {
            Self::Idle => return None,
            Self::Checking => text.checking.into(),
            Self::UpToDate => text.up_to_date.into(),
            Self::Downloading(version) => format!("{} {version}…", text.downloading),
            Self::Ready(version) => format!("{version} {}", text.ready),
            Self::Failed(error) => format!("{}: {error}", text.failed),
        })
    }
}

enum Request {
    Check,
    Automatic(bool),
}

/// Thread yang mencari dan memasang versi baru. Berhenti saat dilepas.
pub struct Updater {
    status: Arc<Mutex<Status>>,
    requests: Sender<Request>,
}

impl Updater {
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Mencari dan memasang versi baru sekarang, walaupun pembaruan otomatisnya mati.
    pub fn check_now(&self) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.requests.send(Request::Check);
    }

    pub fn set_automatic(&self, on: bool) {
        let _ = self.requests.send(Request::Automatic(on));
    }
}

/// `current` adalah versi yang sedang berjalan. `None` membuat semua permintaan diabaikan.
pub fn start(current: Option<Version>, installer: Box<dyn Installer>, automatic: bool) -> Updater {
    start_at(ENDPOINT.into(), current, installer, automatic)
}

fn start_at(
    endpoint: String,
    current: Option<Version>,
    installer: Box<dyn Installer>,
    automatic: bool,
) -> Updater {
    let status = Arc::new(Mutex::new(Status::default()));
    let (requests, receiver) = mpsc::channel();
    let shared = Arc::clone(&status);
    thread::spawn(move || {
        let Some(current) = current else {
            return;
        };
        let mut worker = Worker {
            endpoint,
            installed: current,
            rejected: None,
            installer,
            status: shared,
        };
        let mut automatic = automatic;
        if automatic {
            worker.check(false);
        }
        loop {
            match receiver.recv_timeout(INTERVAL) {
                Ok(Request::Check) => worker.check(true),
                Ok(Request::Automatic(on)) => {
                    let turned_on = on && !automatic;
                    automatic = on;
                    if turned_on {
                        worker.check(false);
                    }
                }
                Err(RecvTimeoutError::Timeout) if automatic => worker.check(false),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    Updater { status, requests }
}

struct Worker {
    endpoint: String,
    /// Versi yang berjalan, atau yang sudah dipasang dan menunggu aplikasinya dibuka lagi.
    installed: Version,
    /// Versi yang gagal dipasang. Tidak diunduh lagi kecuali diminta pengguna.
    rejected: Option<(Version, String)>,
    installer: Box<dyn Installer>,
    status: Arc<Mutex<Status>>,
}

impl Worker {
    fn check(&mut self, asked: bool) {
        let before = self.status.lock().unwrap().clone();
        self.show(Status::Checking);
        let status = match self.update(asked) {
            Ok(Some(version)) => Status::Ready(version),
            // Versi yang dipasang sebelumnya masih menunggu aplikasinya dibuka lagi.
            Ok(None) if matches!(before, Status::Ready(_)) => before,
            Ok(None) => Status::UpToDate,
            Err(error) => {
                eprintln!("pembaruan gagal: {error}");
                Status::Failed(error)
            }
        };
        self.show(status);
    }

    fn show(&self, status: Status) {
        *self.status.lock().unwrap() = status;
    }

    /// Versi yang baru dipasang, atau `None` bila tidak ada yang lebih baru.
    fn update(&mut self, asked: bool) -> Result<Option<Version>, String> {
        let release = latest(&self.endpoint, self.installer.asset())?;
        let Some(release) = release.filter(|release| release.version > self.installed) else {
            return Ok(None);
        };
        let version = release.version;
        if let Some((rejected, error)) = &self.rejected
            && *rejected == version
            && !asked
        {
            return Err(error.clone());
        }
        self.show(Status::Downloading(version));
        // Folder baru setiap kali, dan hanya bisa ditulis pengguna ini.
        let dir = tempfile::Builder::new()
            .prefix("notch-tail-update-")
            .tempdir()
            .map_err(|error| error.to_string())?;
        let file = download(&release, dir.path())?;
        if let Err(error) = self.installer.install(&file) {
            self.rejected = Some((version, error.clone()));
            return Err(error);
        }
        self.installed = version;
        self.rejected = None;
        Ok(Some(version))
    }
}

/// Release terbaru, atau `None` bila release itu tidak punya file `asset` yang bisa diperiksa.
pub fn latest(endpoint: &str, asset: &str) -> Result<Option<Release>, String> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        assets: Vec<Asset>,
    }

    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        size: u64,
        /// "sha256:..." yang dihitung GitHub saat filenya diunggah.
        digest: Option<String>,
    }

    let answer: Answer = agent(CHECK_TIMEOUT)
        .get(endpoint)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut response| response.body_mut().read_json())
        .map_err(|error| error.to_string())?;
    let found = answer.assets.into_iter().find(|found| found.name == asset);
    Ok(found.and_then(|found| {
        let sha256 = found.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
        let valid = sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit());
        valid.then_some(Release {
            version: Version::parse(&answer.tag_name)?,
            asset: found.name,
            url: found.browser_download_url,
            sha256,
            size: found.size,
        })
    }))
}

/// Mengunduh file release ke `dir`. File yang tidak cocok dengan SHA-256-nya langsung dihapus.
pub fn download(release: &Release, dir: &Path) -> Result<PathBuf, String> {
    if release.size > MAX_SIZE {
        return Err(format!("{} terlalu besar", release.asset));
    }
    let path = dir.join(&release.asset);
    let result = fetch(release, &path);
    if result.is_err() {
        // Mungkin belum sempat dibuat.
        let _ = fs::remove_file(&path);
    }
    result.map(|()| path)
}

fn fetch(release: &Release, path: &Path) -> Result<(), String> {
    let mut response = agent(DOWNLOAD_TIMEOUT)
        .get(&release.url)
        .call()
        .map_err(|error| error.to_string())?;
    // Satu byte lebih, supaya file yang terlalu panjang ketahuan.
    let mut body = response.body_mut().as_reader().take(release.size + 1);
    let mut file = File::create(path).map_err(|error| error.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = body.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|error| error.to_string())?;
    }
    file.sync_all().map_err(|error| error.to_string())?;
    let actual: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != release.sha256 {
        return Err(format!(
            "isi {} tidak cocok dengan SHA-256-nya",
            release.asset
        ));
    }
    Ok(())
}

/// Menyalin file `name` dari `archive`, sebuah zip, ke `to`.
pub fn extract(archive: &Path, name: &str, to: &Path) -> io::Result<()> {
    let mut archive = ZipArchive::new(File::open(archive)?)?;
    let mut content = archive.by_name(name)?;
    let mut file = File::create(to)?;
    io::copy(&mut content, &mut file)?;
    file.sync_all()
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        // GitHub menolak permintaan tanpa nama program.
        .user_agent("notch-tail")
        .build()
        .into()
}
