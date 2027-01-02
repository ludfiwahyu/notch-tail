# Notch Tail

Aplikasi yang menjadikan notch sebagai pemutar musik dan tempat lirik, untuk macOS dan Windows. Baris yang sedang dinyanyikan tampil di bawah, di samping, atau di dalam notch, lengkap dengan pinyin untuk lagu Mandarin.

| | macOS | Windows |
| --- | --- | --- |
| Sampul, tombol pemutar, visualizer | ✓ | ✓ |
| Lirik dan pinyin di notch | ✓ | ✓ |
| Lirik untuk video YouTube di browser | ✓ | ✓ |
| Auto-update | ✓ | ✓ |
| Editor lirik, lirik melayang | ✓ | ✓ |
| HUD, baterai, cermin, rak file | ✓ | ✓ |
| Arti lirik, kalender | ✓ | belum |

Ditulis dalam Rust. Versi macOS memakai AppKit dan Core Animation, versi Windows memakai Win32, Direct2D, dan DirectComposition. Android menyusul.

Dibuat oleh [ludfiwahyu](https://github.com/ludfiwahyu).

## Memasang

Unduh dari [release terbaru](https://github.com/ludfiwahyu/notch-tail/releases/latest):

| File | Untuk | Auto-update |
| --- | --- | --- |
| `notch-tail-windows-x64-setup.exe` | Windows, lewat installer | ✓ |
| `notch-tail-windows-x64-portable.zip` | Windows, tanpa dipasang | tidak |
| `notch-tail-macos-arm64.dmg` | macOS di Apple Silicon | ✓ |

**Windows 11.** Windows 10 belum pernah dicoba. Installernya tidak butuh izin admin, dan memasang aplikasinya di `%LOCALAPPDATA%\Programs\Notch Tail` untuk pengguna yang sedang login. Hapus lewat **Settings > Apps > Installed apps**. Pengaturan dan lirik yang tersimpan tidak ikut dihapus. Filenya tidak ditandatangani, jadi SmartScreen bisa memperingatkan saat pertama kali dibuka: pilih **More info > Run anyway**.

**Windows portable.** Ekstrak zip-nya ke folder mana saja yang boleh ditulis, misalnya di flash disk, lalu buka `notch-tail.exe`. Pengaturan, isi rak, dan lirik disimpan di `notch-tail-data` di sebelahnya, jadi pindahkan keduanya bersama-sama. Untuk memperbaruinya, tutup aplikasinya, lalu ganti `notch-tail.exe` dengan yang ada di zip terbaru.

**macOS.** Buka dmg-nya, lalu seret **Notch Tail** ke **Applications**. Aplikasinya belum dinotarisasi Apple, jadi macOS menolaknya saat pertama kali dibuka. Izinkan di **System Settings > Privacy & Security > Open Anyway**.

## Auto-update

Setiap perubahan kode di branch `main` menjadi release baru. Aplikasi yang terpasang mengeceknya saat dibuka dan setiap 6 jam, lalu memperbarui dirinya tanpa membuka installer lagi:

1. File yang diunduh harus cocok dengan SHA-256 dari GitHub. Jika tidak, file itu dibuang.
2. Aplikasi dibuka ulang setelah satu menit tanpa lagu, tanpa notch yang terbuka, dan tanpa jendela pengaturan.
3. Setelah versi baru berjalan, versi lama di komputer dihapus.

Matikan di **Pengaturan > Tentang**, atau lewat **Perbarui Otomatis** di menu. **Cek Pembaruan** di menu tetap bisa dipakai. Versi portable tidak punya keduanya.

Di GitHub hanya release terbaru yang punya file unduhan, karena file versi lama dihapus setiap kali versi baru terbit. Halaman dan tag setiap versi tetap ada, jadi versi lama bisa dibangun ulang dari kodenya.

## Windows

Aplikasi tidak muncul di taskbar. Kendalinya ada di notch dan di ikon tray.

- **Notch tertutup** menampilkan sampul, visualizer, dan lirik selama lagu diputar. Semuanya hilang setelah lagu dijeda 3 detik.
- **Notch terbuka** setelah kursor didiamkan 0,3 detik di notch, diklik, digulir ke bawah, atau setelah Ctrl+Alt+Shift+I. Menggulir ke atas menutupnya.
- **Judul lagu** tampil sebentar di notch yang tertutup dengan Ctrl+Alt+Shift+H. Kedua pintasan bisa diganti di Pengaturan.
- **Menu** terbuka dari ikon tray atau klik kanan di notch. Isinya tiga kelompok: **Tampilkan** (pemutar, lirik di notch tertutup, lirik melayang, pinyin), **Lirik** (edit, ambil ulang, offset), dan **Aplikasi** (bahasa, buka saat login, pembaruan). Bisa juga dipakai dengan tombol panah, Enter, dan Esc.
- **Tutup Notch Tail** di baris terakhir menu itu menutup aplikasinya.
- **Ikon tray** awalnya disembunyikan Windows di balik panah **^** di taskbar. Seret ikonnya ke taskbar supaya selalu tampil. Ikonnya bisa dimatikan di Pengaturan.
- **Pengaturan** terbuka dari tombol gerigi di notch yang terbuka, atau dari menu.
- Selama ada aplikasi layar penuh, notch menghilang. Dengan **Tetap tampil** di **Game & Layar Penuh > Saat layar penuh**, notch tetap ada di atasnya.
- **Saat main game** atau saat sebuah aplikasi memenuhi layar, klik menembus notch dan lirik yang melayang, dan kursor yang lewat tidak membuka notch. Tahan **F10+F11** untuk memakai keduanya dengan mouse. Pintasan keyboard tetap berfungsi. Tombol yang ditahan dan kapan notch terkunci diatur di **Game & Layar Penuh > Saat main game**.

Game dikenali dari folder Steam dan Xbox, atau dari daftar game milik Windows. Bila sebuah game belum dikenali, buka Xbox Game Bar (Win+G) di game itu, lalu centang **Remember this is a game** di pengaturannya.

Lagu dibaca dari sesi media Windows, jadi semua pemutar yang muncul di panel volume Windows bisa dipakai: Spotify, browser, Apple Music, dan lainnya. Untuk memakai satu pemutar saja, misalnya YouTube di satu tab, pilih [sumber musiknya](#sumber-musik). Tombol yang tidak didukung pemutarnya berwarna abu-abu. Tombol volume mengatur volume pemutarnya saja, bukan volume Windows. Klik sampulnya untuk membuka pemutarnya.

Tombol favorit hanya berfungsi untuk aplikasi YouTube Music dengan **API Server** yang menyala, karena pemutar lain tidak menyediakannya di Windows.

**Lirik melayang.** Seret lirik keluar dari notch untuk melepasnya, atau nyalakan lewat menu atau Pengaturan. Klik di atas lirik itu tembus ke aplikasi di belakangnya. Untuk menggesernya lagi atau menyeretnya kembali ke notch, tahan **F10+F11**, atau nyalakan **Lirik Melayang Bisa Digeser** di menu. Letaknya diingat.

**Baterai** laptop ada di kanan atas notch yang terbuka. Klik untuk melihat rinciannya. Keterangan singkat tampil saat pengisi daya dipasang atau dilepas.

**Rak file.** Bawa file, tautan, atau teks ke notch untuk menitipkannya, lalu bawa keluar lagi ke aplikasi lain. Kotak di kiri membagikan isinya lewat jendela Bagikan milik Windows, yang juga mengirim ke perangkat di sekitar. Klik dua kali untuk membuka sebuah item, dan Ctrl+klik untuk memilih beberapa. Klik kanan untuk membukanya dengan aplikasi lain, menampilkannya di File Explorer, mengompres, mengganti nama, menyalin, atau mengolah gambar: ubah format dan buat PDF. File hasilnya ditaruh di samping file aslinya, dan langsung ada di rak. Gambar bisa diubah ke HEIC bila **HEVC Video Extensions** dari Microsoft Store terpasang. Quick Look dan hapus latar hanya ada di macOS.

**HUD** volume dan kecerahan di notch menggantikan milik Windows, setelah dinyalakan di Pengaturan. Tombol volume mengubah volume 2% sekali tekan, atau 1% bersama Alt+Shift. Windows tidak mengizinkan aplikasi mengambil alih tombol kecerahan, jadi HUD bawaannya tetap ikut tampil untuk kecerahan. Selama notch tersembunyi, tombol volume kembali ke Windows.

Yang juga mati sampai dinyalakan di Pengaturan: judul lagu saat lagu berganti, wajah kecil selama tidak ada lagu, notch di semua layar, dan notch yang tidak ikut terekam saat layar dibagikan.

Pengaturan disimpan di `%APPDATA%\notch-tail\settings.toml`, isi rak di `shelf.toml` di folder yang sama, dan lirik di `%LOCALAPPDATA%\notch-tail\cache`. Versi portable menyimpan semuanya di `notch-tail-data` di sebelah exe-nya. Yang disimpan di rak hanya letak filenya, bukan salinannya.

**Cermin** dari kamera pertama yang ditemukan Windows, setelah dinyalakan di Pengaturan. Tombolnya ada di kanan atas notch yang terbuka. Klik cerminnya untuk mematikan dan menyalakan kamera. Kameranya selalu mati selama notch tertutup. Bila Windows belum mengizinkannya, klik cerminnya untuk membuka **Settings > Privacy & security > Camera**, lalu nyalakan **Let desktop apps access your camera**.

### Pengaturan di Windows

Susunannya seperti di macOS: **Umum**, **Notch** (Tampilan, Letak & Ukuran, Perilaku, Game & Layar Penuh), **Musik** (Pemutar, Lirik, Lirik Melayang), **Fitur lain** (HUD, Baterai, Rak File, Cermin), dan **Tentang**. Jendelanya mengikuti mode gelap dan warna aksen Windows. Setiap perubahan langsung terlihat di notch, dengan lirik contoh bila tidak ada lagu.

Jendela pengaturan selalu berada di atas aplikasi lain. Selama jendela itu terbuka, notch dan lirik yang melayang juga tetap terlihat di atas game atau film, dan bisa dipakai dengan mouse tanpa menahan **F10+F11**.

Di **Pemutar**, **Tampilkan pemutar** menyembunyikan sampul, visualizer, dan tombolnya, jadi hanya liriknya yang tampil. **Tema pemutar** memilih isi notch yang terbuka: **Lengkap**, **Hanya tombol**, atau **Mengapit lirik**, dengan sampul di kiri, tombol di kanan, dan lirik di antaranya.

Ukuran sampul dan pemutar yang lengkap diatur sendiri-sendiri di sebuah kisi. Seret sudut sampulnya, atau sudut judul dan tombolnya. Satu langkahnya 1 poin. Slider di bawahnya untuk angka yang tepat: **Ukuran sampul** 32 sampai 128, **Tinggi pemutar** 54 sampai 138, dan **Lebar pemutar** 430 sampai 578. Semakin kecil sampul dan pemutarnya, semakin tinggi letak liriknya. Selama cermin tampil, pemutarnya setinggi cerminnya.

Di **Tampilan**, **Latar notch** punya tiga tema: **Hitam**, **Tembus pandang**, dan **Hanya di belakang objek**. Di tema terakhir, latarnya hanya ada di belakang sampul, visualizer, dan tombol, sedangkan bagian tengah notch kosong. Tema itu cocok untuk game yang skornya berada di tengah atas layar. **Kepekatan latar** mengatur dua tema terakhir, dari 0% sampai 100%.

Di **Letak & Ukuran > Letak notch**, dua slider memindahkan notch ke mana saja di layar: **Dari kiri ke kanan** dan **Dari atas ke bawah**. Tempat biasanya 50% dan 0%, menempel di tengah atas layar. Di tempat lain notch melayang dengan keempat sudut membulat. Di dekat tepi layar, notch terbuka ke arah yang masih muat, misalnya ke atas bila berada di bawah. Notch tidak pernah menutupi taskbar. Selama jendela pengaturan terbuka atau editor lirik dipakai, notch yang melayang berada di belakang jendela itu, dan muncul sebentar di depan setiap kali pengaturannya diubah.

Pilihan di **Lirik**:

- **Letak lirik**: di bawah notch, di sampingnya, atau di dalamnya. Di samping notch, baris yang sedang dinyanyikan ada di kiri dan baris berikutnya di kanan. Di dalam notch, liriknya menempel di tepi atas layar, di antara sampul dan visualizer.
- **Baris berikutnya**: sampai 3 baris di bawah baris yang sedang dinyanyikan, diatur terpisah untuk notch tertutup dan terbuka. Di samping notch selalu satu baris.
- **Arah gulir**: dari bawah ke atas, atau dari kanan ke kiri dengan baris berikutnya di sebelah kanan.
- **Ukuran font**: terpisah untuk notch tertutup dan terbuka.
- **Jenis font**: semua font yang terpasang, dengan font Mandarin di urutan atas. Ketik namanya untuk mencarinya. Pinyin selalu memakai font bawaan Windows.
- **Tebal huruf**: tipis, normal, atau tebal. Di layar dengan skala 100%, huruf Mandarin paling jelas dengan pilihan normal.
- **Warna** lirik dan pinyin, dan **Garis tepi huruf** dengan warnanya sendiri. Tebal garisnya 0% sampai 15% dari ukuran font, dan 0% berarti tanpa garis. Garis tepi membuat lirik tetap terbaca di latar yang tembus pandang, misalnya di atas game.

## macOS

Aplikasi tidak muncul di Dock. Kendalinya ada di notch dan di ikon daftar lagu di menu bar.

**Notch tertutup.** Selama lagu diputar, sampul tampil di kiri notch, visualizer di kanan, dan lirik di bawahnya. Semuanya hilang setelah lagu dijeda 3 detik.

**Notch terbuka.** Diamkan kursor di notch selama 0,3 detik, klik notch atau liriknya, gulir ke bawah dengan dua jari, atau tekan ⇧⌘I. Isinya sampul, judul, artis, slider posisi lagu, lima tombol yang bisa diganti, serta lirik dengan baris berikutnya. Notch menutup saat kursor pergi atau saat digulir ke atas. ⇧⌘H menampilkan judul lagu di notch yang tertutup.

**Lirik salah atau tidak ketemu.** Tekan tombol panah melingkar di kanan atas notch yang terbuka. Lirik yang tersimpan dihapus, lalu dicari lagi di semua layanan. Jika hasilnya tetap salah, pilih sendiri lewat **Edit Lirik…**.

**Lirik melayang.** Seret lirik keluar dari notch untuk melepasnya, atau nyalakan lewat klik kanan di notch, menu bar, atau Pengaturan. Klik di atas lirik itu tembus ke aplikasi di belakangnya. Untuk menggesernya lagi atau menyeretnya kembali ke notch, tahan ⌃⌥, atau nyalakan **Lirik Melayang Bisa Digeser** di menu bar. Letaknya diingat.

**Rak file.** Bawa file, tautan, atau teks ke notch untuk menitipkannya, lalu bawa keluar lagi ke aplikasi lain. Kotak di kiri langsung membagikan isinya, bawaannya lewat AirDrop. Klik kanan sebuah file untuk membukanya dengan aplikasi lain, Quick Look, mengompres, mengganti nama, atau mengolah gambar: hapus latar, ubah format, dan buat PDF. File hasilnya ditaruh di samping file aslinya.

**Baterai.** Persentasenya ada di kanan atas notch yang terbuka. Keterangan singkat tampil saat pengisi daya dipasang atau dilepas.

**Mati sampai dinyalakan di Pengaturan:**

- **Kalender** dan pengingat di samping pemutar.
- **Cermin** dari kamera.
- **HUD** volume dan kecerahan di notch, pengganti milik macOS.
- Judul lagu saat lagu berganti, wajah kecil selama tidak ada lagu, notch di semua layar, dan notch di layar terkunci.

**Menu bar.** Bagian atas menu menampilkan lagu yang terbaca dan asal liriknya, atau alasan liriknya tidak tampil. Di bawahnya:

- **Tampilkan**: **Pemutar**, **Lirik di Notch Tertutup**, **Lirik Melayang**, dan **Pinyin** untuk menyalakan atau mematikannya.
- **Lirik**: **Edit Lirik…** dan **Ambil Ulang Lirik** untuk lagu yang sedang diputar, dan **Offset Lirik** bila liriknya terlambat atau terlalu cepat. Edit dan ambil ulang juga ada di menu klik kanan notch.
- **Aplikasi**: **Bahasa aplikasi**, **Buka Saat Login**, **Perbarui Otomatis**, dan **Cek Pembaruan**. Cek Pembaruan hanya aktif di aplikasi yang diunduh dari release.
- **Pengaturan…**, dan **Tutup Notch Tail** di baris terakhir.

Notch dipasang di layar yang punya notch asli. Jika tidak ada, notch tiruan tampil di layar utama. Layar lain bisa dipilih di Pengaturan. Selama pemutar musiknya memenuhi layar, notch hanya sebesar notch aslinya. Gerakan berpegas mati selama **Reduce Motion** di System Settings menyala.

**Saat main game**, klik menembus notch dan lirik yang melayang, dan kursor yang lewat tidak membuka notch. Tahan ⌃⌥ untuk memakai keduanya dengan mouse. Game dikenali dari kategori aplikasinya atau dari folder Steam. Tombol yang ditahan dan kapan notch terkunci diatur di **Game & Layar Penuh > Saat main game**.

### Pengaturan

Bagiannya dikelompokkan di sidebar: **Umum**, **Notch** (Tampilan, Letak & Ukuran, Perilaku, Game & Layar Penuh), **Musik** (Pemutar, Lirik, Lirik Melayang), **Fitur lain** (HUD, Baterai, Rak File, Kalender, Cermin), dan **Tentang**. Bahasanya Indonesia atau Inggris, dipilih di **Umum**. Setiap perubahan langsung terlihat di notch. Pengaturan yang redup sedang tidak ada pengaruhnya, misalnya ukuran lirik di notch selama liriknya melayang.

Jendela pengaturan selalu berada di atas aplikasi lain, di semua space. Selama jendela itu terbuka, notch dan lirik yang melayang juga tetap terlihat di atas aplikasi layar penuh, dan bisa dipakai dengan mouse tanpa menahan ⌃⌥.

Di **Pemutar**, **Tampilkan pemutar** menyembunyikan sampul, visualizer, dan tombolnya, jadi hanya liriknya yang tampil. **Tema pemutar** memilih isi notch yang terbuka: **Lengkap**, **Hanya tombol**, atau **Mengapit lirik**, dengan sampul di kiri, tombol di kanan, dan lirik di antaranya.

Ukuran sampul dan pemutar yang lengkap diatur sendiri-sendiri di sebuah kisi. Seret sudut sampulnya, atau sudut judul dan tombolnya. Satu langkahnya 1 poin. Slider di bawahnya untuk angka yang tepat: **Ukuran sampul** 32 sampai 128, **Tinggi pemutar** 54 sampai 138, dan **Lebar pemutar** 430 sampai 578. Semakin kecil sampul dan pemutarnya, semakin tinggi letak liriknya. Selama kalender atau cermin tampil, pemutarnya setinggi keduanya.

Di **Tampilan**, **Latar notch** punya tiga tema: **Hitam**, **Tembus pandang**, dan **Hanya di belakang objek**. Di tema terakhir, latarnya hanya ada di belakang sampul, visualizer, dan tombol, sedangkan bagian tengah notch kosong. Tema itu cocok untuk game yang skornya berada di tengah atas layar. **Kepekatan latar** mengatur dua tema terakhir, dari 0% sampai 100%.

Di **Letak & Ukuran > Letak notch**, dua slider memindahkan notch ke mana saja di layar: **Dari kiri ke kanan** dan **Dari atas ke bawah**. Tempat biasanya 50% dan 0%, menempel di tengah atas layar. Di tempat lain notch melayang dengan keempat sudut membulat. Di dekat tepi layar, notch terbuka ke arah yang masih muat, misalnya ke atas bila berada di bawah. Notch tidak pernah menutupi Dock. Notch yang dipindahkan tidak lagi menutupi notch asli. Selama jendela pengaturan terbuka atau editor lirik dipakai, notch yang melayang berada di belakang jendela itu, dan muncul sebentar di depan setiap kali pengaturannya diubah.

Pilihan di **Lirik**:

- **Letak lirik**: di bawah notch, di sampingnya, atau di dalamnya. Di samping notch, baris yang sedang dinyanyikan ada di kiri dan baris berikutnya di kanan. Di dalam notch, liriknya menempel di tepi atas layar, di antara sampul dan visualizer. Di layar yang punya notch asli, pilihan terakhir ini tetap di bawah notch.
- **Baris berikutnya**: sampai 3 baris di bawah baris yang sedang dinyanyikan, diatur terpisah untuk notch tertutup dan terbuka.
- **Arah gulir**: dari bawah ke atas, atau dari kanan ke kiri dengan baris berikutnya di sebelah kanan.
- **Perkecil baris berikutnya**: mati sejak awal, jadi semua baris memakai ukuran font yang sama. Baris yang terlalu panjang tetap mengecil supaya muat saat bergulir ke atas, atau bergeser sendiri saat bergulir ke kiri.
- **Ukuran font** diatur terpisah untuk notch tertutup, notch terbuka, dan lirik melayang. Yang terakhir ada di bagian **Lirik Melayang**.
- **Jenis font** dan **Tebal huruf**: semua font yang terpasang, dengan font Mandarin di urutan atas. Pinyin dan artinya selalu memakai font bawaan sistem.
- **Warna** lirik, pinyin, dan artinya, dan **Garis tepi huruf** dengan warnanya sendiri. Tebal garisnya 0% sampai 15% dari ukuran font, dan 0% berarti tanpa garis. Garis tepi membuat lirik tetap terbaca di latar yang tembus pandang, misalnya di atas game.

### Izin

Setiap izin baru diminta saat fiturnya dipakai. Tanda tangan aplikasinya berubah di setiap versi, jadi macOS bisa menanyakannya lagi setelah pembaruan.

| Izin | Dipakai untuk |
| --- | --- |
| Automation | Membaca dan mengendalikan Spotify atau Apple Music, dan membaca nama tab YouTube di browser |
| Calendars, Reminders | Kalender di samping pemutar |
| Camera | Cermin |
| Accessibility | HUD, yang harus menangkap tombol volume dan kecerahan |

Jika terlanjur menolak, nyalakan lagi di **System Settings > Privacy & Security**.

### Arti lirik

Lirik diterjemahkan di Mac ini oleh fitur terjemahan bawaan macOS, tanpa mengirim lirik ke internet. Bahasa lagu dan bahasa artinya harus sudah diunduh di **System Settings > General > Language & Region > Translation Languages…**.

Lagu yang baru pertama kali diputar diterjemahkan sekitar 2 detik per baris, mulai dari baris yang sedang dinyanyikan. Hasilnya disimpan, jadi langsung tampil saat lagu itu diputar lagi.

## Sumber musik

Dipilih di **Pengaturan > Pemutar > Sumber musik**.

- **Spotify**, pilihan bawaan di macOS. Butuh aplikasi desktopnya. Di macOS, Spotify hanya bisa mengulang daftar lagu, tidak satu lagu.
- **Apple Music**. Tombol favoritnya hanya berfungsi di macOS.
- **YouTube di browser**. Hanya video dari tab YouTube yang tampil. Media dari halaman lain diabaikan.
- **Aplikasi YouTube Music** dari [th-ch](https://github.com/th-ch/youtube-music), dengan plugin API Server yang menyala di port 26538. Aplikasi itu meminta persetujuan saat pertama kali tersambung.
- **Aplikasi apa pun** yang sedang memutar sesuatu, pilihan bawaan di Windows. Di macOS, ini memakai fungsi yang tidak resmi, jadi bisa berhenti berfungsi setelah macOS diperbarui.

Untuk YouTube di browser, **Tab YouTube** menentukan tab mana yang diikuti:

- **Otomatis, yang berbunyi**: tetap di tab yang sedang berbunyi, walaupun tab lain ikut diputar.
- **Yang terakhir diputar**: pindah ke tab yang terakhir diputar.
- **Satu tab tertentu**, dari daftar tab YouTube yang sedang terbuka. Setelah tab itu ditutup, yang dipakai kembali yang otomatis.

Browser hanya melaporkan satu video, yaitu yang terakhir diputar. Bila video di tab lain diputar setelahnya, lagu di tab yang diikuti tetap tampil dan liriknya tetap berjalan. Tombolnya berwarna abu-abu sampai video itu diputar lagi.

Yang dibaca dari browser hanya nama tabnya, tidak pernah isi halamannya:

- Di Windows, semua tab terbaca di Chrome, Edge, Brave, dan Chromium. Di browser lain, misalnya Firefox dan Opera, hanya tab yang sedang tampil di setiap jendela.
- Di macOS, semua tab terbaca di Safari, Chrome, Edge, Brave, Vivaldi, Opera, dan Arc. Setiap browser meminta izin Automation saat pertama kali memutar sesuatu. Tab Firefox tidak terbaca, jadi semua media dari Firefox ikut tampil.

## Lagu dari video YouTube

Browser hanya memberi tahu judul video dan nama kanalnya. Notch Tail mencari nama lagu dan artis di dalam judul itu, misalnya dari `Hindia - Secukupnya (Official Music Video)` atau `周杰倫 Jay Chou【晴天 Sunny Day】`. Urutan artis dan lagunya boleh terbalik. Di macOS, pilih dulu sumber musik **YouTube di browser**.

- Judulnya dipecah menjadi nama-nama, dan keterangan seperti `Engsub + Vietsub`, `Pinyin`, atau `Official` dibuang. Dari `[Engsub + Vietsub] Let’s meet earlier in the next life || Kiếp sau hãy gặp nhau sớm (下辈子让我们早点相遇)` tersisa tiga nama. Videonya diterjemahkan, jadi nama aslinya, `下辈子让我们早点相遇`, dicari lebih dulu.
- Judul lagunya harus sama dengan salah satu nama itu. Judul Mandarin boleh beda sedikit atau ditulis dengan pinyin.
- Artisnya harus disebut di judul atau nama kanal. Bila tidak disebut, liriknya hanya tampil untuk judul yang khas di video yang jelas sebuah lagu. Karena itu vlog dan tutorial tidak mendapat lirik.
- Durasinya boleh berbeda 3 detik, atau 10 detik bila judul dan artisnya sama persis. Video klip dengan cerita pembuka sering lebih panjang, jadi liriknya tidak tampil. Versi audio atau video liriknya biasanya cocok.

## Lirik yang tidak cocok

Lirik dicari di LRCLIB, NetEase, QQ Music, dan Kugou. Yang dipakai hanya lirik sinkron dengan judul yang sama dan durasi yang selisihnya paling banyak 3 detik. Lagu yang liriknya telanjur salah bisa diperbaiki dengan dua cara:

- **Ambil Ulang Lirik** menghapus lirik yang tersimpan, lalu mencarinya lagi.
- **Edit Lirik…** membuka editor untuk memilih lirik lain atau mengeditnya sendiri.

### Editor lirik

Setiap perubahan langsung terlihat di notch, tetapi baru tersimpan setelah **Simpan** ditekan (Ctrl+S, atau ⌘S di macOS). Bila jendelanya ditutup tanpa menyimpan, notch kembali ke lirik yang tersimpan.

**Memilih lirik lain.** Cari dengan judul dan artis, lalu klik salah satu hasilnya. Baris **Di editor** di atas lirik menyebut lirik mana yang sedang dibuka, misalnya yang tersimpan atau hasil dari QQ Music, dan apakah sudah disimpan. Hasil yang dipakai bertanda **Sedang dibuka**. **Kembalikan** membuka lagi lirik yang tersimpan. Hasil bertanda **Tanpa waktu** hanya berisi teks.

**Menggeser waktu.** Ada dua tempat, supaya jelas yang mana yang bergeser:

- **Semua baris**, di atas lirik, menggeser seluruh liriknya.
- **Baris ini**, di bawah baris yang dipilih, hanya menggeser baris itu. Di sebelahnya, **Putar** memutar lagu dari waktu baris itu, dan **Tandai Waktu** (Ctrl+Enter, atau ⌘↩) memberinya waktu lagu saat ini, lalu pindah ke baris berikutnya.

**Mengedit teks.** Klik barisnya, lalu ketik. Pinyin lagu Mandarin tampil di bawah setiap baris dan langsung mengikuti. Enter memecah baris di kursor, dan Backspace di awal baris menyambungnya ke baris di atasnya. Ctrl+Z dan Ctrl+Y (⌘Z dan ⇧⌘Z) membatalkan dan mengulangi.

**Menempel lirik.** **Tempel** mengganti semuanya dengan isi papan klip, dan **Salin** menyalin semuanya. Bentuknya LRC: `[menit:detik.perseratus]teks` di setiap baris. Teks biasa juga bisa ditempel, lalu waktunya ditandai sambil mendengarkan lagunya. Baris yang belum punya waktu tetap tersimpan, tetapi tidak tampil di notch. Lirik kosong yang disimpan berarti lagunya tanpa lirik.

Daftarnya bergulir mengikuti lagu. Di jendela yang sempit, pencarian dan liriknya menjadi dua tab.

## Data

Letak file di macOS. Letaknya di Windows ada di bagian [Windows](#windows).

- Pengaturan: `~/Library/Application Support/notch-tail/settings.toml`. Isi yang tidak dikenal diabaikan.
- Isi rak: `~/Library/Application Support/notch-tail/shelf.toml`. Yang disimpan hanya letak filenya, bukan salinannya.
- Lirik dan artinya: `~/Library/Caches/notch-tail/`. Setiap lagu punya file `.lrc` untuk lirik, serta `.id.toml` atau `.en.toml` untuk artinya. Terjemahan yang kurang pas bisa diperbaiki di file itu, dan dipakai saat lagunya dimuat lagi. Hapus filenya untuk mengambil atau menerjemahkan ulang.
- Lirik diambil dari [LRCLIB](https://lrclib.net). Yang dikirim hanya judul, artis, album, dan durasi lagu.
- Jika tidak ada di LRCLIB, dan saat mencari lewat jendela **Edit Lirik**, lirik juga dicari di NetEase Cloud Music, QQ Music, dan Kugou. Yang dikirim hanya judul dan artis. API ketiganya tidak resmi, jadi sewaktu-waktu bisa berhenti berfungsi.
- Sampul diunduh dari alamat yang diberikan pemutar musiknya, dan tidak disimpan.
- Pinyin dihitung di komputer ini dari kamus di dalam aplikasi, tanpa internet.

## Build

Butuh Rust 1.100 atau lebih baru.

**Windows** juga butuh Visual Studio Build Tools dengan **Desktop development with C++**:

```sh
cargo build --release -p notch-tail-windows
```

Hasilnya `target/release/notch-tail.exe`. Installer dan zip portable-nya dibuat `apps/windows/package/bundle.sh` dari Git Bash, dengan Inno Setup 6 (`winget install JRSoftware.InnoSetup`).

**macOS** juga butuh Swift, yang sudah termasuk di Xcode maupun Command Line Tools (`xcode-select --install`):

```sh
apps/macos/package/bundle.sh
```

Hasilnya `target/Notch Tail.app`. Tutup dulu aplikasi yang masih berjalan lewat menu **Tutup Notch Tail** sebelum membuka hasil build yang baru. Dmg-nya dibuat `apps/macos/package/dmg.sh` dari aplikasi itu.

Build lokal tidak punya nomor release, jadi tidak pernah memperbarui dirinya.

Untuk menjalankan tes, ganti `windows` dengan `macos` bila di Mac:

```sh
cargo test -p notch-tail-core -p notch-tail-windows
cargo clippy -p notch-tail-core -p notch-tail-windows --all-targets -- -D warnings
```

Tes yang membutuhkan pemutar musik, internet, atau keadaan lain di komputer tidak ikut dijalankan. Jalankan dengan menambahkan `-- --ignored --nocapture`. Delapan di antaranya, `save_pictures`, `save_spots`, `save_shelf`, `save_mirror`, `save_popups`, `save_window`, `save_editor`, dan `save_overlay`, menyimpan gambar notch, popup, jendela pengaturan, editor lirik, dan lirik melayang di Windows tanpa menampilkannya di layar.

## Struktur kode

```text
crates/core/         dipakai semua platform: lagu, lirik, pinyin, auto-update, pengaturan, teks
apps/macos/          jendela, gambar, dan semua yang memakai API macOS
apps/windows/        jendela, gambar, dan semua yang memakai API Windows
.github/workflows/   tes, build, dan release
```

Folder di dalam `src/` memakai nama yang sama di ketiganya. Kode lirik di Windows ada di `apps/windows/src/features/lyrics/`, di macOS di `apps/macos/src/features/lyrics/`, dan yang dipakai keduanya di `crates/core/src/features/lyrics/`.

| Folder | Di `crates/core/src/` | Di `apps/<platform>/src/` |
| --- | --- | --- |
| `app/` | isi menu | pengendali, menu atau tray |
| `notch/` | hitungan ukuran dan letak | jendela notch, gerakan, dan isinya |
| `features/music/` | sinkronisasi lagu, YouTube Music, pilihan tab YouTube | pembaca lagu dan tab browser, sampul, tampilan pemutar |
| `features/lyrics/` | pencarian, LRC, pinyin, susunan baris, letak lirik melayang, cara kerja editor di `editor/` | tampilan lirik, jendela lirik melayang dan editornya |
| `features/update/` | mengecek, mengunduh, menukar versi | memasang dan membuka ulang |
| `features/hud/` | arti tombol media, pilihan ikon dan angka | mengubah volume dan kecerahan, tampilan HUD |
| `features/mirror` | kapan kameranya menyala dan mati | membaca gambar kamera, tampilan cermin |
| `features/shelf` | isi rak, yang dipilih, menu, letak isinya, pilihan ubah format, penulis ZIP dan PDF | seret dan lepas, gambar kecil, menjalankan aksinya |
| `settings/` | semua pengaturan, isi jendelanya di `page.rs`, dan kisi ukuran pemutar di `board.rs` | bawaan dan yang belum ada di platform itu, dan jendelanya di `window/` |
| `strings/` | teks Indonesia dan Inggris | |
| `components/` | lembar menu, pemilih warna, sakelar, tombol, batang gulir, title bar | jendela dan popup, tombol notch, slider, kotak teks, dan alat gambar untuk komponen `core` |
| `utils/` | palet warna, animasi, tipe gambar | alat bantu dengan API platform |

Ikon, manifest, dan skrip pembuat paket ada di `apps/<platform>/package/`. Baris pertama setiap file menjelaskan isinya.

**Batasnya.** `core` tidak memakai `cfg(target_os)`, `objc2`, atau `windows`. Yang berbeda antar platform masuk sebagai trait: `Platform` dan `Player` untuk membaca lagu, `Installer` untuk memasang pembaruan, serta `Ruler` dan `Painter` untuk mengukur dan menggambar komponen bersama.

**Alur kerjanya.** `features/music/sync.rs` di `core` berjalan di thread sendiri: membaca pemutar, lalu memuat sampul, lirik, dan artinya ke satu `State`. Setiap 50 milidetik pengendali di `app/mod.rs` membaca `State` itu bersama pengaturan, lalu meminta notch menyamakan tampilannya. Klik berjalan ke arah sebaliknya: tombol mengirim action ke pengendali, yang mengubah pengaturan atau mengirim perintah ke pemutar.

**Mulai dari mana:**

| Ingin | Buka |
| --- | --- |
| Menambah pengaturan | `settings/mod.rs` di `core` untuk nilainya, `settings/options.rs` untuk sakelar, pilihan, dan slidernya, lalu `settings/page.rs` untuk barisnya. Barisnya langsung tampil di semua platform. Bila belum ada fiturnya di satu platform, daftarkan di `PLATFORM` di `settings/mod.rs` aplikasi itu |
| Mengubah teks atau menambah bahasa | `crates/core/src/strings/`. Teks yang belum ada di salah satu bahasa membuat build gagal |
| Menambah baris menu | `crates/core/src/app/menu.rs`, lalu kerjakan pilihannya di `app/mod.rs` setiap aplikasi |
| Menambah sumber musik | Satu file di `features/music/sources/` |
| Menambah layanan lirik | Satu file di `crates/core/src/features/lyrics/search/`, lalu daftarkan di `mod.rs`-nya |
| Mengubah ukuran atau letak isi notch | `crates/core/src/notch/geometry/`, beserta tesnya di `tests.rs` |
| Mengubah tempat notch di layar | `crates/core/src/notch/geometry/spot.rs`, lalu `notch/displays.rs` di setiap platform |
| Mengubah tampilan baris lirik | `features/lyrics/layout.rs` di `core` untuk susunannya, `features/lyrics/view.rs` di setiap aplikasi untuk gambarnya |
| Mengubah editor lirik | `features/lyrics/editor/` di `core`: `sheet.rs` untuk barisnya, `mod.rs` untuk pencarian dan penyimpanannya, `page/` untuk tampilannya, dan `host.rs` untuk mouse serta keyboard-nya. Jendela dan kotak teksnya ada di `features/lyrics/editor.rs` setiap aplikasi |
| Menambah platform | Folder baru di `apps/` dengan nama folder yang sama seperti di atas |

**Menaruh kode baru.** Yang hanya dipakai satu fitur tinggal di folder fitur itu. Pindahkan ke `components/` atau `utils/` setelah dipakai lebih dari satu tempat. Keduanya tidak boleh memakai kode dari `features/`, `notch/`, atau `app/`.

**Mengirim perubahan.** Aturan commit, branch, dan release ada di [CONTRIBUTING.md](CONTRIBUTING.md).

## Referensi

- Now Playing dibaca lewat perl dengan kode sendiri. Tekniknya dijelaskan di [mediaremote-adapter](https://github.com/ungive/mediaremote-adapter).

## Lisensi

[GPL-3.0](LICENSE).
