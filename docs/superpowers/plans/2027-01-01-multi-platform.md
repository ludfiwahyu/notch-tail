# Rencana: Notch Tail di Windows dan macOS, dengan auto-update

> **Untuk agen pelaksana:** gunakan superpowers:executing-plans, tugas demi tugas. Langkah memakai kotak centang (`- [ ]`).

**Tujuan:** Notch Tail berjalan di Windows dan macOS dari satu repo, dan memperbarui dirinya dari GitHub Release.

**Arsitektur:** `crates/core` berisi logika tanpa API platform. `apps/macos` dan `apps/windows` berisi tampilan dan integrasi sistem, dengan nama folder yang sama. Yang berbeda masuk ke `core` lewat trait `Platform`, `Player`, dan `Installer`.

**Teknologi:** Rust edition 2024, `objc2` (macOS), crate `windows` dengan Direct2D dan DirectComposition (Windows), `ureq`, GitHub Actions.

**Desain:** `docs/superpowers/specs/2027-01-01-multi-platform-design.md`

## Aturan untuk semua tugas

- `crates/core` tidak memakai `cfg(target_os)` dan tidak bergantung pada `objc2*` atau `windows*`.
- Nama folder mengikuti tabel di desain. Fitur yang belum ada tidak dibuatkan folder kosong.
- Komentar dan teks dokumentasi dalam bahasa Indonesia, nama tes dalam bahasa Inggris, seperti kode yang sudah ada. Baris pertama setiap file menjelaskan isinya.
- Komentar yang sudah ada ikut pindah bersama kodenya, tidak dihapus.
- File dipindah dengan `git mv`, supaya riwayatnya tetap terbaca.
- `settings.toml` lama milik pengguna macOS tetap terbaca tanpa diubah.
- Perilaku macOS tidak berubah, selain auto-update.
- Repo pembaruan: `ludfiwahyu/notch-tail`. Pengecekan: saat dibuka dan setiap 6 jam.
- Nama file release: `notch-tail-windows-x64.exe` dan `notch-tail-macos-arm64.zip`.

## Yang paling mungkin mengganggu pengguna

Setiap baris punya tes di tugas yang disebut.

1. Internet mati atau GitHub menolak dengan 403: aplikasi tetap berjalan, tanpa dialog, lalu dicoba lagi nanti (Tugas 5).
2. Aplikasi berada di folder yang tidak bisa ditulis: pembaruan gagal dengan pesan di menu, versi lama utuh, dan file yang sama tidak diunduh berulang kali (Tugas 5 dan 9).
3. Lagu tanpa durasi, misalnya siaran langsung di browser: slider disembunyikan, tanpa pembagian dengan nol (Tugas 7).
4. Skala layar berubah atau monitor dicabut: notch kembali ke tengah atas layar yang benar (Tugas 6).
5. `settings.toml` berisi pengaturan platform lain: dibaca tanpa kembali ke bawaan (Tugas 3).

## Peta pemindahan

| Sekarang | Menjadi |
| --- | --- |
| `bundle.sh`, `Info.plist`, `icon.icns`, `helper/` | `apps/macos/package/` |
| `src/**` | `apps/macos/src/**`, lalu sebagian ke `core` seperti di bawah |
| `src/strings/` | `crates/core/src/strings/` |
| `src/utils/time.rs` | `crates/core/src/utils/time.rs` |
| `src/notch/gesture.rs`, `src/notch/geometry/` | `crates/core/src/notch/` |
| `src/features/lyrics/{lrc,pinyin,translation}.rs`, `search/` | `crates/core/src/features/lyrics/` |
| `Line`, `Shown`, `Content`, `ROLL_LEAD_MS` dari `lyrics/view.rs`; `now`, `sample`, `GAP_DELAY` dari `lyrics/mod.rs` | `crates/core/src/features/lyrics/mod.rs` |
| `src/features/music/sync.rs`, tipe di `music/mod.rs`, `sources/youtube_music.rs` | `crates/core/src/features/music/` |
| `Artwork`, `fetch`, `readable` dari `music/artwork.rs` | `crates/core/src/features/music/artwork.rs` |
| Bagian umum dari `src/settings/mod.rs` | `crates/core/src/settings/mod.rs` |

---

### Tugas 1: Workspace, dan macOS pindah ke `apps/macos`

**File:** buat `Cargo.toml` (workspace); pindahkan manifest lama ke `apps/macos/Cargo.toml`, `src/` ke `apps/macos/src/`, dan berkas paket ke `apps/macos/package/`.

