//! Tes dengan server HTTP kecil di komputer ini, pengganti GitHub.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use super::*;
use crate::features::shelf::archive;

const ASSET: &str = "notch-tail-test.exe";
const CONTENT: &[u8] = b"versi baru";

/// Yang dijawab server. `Answer` berisi status HTTP, isi, dan panjang isi yang diakuinya.
struct Server {
    address: String,
    release: Arc<Mutex<(u16, String)>>,
    file: Arc<Mutex<(Vec<u8>, usize)>>,
    checks: Arc<AtomicUsize>,
    downloads: Arc<AtomicUsize>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            release: Arc::new(Mutex::new((404, String::new()))),
            file: Arc::new(Mutex::new((CONTENT.to_vec(), CONTENT.len()))),
            checks: Arc::default(),
            downloads: Arc::default(),
        };
        let (release, file) = (Arc::clone(&server.release), Arc::clone(&server.file));
        let (checks, downloads) = (Arc::clone(&server.checks), Arc::clone(&server.downloads));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let (status, body, length) = if request.contains("/file") {
                    downloads.fetch_add(1, Ordering::SeqCst);
                    let (body, length) = file.lock().unwrap().clone();
                    (200, body, length)
                } else {
                    checks.fetch_add(1, Ordering::SeqCst);
                    let (status, body) = release.lock().unwrap().clone();
                    (status, body.clone().into_bytes(), body.len())
                };
                let head = format!(
                    "HTTP/1.1 {status} -\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        server
    }

    fn publish(&self, tag: &str) {
        let digest = Sha256::digest(CONTENT);
        let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        self.publish_as(tag, ASSET, Some(&format!("sha256:{digest}")));
    }

    fn publish_as(&self, tag: &str, asset: &str, digest: Option<&str>) {
        let body = serde_json::json!({
            "tag_name": tag,
            "assets": [{
                "name": asset,
                "browser_download_url": format!("{}/file", self.address),
                "size": CONTENT.len(),
                "digest": digest,
            }],
        });
        *self.release.lock().unwrap() = (200, body.to_string());
    }

    fn latest(&self) -> Result<Option<Release>, String> {
        latest(&self.address, ASSET)
    }

    fn start_updater(&self, current: Option<Version>, automatic: bool) -> (Updater, Installed) {
        let installed = Installed::default();
        let installer = Box::new(installed.clone());
        let updater = start_at(self.address.clone(), current, installer, automatic);
        (updater, installed)
    }
}

/// Mencatat yang dipasang, atau menolaknya selama `refuses` berisi alasan.
#[derive(Clone, Default)]
struct Installed {
    contents: Arc<Mutex<Vec<Vec<u8>>>>,
    refuses: Arc<Mutex<Option<String>>>,
}

impl Installer for Installed {
    fn asset(&self) -> &'static str {
        ASSET
    }

    fn install(&self, file: &Path) -> Result<(), String> {
        if let Some(reason) = self.refuses.lock().unwrap().clone() {
            return Err(reason);
        }
        self.contents.lock().unwrap().push(fs::read(file).unwrap());
        Ok(())
    }
}

