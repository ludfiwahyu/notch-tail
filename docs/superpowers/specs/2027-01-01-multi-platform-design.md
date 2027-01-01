# Desain: Notch Tail di Windows dan macOS, dengan auto-update

## Tujuan

Notch Tail berjalan di Windows tanpa menghilangkan versi macOS. Kode setiap platform dipisah supaya mudah dibaca, dan strukturnya siap untuk Android. Setiap commit baru di `main` menjadi release, dan aplikasi yang terpasang memperbarui dirinya sendiri.

Yang diminta pengguna:

- Berjalan di Windows, dan tetap berjalan di Mac.
- Kode dan konfigurasi yang berbeda antar platform dipisah. Android menyusul.
- Commit baru menghasilkan release, dan ada pengaturan auto-update.
- Saat ada release baru, versi lama dihapus.

## Bukan tujuan sekarang

- Aplikasi Android. Yang disiapkan hanya batas `core`-nya.
- Di Windows, pada versi pertama: arti lirik, rak file, kalender, cermin, HUD, baterai, editor lirik, dan lirik melayang. HUD, baterai, lirik melayang, editor lirik, cermin, dan rak file sudah ditambahkan setelah itu.
- Mengubah tampilan atau perilaku versi macOS, selain menambahkan auto-update.

## Batasan

- Aplikasi macOS tidak bisa dijalankan dari PC Windows tempat kode ini ditulis. Buktinya harus datang dari GitHub Actions dan dari pengecekan di Mac sebelum branch digabung ke `main`.
- `settings.toml` milik pengguna macOS yang sudah ada harus tetap terbaca.
- Tanda tangan aplikasi macOS masih ad-hoc dan berubah di setiap build. Akibatnya macOS bisa menanyakan izin lagi setelah setiap pembaruan.

## Pendekatan

1. **Logika bersama, tampilan asli per platform (dipilih).** Kode macOS hampir tidak berubah, dan setiap platform memakai animasi dan API sistemnya sendiri. Konsekuensinya, tampilan ditulis sekali untuk setiap platform.
2. **Satu UI untuk Windows dan Android, macOS tetap AppKit.** Kodenya lebih sedikit, tetapi animasi dan integrasi sistemnya lebih terbatas. Android tetap butuh kode Kotlin untuk tampil di atas aplikasi lain.
3. **Satu UI untuk semua.** Ditolak, karena 16.690 baris di file yang memakai API Apple harus ditulis ulang.

## Struktur

```text
crates/core/           dipakai semua, tanpa kode khusus platform
apps/macos/            AppKit
apps/windows/          Win32, Direct2D, DirectComposition
apps/android/          nanti: Kotlin yang memanggil crates/core
.github/workflows/     tes, build, dan release
```

Isi `crates/core` dan setiap folder di `apps/` memakai susunan dan nama yang sama. Namanya mengikuti yang sudah ada di repo:

| Folder | Di `crates/core/src/` | Di `apps/<platform>/src/` |
| --- | --- | --- |
| `app/` | isi menu | pengendali, menu atau tray, mulai saat login |
| `notch/` | `geometry/`, gestur | jendela notch dan gambarnya |
| `features/music/` | tipe lagu, sinkronisasi, YouTube Music | pembaca lagu, sampul, tampilan pemutar |
| `features/lyrics/` | LRC, pencarian, pinyin, letak lirik melayang, cara kerja editor di `editor/` | tampilan lirik, jendela lirik melayang dan editornya |
| `features/update/` | mengecek, mengunduh, memverifikasi | memasang dan memulai ulang |
| `features/hud/` | arti tombol media, pilihan ikon dan angka | mengubah volume dan kecerahan, tampilan HUD |
| `features/mirror` | kapan kameranya menyala dan mati | membaca gambar kamera, tampilan cermin |
| `features/shelf` | isi rak, yang dipilih, menu, letak isinya, pilihan ubah format, penulis ZIP dan PDF | seret dan lepas, gambar kecil, menjalankan aksinya |
| `settings/` | semua pengaturan, isi jendelanya di `page.rs`, dan kisi ukuran pemutar di `board.rs` | bawaan dan yang belum ada di platform itu, dan jendelanya di `window/` |
| `strings/` | teks Indonesia dan Inggris | tidak ada |
| `components/` | lembar menu, pemilih warna, sakelar, tombol, batang gulir, title bar | jendela, popup, dan komponen UI lain, serta alat gambar untuk komponen `core` |
| `utils/` | palet warna, animasi, dan alat bantu lain tanpa API platform | alat bantu dengan API platform |

Di luar `src/`, setiap aplikasi punya folder `package/` untuk ikon, manifest, dan skrip pembuat paketnya. Untuk macOS isinya `bundle.sh`, `Info.plist`, `icon.icns`, dan `helper/`.