**Menghasilkan:** paket `notch-tail-macos` dengan binary `notch-tail`. `default-members = ["crates/core"]`, karena aplikasi platform dibangun dengan `-p`.

- [x] Periksa dulu apakah `main` lolos `cargo check --target aarch64-apple-darwin` dari Windows. Kompiler C untuk `ring` dan sejenisnya diganti program kosong, karena `check` tidak melakukan linking. Catat hasilnya sebagai pembanding. Jika tidak bisa, pembandingnya adalah GitHub Actions.
- [x] Pindahkan file, lalu sesuaikan path di `bundle.sh`. Hasilnya tetap `target/Notch Tail.app`.
- [x] Pemeriksaan yang sama lolos dengan `-p notch-tail-macos`.
- [x] Commit.

### Tugas 2: `core` berisi geometri notch, waktu, dan gestur

**File:** buat `crates/core/Cargo.toml` dan `crates/core/src/{lib.rs,utils/,notch/}`; ubah pemakainya di `apps/macos`.

**Menghasilkan:**

```rust
// notch/geometry
pub struct Point { pub x: f64, pub y: f64 }
pub struct Size { pub width: f64, pub height: f64 }
pub struct Frame { pub origin: Point, pub size: Size }   // titik asal di kiri bawah, seperti AppKit
pub enum Segment { Move(Point), Line(Point), Curve { control: Point, to: Point } }
impl Layout { pub fn outline(self, window: Size) -> Vec<Segment> }
```

`apps/macos/src/utils/geometry.rs` mengubah tipe ini ke `NSPoint`, `NSSize`, `NSRect`, dan `CGPath`.

- [x] Tes `outline_always_has_the_same_segments`: jumlah dan jenis segmen sama untuk tertutup, terbuka, dan dengan lirik. Semua tes geometri lama ikut pindah.
- [x] Jalankan, gagal karena `outline` belum ada.
- [x] Pindahkan kodenya dan tulis `outline` dari isi `path` yang sekarang.
- [x] `cargo test -p notch-tail-core` lolos di Windows, dan pemeriksaan macOS lolos.
- [x] Commit.

### Tugas 3: Teks dan pengaturan yang dipisah per platform

**File:** buat `crates/core/src/settings/mod.rs` dan `strings/`; ubah `apps/macos/src/settings/`.

**Menghasilkan:**

```rust
// core::settings
pub struct Settings { /* yang berlaku di semua platform, ditambah */ pub auto_update: bool }
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T;
pub fn save<T: Serialize>(settings: &T, path: &Path);

// apps/macos settings: Deref dan DerefMut ke core::settings::Settings
pub struct Settings { #[serde(flatten)] pub common: core::settings::Settings, /* khusus macOS */ }
```

Umum: bahasa, lirik, pinyin, arti, warna, ukuran font, offset, tombol pemutar, cahaya, sudut, bayangan, buka saat kursor di atas, dan auto-update. Khusus macOS: sisanya, termasuk rak, kalender, cermin, HUD, pintasan, getaran, layar terkunci, sumber musik, dan `OptionKey`. Daftar `Toggle`, `Choice`, dan `Number` tetap di macOS, karena dipakai jendela pengaturannya.

- [x] Tes `settings_of_another_platform_are_ignored`: file berisi `haptics = false` dan `language = "en"` dibaca `core` dengan `language` Inggris dan nilai lain bawaan.
- [x] Tes `auto_update_is_on_by_default`. Tes lama `survives_a_round_trip` dan `reads_settings_from_spotify_lyric` tetap ada di macOS.
- [x] Jalankan, gagal; pisahkan strukturnya; jalankan lagi, lolos.
- [x] Pemeriksaan macOS lolos. Commit.

### Tugas 4: Lirik dan sinkronisasi musik di `core`

**File:** buat `crates/core/src/features/{lyrics,music}/`; ubah `apps/macos/src/features/{lyrics,music}/`.

**Menghasilkan:**

```rust
pub trait Player {
    fn source(&self) -> Source;
    fn read(&self, previous: Option<&Playback>) -> Result<Option<Playback>, Error>;
    fn send(&self, command: Command) -> Result<(), Error>;
    fn has_drifted(&self, playback: &Playback) -> bool;
}
pub trait Platform: Send + Sync + 'static {
    fn player(&self, source: Source) -> Box<dyn Player>;
    fn artwork(&self, url: &str) -> Result<Artwork, String>;           // bawaan: artwork::fetch
    fn translator(&self, target: &str) -> Option<std::process::Command>; // bawaan: None
    fn scoped(&self, work: &mut dyn FnMut());                           // macOS: autoreleasepool
}
pub fn sync::start(platform: Arc<dyn Platform>, cache_dir: PathBuf) -> (Arc<Mutex<State>>, Sender<Command>);
```