fn wait_for(updater: &Updater, wanted: impl Fn(&Status) -> bool) -> Status {
    let started = Instant::now();
    loop {
        let status = updater.status();
        if wanted(&status) {
            return status;
        }
        assert!(started.elapsed().as_secs() < 20, "berhenti di {status:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn failed(status: &Status) -> bool {
    matches!(status, Status::Failed(_))
}

#[test]
fn versions_are_compared_as_numbers() {
    let version = |text| Version::parse(text).unwrap();
    assert!(version("v0.1.10") > version("0.1.9"));
    assert!(version("1.0.0") > version("0.9.99"));
    assert_eq!(version("v0.1.42").to_string(), "0.1.42");
    for text in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.-3", "1.2.3-beta"] {
        assert_eq!(Version::parse(text), None, "{text}");
    }
}

#[test]
fn newer_releases_are_installed() {
    let server = Server::start();
    server.publish("v0.1.10");
    let (updater, installed) = server.start_updater(Some(Version(0, 1, 9)), true);
    wait_for(&updater, |status| {
        *status == Status::Ready(Version(0, 1, 10))
    });
    assert_eq!(*installed.contents.lock().unwrap(), [CONTENT]);

    // Versi yang menunggu aplikasinya dibuka lagi tidak dipasang dua kali.
    updater.check_now();
    while server.checks.load(Ordering::SeqCst) < 2 {
        thread::sleep(Duration::from_millis(5));
    }
    wait_for(&updater, |status| {
        *status == Status::Ready(Version(0, 1, 10))
    });
    assert_eq!(installed.contents.lock().unwrap().len(), 1);
}

#[test]
fn the_same_or_an_older_release_is_ignored() {
    for tag in ["v0.1.9", "v0.1.8"] {
        let server = Server::start();
        server.publish(tag);
        let (updater, installed) = server.start_updater(Some(Version(0, 1, 9)), true);
        wait_for(&updater, |status| *status == Status::UpToDate);
        assert!(installed.contents.lock().unwrap().is_empty());
    }
}

#[test]
fn a_release_without_our_file_or_hash_is_ignored() {
    let server = Server::start();
    let hash = format!("sha256:{}", "0".repeat(64));
    server.publish_as("v9.0.0", "untuk-platform-lain.zip", Some(&hash));
    assert_eq!(server.latest(), Ok(None));
    for digest in [None, Some("md5:00"), Some("sha256:00")] {
        server.publish_as("v9.0.0", ASSET, digest);
        assert_eq!(server.latest(), Ok(None), "{digest:?}");
    }
    server.publish_as("v9.0.0", ASSET, Some(&hash));
    assert!(server.latest().unwrap().is_some());
}

#[test]
fn a_wrong_hash_is_thrown_away() {
    let server = Server::start();
    server.publish("v1.0.0");
    *server.file.lock().unwrap() = (b"diubah orang".to_vec()[..10].to_vec(), 10);
    let dir = tempfile::tempdir().unwrap();
    let release = server.latest().unwrap().unwrap();
    assert!(download(&release, dir.path()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn an_interrupted_download_is_thrown_away() {
    let server = Server::start();
    server.publish("v1.0.0");
    *server.file.lock().unwrap() = (CONTENT[..4].to_vec(), CONTENT.len());
    let dir = tempfile::tempdir().unwrap();
    let release = server.latest().unwrap().unwrap();
    assert!(download(&release, dir.path()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn being_offline_is_not_fatal() {
    let server = Server::start();
    *server.release.lock().unwrap() = (403, "{}".into());
    let (updater, installed) = server.start_updater(Some(Version(0, 1, 0)), true);
    wait_for(&updater, failed);
    server.publish("v0.2.0");
    updater.check_now();
    wait_for(&updater, |status| {
        *status == Status::Ready(Version(0, 2, 0))
    });
    assert_eq!(installed.contents.lock().unwrap().len(), 1);

    // Tidak ada yang mendengarkan di port itu.
    assert!(latest("http://127.0.0.1:9", ASSET).is_err());
}

#[test]
fn a_failed_install_is_not_downloaded_again() {
    let server = Server::start();
    server.publish("v0.2.0");
    let (updater, installed) = server.start_updater(Some(Version(0, 1, 0)), false);
    *installed.refuses.lock().unwrap() = Some("folder tidak bisa ditulis".into());
    updater.set_automatic(true);
    let status = wait_for(&updater, failed);
    assert_eq!(status, Status::Failed("folder tidak bisa ditulis".into()));
    assert_eq!(server.downloads.load(Ordering::SeqCst), 1);

    updater.set_automatic(false);
    updater.set_automatic(true);
    while server.checks.load(Ordering::SeqCst) < 2 {
        thread::sleep(Duration::from_millis(5));
    }
    wait_for(&updater, failed);
    assert_eq!(server.downloads.load(Ordering::SeqCst), 1, "otomatis");

    installed.refuses.lock().unwrap().take();
    updater.check_now();
    wait_for(&updater, |status| {
        *status == Status::Ready(Version(0, 2, 0))
    });
    assert_eq!(
        server.downloads.load(Ordering::SeqCst),
        2,
        "diminta pengguna"
    );
}

#[test]
fn nothing_is_checked_while_automatic_updates_are_off() {
    let server = Server::start();
    server.publish("v0.2.0");
    let (updater, _) = server.start_updater(Some(Version(0, 1, 0)), false);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(server.checks.load(Ordering::SeqCst), 0);
    assert_eq!(updater.status(), Status::Idle);
}

#[test]
fn local_builds_never_update() {
    let server = Server::start();
    server.publish("v9.0.0");
    let (updater, _) = server.start_updater(None, true);
    updater.check_now();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(server.checks.load(Ordering::SeqCst), 0);
    assert_eq!(updater.status(), Status::Idle);
}

#[test]
fn one_file_is_taken_out_of_a_zip() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    fs::create_dir(path("Notch Tail")).unwrap();
    fs::write(path("Notch Tail/notch-tail.exe"), CONTENT).unwrap();
    fs::write(path("Notch Tail/LICENSE"), "GPL").unwrap();
    let zip = archive::compress(&[path("Notch Tail")], |_| None).unwrap();
    extract(&zip, "Notch Tail/notch-tail.exe", &path("new.exe")).unwrap();
    assert_eq!(fs::read(path("new.exe")).unwrap(), CONTENT);

    assert!(extract(&zip, "notch-tail.exe", &path("salah.exe")).is_err());
    fs::write(&zip, "bukan zip").unwrap();
    assert!(extract(&zip, "Notch Tail/notch-tail.exe", &path("salah.exe")).is_err());
    assert!(!path("salah.exe").exists(), "tidak ada sisa");
}