Aturan konsistensinya:

- Satu fitur memakai nama folder yang sama di mana pun. Untuk mencari kode lirik di Windows, buka `apps/windows/src/features/lyrics/`.
- Fitur yang belum ada di suatu platform tidak dibuatkan folder kosong.
- Folder baru yang namanya tidak ada di tabel ini harus ditambahkan ke tabel dulu.
- Android memakai nama yang sama sebagai nama package Kotlin, di dalam susunan folder yang diwajibkan Gradle.

Aturan batasnya:

- `core` tidak memakai `cfg(target_os)` dan tidak bergantung pada crate `objc2` atau `windows`.
- Yang berbeda antar platform masuk ke `core` sebagai trait: pembaca lagu, penerjemah, pemasang pembaruan, serta alat ukur dan gambar komponen. Implementasinya ada di folder aplikasinya.
- `core` memakai tipe titik, ukuran, dan kotak miliknya sendiri. Setiap aplikasi mengubahnya ke tipe platformnya.
- Semua pengaturan ada di satu struct di `core` dan satu file TOML, di tingkat yang sama, supaya file lama tetap terbaca. Setiap aplikasi hanya menentukan bawaannya, dan daftar `PLATFORM` berisi yang belum ada di sana.

## Aplikasi Windows, versi pertama

- Ditulis dalam Rust dengan crate `windows`. Jendelanya transparan, selalu di atas, tidak mengambil fokus, dan tidak muncul di taskbar. Gambarnya memakai Direct2D dan DirectComposition.
- Lagu dibaca dari `GlobalSystemMediaTransportControlsSessionManager`, API resmi Windows yang diisi oleh Spotify, browser, dan pemutar lain yang mendukungnya.
- Untuk video di browser, judulnya dipecah menjadi nama-nama di `core/src/features/lyrics/search/title.rs`, lalu dicari dan dicocokkan di `video.rs` dengan hasil layanan lirik. Pencarian lewat Google tidak dipakai: layanan liriknya sudah bisa mencari dengan judul, dan hasilnya langsung berisi artis serta durasi untuk dicocokkan.
- Notch tertutup menampilkan sampul, visualizer, dan lirik. Notch terbuka menampilkan judul, artis, slider posisi, tombol pemutar, dan lirik dengan baris berikutnya.
- Ikon tray berisi lagu yang terbaca, lirik, pinyin, offset lirik, pengaturan, bahasa, mulai bersama Windows, auto-update, cek pembaruan, dan keluar.
- Selama ada aplikasi layar penuh di layarnya, notch menghilang seluruhnya. Di macOS notch hanya mengecil.
- Pengaturan di `%APPDATA%\notch-tail\settings.toml`, cache lirik di `%LOCALAPPDATA%\notch-tail\cache`.

## Jendela pengaturan di Windows

Yang diminta pengguna: pengaturan yang mirip versi macOS, lirik beberapa baris yang bergulir halus ke atas atau dari kanan ke kiri, huruf Mandarin yang tidak pecah, serta pilihan jenis dan ukuran font.

- **Digambar sendiri dengan Direct2D (dipilih).** Alat gambarnya sudah ada untuk notch, dan hasilnya bisa dibuat mirip macOS. Konsekuensinya, pembaca layar belum bisa membaca isinya.
- Kontrol bawaan Win32 ditolak karena tampilannya kuno dan tidak mengikuti mode gelap. WinUI ditolak karena pengguna harus memasang runtime tambahan.
- Bagiannya, urutannya, dan teksnya sama dengan di macOS, tanpa fitur yang belum ada di Windows. Semuanya bisa dipakai dengan keyboard.
- Warna aksen Windows dicampur putih atau hitam seperlunya, sampai kontrasnya 4:1 terhadap latarnya.
- Notch tertutup menampilkan 0 sampai 3 baris berikutnya, bawaannya 1.
- Huruf Mandarin dihaluskan ke dua arah, dengan kontras lebih tinggi dan tebal normal sebagai bawaan. Huruf tebal goresannya menempel di layar berskala 100%. Teks yang sedang bergulir tidak dibulatkan ke piksel, supaya gerakannya halus.

## Komponen bersama

Yang diminta pengguna: popup yang tidak memakai tampilan bawaan Windows, fitur yang sama di semua platform, dan kode yang dipakai bersama selama memungkinkan.

