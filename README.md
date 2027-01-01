# Notch Tail

Aplikasi macOS yang menjadikan notch sebagai pemutar musik, rak file, kalender, dan HUD volume. Lirik baris yang sedang dinyanyikan tampil di bawah notch, di sampingnya, atau melayang di mana saja di layar, lengkap dengan pinyin untuk lagu Mandarin dan artinya dalam bahasa Indonesia atau Inggris.

Ditulis dalam Rust dengan AppKit dan Core Animation. Dibuat di macOS 27 (Apple Silicon) dengan Rust 1.100.

Dibuat oleh [ludfiwahyu](https://github.com/ludfiwahyu).

## Build

Butuh Rust dan Swift. Swift sudah termasuk di Xcode maupun Command Line Tools (`xcode-select --install`).

```sh
./bundle.sh
```

Hasilnya `target/Notch Tail.app`. Aplikasi ini boleh dipindah ke `/Applications`.

Untuk menjalankan tes:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

Tes yang membutuhkan pemutar musik, internet, atau keadaan lain di Mac tidak ikut dijalankan. Jalankan dengan `cargo test -- --ignored --nocapture`.

## Menjalankan

```sh
open "target/Notch Tail.app"
```

Aplikasi tidak muncul di Dock. Kendalinya ada di notch dan di ikon daftar lagu di menu bar.

**Notch tertutup.** Selama lagu diputar, sampul tampil di kiri notch, visualizer di kanan, dan lirik di bawahnya. Semuanya hilang setelah lagu dijeda 3 detik.

**Notch terbuka.** Diamkan kursor di notch selama 0,3 detik, klik notch atau liriknya, gulir ke bawah dengan dua jari, atau tekan ⇧⌘I. Isinya sampul, judul, artis, slider posisi lagu, lima tombol yang bisa diganti, serta lirik dengan baris berikutnya. Notch menutup saat kursor pergi atau saat digulir ke atas. ⇧⌘H menampilkan judul lagu di notch yang tertutup.

**Lirik salah atau tidak ketemu.** Tekan tombol panah melingkar di kanan atas notch yang terbuka. Lirik yang tersimpan dihapus, lalu dicari lagi di semua layanan. Jika hasilnya tetap salah, pilih sendiri lewat **Edit Lirik…**.

**Lirik melayang.** Seret lirik keluar dari notch untuk melepasnya, lalu geser ke mana saja. Seret kembali ke notch untuk mengembalikannya. Bisa juga lewat klik kanan pada lirik, menu bar, atau Pengaturan. Letaknya diingat.

**Rak file.** Bawa file, tautan, atau teks ke notch untuk menitipkannya, lalu bawa keluar lagi ke aplikasi lain. Kotak di kiri langsung membagikan isinya, bawaannya lewat AirDrop. Klik kanan sebuah file untuk membukanya dengan aplikasi lain, Quick Look, mengompres, mengganti nama, atau mengolah gambar: hapus latar, ubah format, dan buat PDF. File hasilnya ditaruh di samping file aslinya.

**Baterai.** Persentasenya ada di kanan atas notch yang terbuka. Keterangan singkat tampil saat pengisi daya dipasang atau dilepas.

**Mati sampai dinyalakan di Pengaturan:**

- **Kalender** dan pengingat di samping pemutar.
- **Cermin** dari kamera.
- **HUD** volume dan kecerahan di notch, pengganti milik macOS.
- Judul lagu saat lagu berganti, wajah kecil selama tidak ada lagu, notch di semua layar, dan notch di layar terkunci.

**Menu bar.** Bagian atas menu menampilkan lagu yang terbaca dan asal liriknya, atau alasan liriknya tidak tampil. Di bawahnya:

- **Lirik di Notch Tertutup**, **Lirik Melayang**, dan **Pinyin** untuk menyalakan atau mematikannya.
- **Offset Lirik** bila lirik terlambat atau terlalu cepat.
- **Edit Lirik…** dan **Ambil Ulang Lirik** untuk lagu yang sedang diputar. Keduanya juga ada di menu klik kanan notch.
- **Pengaturan…** untuk semua yang lain.

Notch dipasang di layar yang punya notch asli. Jika tidak ada, notch tiruan tampil di layar utama. Layar lain bisa dipilih di Pengaturan. Selama pemutar musiknya memenuhi layar, notch hanya sebesar notch aslinya. Gerakan berpegas mati selama **Reduce Motion** di System Settings menyala.

Setelah build ulang, tutup aplikasi yang masih berjalan lewat menu **Keluar**, lalu buka lagi.

## Pengaturan

Bagiannya dikelompokkan di sidebar: **Aplikasi** (Umum, Perilaku, Tampilan), **Musik** (Pemutar, Lirik), dan **Fitur lain** (HUD, Baterai, Rak File, Kalender, Cermin). Bahasanya Indonesia atau Inggris, dipilih di **Umum**. Setiap perubahan langsung terlihat di notch. Pengaturan yang redup sedang tidak ada pengaruhnya, misalnya ukuran lirik di notch selama liriknya melayang.

Pilihan di **Lirik**:

- **Letak lirik**: di bawah notch, atau di sampingnya. Di samping notch, baris yang sedang dinyanyikan ada di kiri dan baris berikutnya di kanan.
- **Tampilkan juga baris berikutnya**: dua baris sekaligus di bawah notch yang tertutup.
- **Arah gulir**: dari bawah ke atas, atau dari kanan ke kiri dengan baris berikutnya di sebelah kanan.
- **Perkecil baris berikutnya**: mati sejak awal, jadi semua baris memakai ukuran font yang sama. Baris yang terlalu panjang tetap mengecil supaya muat saat bergulir ke atas, atau bergeser sendiri saat bergulir ke kiri.
- **Ukuran font** diatur terpisah untuk notch tertutup, notch terbuka, dan lirik melayang.

## Sumber musik

Dipilih di **Pengaturan > Pemutar**.

- **Spotify**, pilihan bawaan. Butuh aplikasi desktopnya. Spotify hanya bisa mengulang daftar lagu, tidak satu lagu.
- **Apple Music**, termasuk tombol favorit.
- **YouTube Music**, lewat [aplikasi desktop th-ch](https://github.com/th-ch/youtube-music) dengan plugin API Server yang menyala di port 26538. Aplikasi itu meminta persetujuan saat pertama kali tersambung.
- **Aplikasi apa pun** yang tampil di Now Playing macOS, misalnya browser. Memakai fungsi macOS yang tidak resmi, jadi bisa berhenti berfungsi setelah macOS diperbarui.

## Izin

Setiap izin baru diminta saat fiturnya dipakai. Setelah build ulang, macOS bisa menanyakannya lagi.

| Izin | Dipakai untuk |
| --- | --- |
| Automation | Membaca dan mengendalikan Spotify atau Apple Music |
| Calendars, Reminders | Kalender di samping pemutar |
| Camera | Cermin |
| Accessibility | HUD, yang harus menangkap tombol volume dan kecerahan |

Jika terlanjur menolak, nyalakan lagi di **System Settings > Privacy & Security**.

## Lirik yang tidak cocok

Lirik dicari di LRCLIB, NetEase, QQ Music, dan Kugou. Yang dipakai hanya lirik sinkron dengan judul yang sama dan durasi yang selisihnya paling banyak 3 detik. Lagu yang liriknya telanjur salah bisa diperbaiki dengan dua cara:

- **Ambil Ulang Lirik** menghapus lirik yang tersimpan, lalu mencarinya lagi.
- **Edit Lirik…** membuka jendela untuk memilih atau mengedit sendiri:
  - Cari dengan judul dan artis lain, lalu klik salah satu hasil untuk memakai liriknya. Hasil bertanda **Tanpa waktu** hanya berisi teks.
  - **Tandai Waktu** (⌘↩) memberi baris di kursor waktu lagu saat ini, lalu pindah ke baris berikutnya.
  - **Putar dari Baris Ini** memutar lagu dari waktu baris itu, untuk mengecek ketepatannya.
  - **Lebih cepat** dan **Lebih lambat** menggeser semua baris sekaligus.
  - **Simpan** (⌘S) langsung memakainya di notch. Teks kosong yang disimpan berarti lagunya tanpa lirik.

Setiap baris ditulis sebagai `[menit:detik.perseratus]teks`. Baris yang belum punya waktu tetap tersimpan, tetapi tidak tampil di notch.

## Arti lirik

Lirik diterjemahkan di Mac ini oleh fitur terjemahan bawaan macOS, tanpa mengirim lirik ke internet. Bahasa lagu dan bahasa artinya harus sudah diunduh di **System Settings > General > Language & Region > Translation Languages…**.

Lagu yang baru pertama kali diputar diterjemahkan sekitar 2 detik per baris, mulai dari baris yang sedang dinyanyikan. Hasilnya disimpan, jadi langsung tampil saat lagu itu diputar lagi.

## Data

- Pengaturan: `~/Library/Application Support/notch-tail/settings.toml`. Isi yang tidak dikenal diabaikan.
- Isi rak: `~/Library/Application Support/notch-tail/shelf.toml`. Yang disimpan hanya letak filenya, bukan salinannya.
- Lirik dan artinya: `~/Library/Caches/notch-tail/`. Setiap lagu punya file `.lrc` untuk lirik, serta `.id.toml` atau `.en.toml` untuk artinya. Terjemahan yang kurang pas bisa diperbaiki di file itu, dan dipakai saat lagunya dimuat lagi. Hapus filenya untuk mengambil atau menerjemahkan ulang.
- Lirik diambil dari [LRCLIB](https://lrclib.net). Yang dikirim hanya judul, artis, album, dan durasi lagu.
- Jika tidak ada di LRCLIB, dan saat mencari lewat jendela **Edit Lirik**, lirik juga dicari di NetEase Cloud Music, QQ Music, dan Kugou. Yang dikirim hanya judul dan artis. API ketiganya tidak resmi, jadi sewaktu-waktu bisa berhenti berfungsi.
- Sampul diunduh dari alamat yang diberikan pemutar musiknya, dan tidak disimpan.
- Pinyin dihitung di Mac ini dari kamus di dalam aplikasi, tanpa internet.

## Struktur kode

```text
src/
  main.rs        titik masuk
  app/           pengendali: menerima semua klik dan menu, menyimpan pengaturan, menjalankan timer
  notch/         jendela notch: bentuk, gerakan, serta isi saat tertutup dan terbuka
    geometry/    hitungan ukuran dan letak saja, jadi mudah dites
  features/      satu modul untuk setiap fitur
    music/       lagu yang diputar, tombol pemutar, sampul, dan visualizer
      sources/   Spotify, Apple Music, YouTube Music, Now Playing
    lyrics/      lirik, pinyin, arti, editor, dan lirik melayang
      search/    LRCLIB, NetEase, QQ Music, Kugou
    hud/         volume, kecerahan, dan lampu keyboard
    calendar/    acara dan pengingat
    shelf/       rak file
    battery.rs   baterai
    mirror.rs    cermin
  settings/      isi file pengaturan dan daftar pilihannya
    window/      jendela pengaturan
  strings/       semua teks, satu file untuk setiap bahasa
  components/    komponen UI yang dipakai beberapa kali: tombol, slider, label, menu, panel
  utils/         alat bantu tanpa hubungan dengan fitur: animasi, gambar, waktu
helper/          program Swift kecil untuk terjemahan, Now Playing, dan ikon
```

Baris pertama setiap file menjelaskan isinya.

**Alur kerjanya.** `features/music/sync.rs` berjalan di thread sendiri: membaca pemutar, lalu memuat sampul, lirik, dan artinya ke satu `State`. Setiap 50 milidetik `Controller` di `app/mod.rs` membaca `State` itu bersama pengaturan, lalu meminta notch dan lirik melayang menyamakan tampilannya. Klik berjalan ke arah sebaliknya: tombol mengirim action ke `Controller`, yang mengubah pengaturan atau mengirim perintah ke pemutar.

**Mulai dari mana:**

| Ingin | Buka |
| --- | --- |
| Menambah pengaturan | `settings/mod.rs` untuk nilainya, `settings/options.rs` untuk jenisnya, `strings/` untuk namanya, lalu satu baris di `settings/window/sections.rs` |
| Mengubah teks atau menambah bahasa | `strings/`. Teks yang belum ada di salah satu bahasa membuat build gagal |
| Menambah sumber musik | Satu file di `features/music/sources/`, lalu daftarkan di `Source` |
| Menambah layanan lirik | Satu file di `features/lyrics/search/`, lalu daftarkan di `mod.rs`-nya |
| Mengubah ukuran atau letak isi notch | `notch/geometry/`, beserta tesnya di `tests.rs` |
| Mengubah tampilan baris lirik | `features/lyrics/view.rs`, dipakai notch dan lirik melayang |

**Menaruh kode baru.** Yang hanya dipakai satu fitur tinggal di folder fitur itu. Pindahkan ke `components/` atau `utils/` setelah dipakai lebih dari satu tempat. Keduanya tidak boleh memakai kode dari `features/`, `notch/`, atau `app/`.

## Referensi

- Now Playing dibaca lewat perl dengan kode sendiri. Tekniknya dijelaskan di [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter).

## Lisensi

[GPL-3.0](LICENSE).