`Playback` mendapat `can_repeat_one: bool`, pengganti perbandingan dengan bundle ID Spotify. `YoutubeMusic::new(is_running: fn() -> bool)` menggantikan `App::running`. Base64 di `kugou.rs` memakai crate `base64`.

- [x] Tes `repeat_skips_one_when_the_player_cannot`, dan `a_fake_player_drives_the_state`: pemutar tiruan berganti lagu, lalu `State::playback` mengikutinya.
- [x] Tes terjemahan yang memakai `/bin/sh` ditandai `#[cfg(unix)]`. Ini satu-satunya `cfg` platform di `core`, dan hanya di kode tes.
- [x] Jalankan, gagal; pindahkan kodenya; jalankan lagi, lolos di Windows.
- [x] Pemeriksaan macOS lolos. Commit.

### Tugas 5: Pengecek dan pengunduh pembaruan di `core`

**File:** buat `crates/core/src/features/update/mod.rs`.

**Menghasilkan:**

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version { pub fn parse(text: &str) -> Option<Self>; pub fn current() -> Option<Self>; } // env NOTCH_TAIL_VERSION saat build
pub struct Release { pub version: Version, pub url: String, pub sha256: String, pub size: u64 }
pub trait Installer: Send + 'static {
    fn asset(&self) -> &'static str;
    fn install(&self, file: &Path) -> Result<(), String>;
}
pub enum Status { Idle, Checking, UpToDate, Downloading(Version), Ready(Version), Failed(String) }
pub fn latest(endpoint: &str, asset: &str) -> Result<Option<Release>, String>;
pub fn download(release: &Release, dir: &Path) -> Result<PathBuf, String>;
pub fn start(current: Option<Version>, installer: Box<dyn Installer>, automatic: bool) -> Updater;
impl Updater { pub fn status(&self) -> Status; pub fn check_now(&self); pub fn set_automatic(&self, on: bool); }
```

- [x] Tes dengan server `TcpListener` lokal:
  - `newer_releases_are_found`: `v0.1.10` lebih baru daripada `0.1.9`; versi sama atau lebih lama diabaikan.
  - `a_release_without_our_file_or_hash_is_ignored`.
  - `a_wrong_hash_is_thrown_away`: hasilnya gagal, dan folder unduhan kosong.
  - `an_interrupted_download_is_thrown_away`.
  - `being_offline_is_not_fatal`: 403 dan koneksi ditolak menghasilkan `Failed`, lalu `check_now` berhasil setelah server kembali.
  - `a_failed_install_is_not_downloaded_again`: versi yang gagal dipasang dilewati sampai pengguna menekan cek pembaruan.
  - `local_builds_never_update`: `current = None` tidak menghubungi server.
- [x] Jalankan, gagal; tulis kodenya dengan crate `sha2`; jalankan lagi, lolos.
- [x] Commit.

### Tugas 6: Jendela notch di Windows

**File:** buat `apps/windows/{Cargo.toml,build.rs,package/,src/main.rs,src/app/mod.rs,src/notch/{mod,panel,displays,motion}.rs,src/utils/{drawing,animation,spaces}.rs,src/settings/mod.rs}`.

**Menghasilkan:** paket `notch-tail-windows` dengan binary `notch-tail`; `Panel` untuk jendela dan area gambarnya; `displays::place(settings) -> Place`; `spaces::is_fullscreen(monitor) -> bool`.

- Gaya jendela: `WS_POPUP` dengan `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED`. `WS_EX_TRANSPARENT` menyala selama kursor di luar bentuk notch, supaya klik sampai ke aplikasi di bawahnya.
- Manifest: `PerMonitorV2`, hak akses `asInvoker`.
- Hanya satu aplikasi yang berjalan, dijaga dengan mutex bernama.
- [x] Tes `the_window_stays_centred_at_any_scale`: posisi untuk 100%, 150%, dan 200%, juga monitor dengan koordinat negatif.
- [x] Tes `a_spring_settles_on_its_target`.
- [x] Jalankan, gagal; tulis kodenya; jalankan lagi, lolos.
- [x] Jalankan aplikasinya dan ambil tangkapan layar: notch hitam di tengah atas, membuka saat kursor di atasnya, dan klik di luarnya sampai ke aplikasi lain.
- [x] Commit.

### Tugas 7: Lagu, sampul, dan lirik di Windows

**File:** buat `apps/windows/src/features/music/{mod,artwork,view,visualizer}.rs`, `sources/now_playing.rs`, `features/lyrics/{mod,view}.rs`, `notch/{closed,open}.rs`, `components/{button,scrubber}.rs`.

**Memakai:** `Platform`, `Player`, `sync::start` (Tugas 4), `Layout` (Tugas 2), `Panel` (Tugas 6).

**Menghasilkan:** `NowPlaying: Player`, dibaca dari `GlobalSystemMediaTransportControlsSessionManager`.

- [x] Tes `position_continues_from_the_last_report`, `a_song_without_duration_has_no_scrubber`, dan `unsupported_buttons_are_disabled`.
- [x] Jalankan, gagal; tulis kodenya; jalankan lagi, lolos.
- [x] Putar lagu sungguhan di PC ini. Periksa sampul, lirik yang berganti tepat waktu, pinyin lagu Mandarin, jeda, lagu berikutnya, dan slider.
- [x] Commit.

### Tugas 8: Tray dan pengaturan Windows

**File:** buat `apps/windows/src/app/{tray,autostart}.rs`; lengkapi `settings/mod.rs`.

**Menghasilkan:** menu tray berisi status lagu dan lirik, lirik di notch tertutup, pinyin, offset, ambil ulang lirik, bahasa, mulai bersama Windows, perbarui otomatis, cek pembaruan, versi, dan keluar. Mulai bersama Windows memakai `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