- Isi menu disusun sekali di `core/src/app/menu.rs`. Di Windows barisnya digambar sendiri, di macOS dijadikan `NSMenu` karena menu bawaannya sudah mengikuti tampilan sistem.
- Komponen di `core/src/components/` mengurus susunan, mouse, keyboard, dan gambarnya lewat trait `Ruler` dan `Painter`. Aplikasi hanya menyediakan jendela dan alat gambarnya.
- Menu, pertanyaan sebelum lirik hasil edit dihapus, dan pemilih warna di Windows memakai komponen itu. Seperti jendela pengaturannya, isinya belum bisa dibaca pembaca layar.
- Isi jendela pengaturan disusun sekali di `core/src/settings/page.rs`: bagian, kelompok, baris, serta akibat setiap kontrolnya. Di Windows barisnya digambar sendiri, di macOS dijadikan kontrol AppKit.
- Fitur yang baru ada di satu platform dipindahkan bertahap. Logika dan pengaturannya masuk ke `core`, dan yang tersisa di aplikasinya hanya API platform.
- Isi notch tertutup dipilih sekali di `core/src/notch/closed.rs`. Wajah, teks berjalan, gerakan menggulir, dan susunan tombol pemutar juga dihitung di `core`.
- Editor lirik punya satu cara kerja di `core/src/features/lyrics/editor/`: mengikuti lagu, mencari, menandai waktu, dan menyimpan. Setiap aplikasi hanya memasang kotak teksnya. Di macOS isinya kontrol AppKit, di Windows digambar dari `page.rs`.
- Kotak teks di Windows memakai RichEdit, karena masukan huruf Mandarin, undo, dan pilihan teks terlalu berisiko ditulis ulang. Kotaknya punya permukaan sendiri (`WS_EX_LAYERED`), supaya tidak tertutup gambar Direct2D di jendelanya.
- Di Windows, menutup editor atau aplikasinya selagi ada perubahan yang belum disimpan memunculkan pertanyaan di popup yang sama dengan menunya.
- HUD di Windows mengambil tombol volume dengan pintasan Windows (`RegisterHotKey`), bukan dengan penyadap keyboard. Aplikasi jadi tidak pernah melihat tombol lain. Tombol kecerahan tidak sampai ke aplikasi, sehingga perubahannya dibaca berkala dari layar bawaan laptop.
- Yang tidak bisa disamakan di Windows: getaran trackpad dan layar kunci tidak punya API untuk aplikasi biasa, dan AirDrop hanya ada di perangkat Apple.

## Release

- Setiap push ke `main` menjalankan tes di macOS dan Windows, membangun keduanya, lalu membuat satu GitHub Release. Perubahan yang hanya menyentuh dokumentasi tidak membuat release.
- Branch lain dan pull request hanya menjalankan tes dan build.
- Versinya `major.minor` dari `Cargo.toml` ditambah nomor urut workflow, misalnya `0.1.42`.
- Release lama dihapus hanya setelah release baru terbit lengkap dengan kedua filenya. Tag git-nya tetap ada, supaya commit setiap versi bisa dicari dan dibangun ulang.

## Auto-update

- Pengaturan **Perbarui otomatis** ada di kedua platform dan menyala sejak awal. Jika dimatikan, menu **Cek pembaruan** tetap bisa dipakai.
- Aplikasi mengecek release terbaru saat dibuka dan setiap 6 jam, hanya dari repo `ludfiwahyu/notch-tail`, lewat HTTPS.
- File yang diunduh harus cocok dengan SHA-256 dari GitHub. Jika tidak cocok, file dibuang dan versi yang terpasang tidak disentuh.
- Aplikasi dimulai ulang setelah satu menit tanpa lagu dan tanpa notch yang terbuka. Jendela pengaturan dan editor lirik juga harus tertutup. Jika lagu terus diputar, versi baru dipakai saat aplikasi dibuka lagi.
- Versi lama di komputer disimpan sampai versi baru berhasil berjalan, lalu dihapus. Jika pemasangan gagal, versi lama dikembalikan.
- Build lokal tidak punya nomor release, jadi tidak pernah memperbarui dirinya.

SHA-256 dari GitHub melindungi dari unduhan yang rusak atau terpotong, tetapi tidak dari akun GitHub yang diambil alih. Perlindungan untuk itu membutuhkan kunci penandatanganan tersendiri, dan belum termasuk di sini.

## Bukti selesai

- `cargo test` dan `cargo clippy -- -D warnings` lolos untuk `core` dan `apps/windows` di Windows.
- Aplikasi Windows dijalankan di PC ini, membaca lagu yang diputar, dan menampilkan liriknya.
- Pembaruan dites dengan server tiruan: berhasil, SHA-256 salah, unduhan terputus, dan pemasangan gagal.
- GitHub Actions lolos untuk macOS, lalu aplikasinya dicek di Mac sebelum digabung.

## Diserahkan ke pembuat

Nama modul di dalam setiap folder, detail animasi di Windows, dan bentuk persis trait di `core`.