- [x] Tes `windows_settings_survive_a_round_trip` dan `every_menu_item_has_its_own_command`.
- [x] Jalankan, gagal; tulis kodenya; jalankan lagi, lolos.
- [x] Coba setiap isi menu di aplikasi yang berjalan. Commit.

### Tugas 9: Memasang pembaruan di kedua platform

**File:** buat `apps/windows/src/features/update/mod.rs` dan `apps/macos/src/features/update/mod.rs`; ubah menu, jendela pengaturan, dan teks.

**Memakai:** `Installer`, `Updater` (Tugas 5).

- Windows: exe yang berjalan diganti namanya menjadi `notch-tail.old.exe`, lalu yang baru menempati namanya. Setelah versi baru berjalan, file lama dihapus.
- macOS: zip dibuka dengan `ditto`, diperiksa dengan `codesign --verify`, lalu `.app` lama ditukar. Setelah versi baru berjalan, `.app` lama dihapus.
- Mulai ulang hanya saat tidak ada lagu yang diputar dan notch tertutup.
- [x] Tes di folder sementara: `the_new_version_takes_the_old_name`, `a_failed_swap_restores_the_old_version`, `the_old_version_is_removed_on_the_next_start`, `a_folder_that_cannot_be_written_is_reported`.
- [x] Jalankan, gagal; tulis kodenya; jalankan lagi, lolos.
- [x] Di PC ini, bangun versi `0.1.1` dan `0.1.2`, lalu perbarui dari server lokal. Pastikan versi baru berjalan dan file lama hilang.
- [x] Pemeriksaan macOS lolos. Commit.

### Tugas 10: Release otomatis dan dokumentasi

**File:** buat `.github/workflows/release.yml`; ubah `README.md`.

- Setiap push dan pull request: `cargo test` dan `cargo clippy --all-targets -- -D warnings` untuk `core` dan aplikasi platformnya, di `macos-latest` dan `windows-latest`, lalu build paketnya.
- Push ke `main` yang tidak hanya mengubah `**.md` atau `docs/**`: versi `<major>.<minor>.<nomor workflow>` dipasang lewat `NOTCH_TAIL_VERSION` dan `Info.plist`, lalu satu release dibuat dengan kedua file.
- Setelah release itu terbit dengan kedua filenya, semua release lain dihapus dengan `gh release delete --yes`. Tag tidak dihapus.
- `contents: write` hanya untuk job release. `concurrency` mencegah dua release berjalan bersamaan.
- [x] Periksa workflow dengan `actionlint`.
- [x] Perbarui README: cara build kedua platform, struktur folder, auto-update, dan izin macOS yang bisa ditanyakan lagi setelah pembaruan.
- [x] Jalankan seluruh tes dan clippy sekali lagi. Commit.
- [ ] Push dan penggabungan ke `main` dilakukan pengguna, setelah aplikasi dicek di Mac. Di PC Windows, versi macOS hanya bisa diperiksa tipenya dengan clippy. Tesnya, termasuk `the_app_is_replaced_and_the_old_one_is_kept` dan `a_damaged_app_is_refused`, baru berjalan di GitHub Actions.
