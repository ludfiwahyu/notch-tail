//! Teks menu dan pengaturan dalam bahasa Indonesia dan Inggris.

mod english;
mod indonesian;

use crate::settings::Language;
use english::ENGLISH;
use indonesian::INDONESIAN;

pub struct Strings {
    // Status di bagian atas menu.
    pub nothing_playing: &'static str,
    pub not_permitted: &'static str,
    pub searching: &'static str,
    pub offline: &'static str,
    pub not_found: &'static str,
    pub lyrics_from: &'static str,
    pub edited_lyrics: &'static str,
    pub translating: &'static str,
    pub translation_not_installed: &'static str,
    pub translation_failed: &'static str,

    // Menu.
    pub closed_lyrics: &'static str,
    pub overlay: &'static str,
    /// Pilihan di menu selama liriknya melayang.
    pub move_overlay: &'static str,
    /// Melepas lirik dari notch, dan mengembalikannya.
    pub move_lyrics: [&'static str; 2],
    pub offset: &'static str,
    pub sooner: &'static str,
    pub later: &'static str,
    pub edit_lyrics: &'static str,
    pub refetch_lyrics: &'static str,
    pub settings: &'static str,
    pub open_at_login: &'static str,
    pub update: Update,
    pub close_app: &'static str,

    // Jendela pengaturan.
    pub settings_title: &'static str,
    pub text_color: &'static str,
    pub pinyin_color: &'static str,
    pub meaning_color: &'static str,
    pub outline_color: &'static str,
    pub next_lines: &'static str,
    /// Pilihan 0 sampai 3 baris.
    pub next_lines_choices: [&'static str; 4],
    pub next_lines_hint: &'static str,
    pub meaning: &'static str,
    /// Urutannya sama dengan `Meaning::ALL`.
    pub meaning_choices: [&'static str; 3],
    pub language: &'static str,

    // Tombol di notch, dibacakan oleh VoiceOver.
    pub play: &'static str,
    pub pause: &'static str,
    /// Mati lalu menyala.
    pub shuffle: [&'static str; 2],
    pub repeat: [&'static str; 2],
    /// Slider posisi lagu.
    pub position: &'static str,

    /// Tampil di notch saat izin Automation ditolak.
    pub permission_hint: &'static str,

    /// Pemutar dan rak file.
    pub tabs: [&'static str; 2],
    pub open_player: &'static str,
    /// Urutannya sama dengan `Control::ALL`.
    pub controls: [&'static str; 10],

    // Baterai. Pasangan selalu mati lalu menyala.
    pub battery: &'static str,
    pub plugged: [&'static str; 2],
    pub low_power: [&'static str; 2],
    pub charging: &'static str,
    pub not_charging: &'static str,
    pub fully_charged: &'static str,
    pub on_battery: &'static str,
    pub until_full: &'static str,
    pub battery_settings: &'static str,

    // Bagian-bagian jendela pengaturan.
    pub lyrics: &'static str,
    pub player: &'static str,
    pub general: &'static str,
    /// Tombol pemutar ke-1 sampai ke-5.
    pub slot: &'static str,
    /// Urutannya sama dengan `Toggle::ALL`.
    pub toggles: [&'static str; 50],

    // Rak file.
    pub drop_here: &'static str,
    pub share_files: &'static str,
    /// Buka, buka dengan, tampilkan di Finder, pratinjau, bagikan, gambar, hapus latar, ubah format,
    /// buat PDF, kompres, ganti nama, salin, salin path, hapus.
    pub shelf_menu: [&'static str; 14],
    /// Pengganti "tampilkan di Finder" di Windows.
    pub show_in_explorer: &'static str,
    pub default_app: &'static str,
    pub no_apps: &'static str,
    pub other_app: &'static str,
    pub always_open_with: &'static str,
    pub share_service: &'static str,
    pub share_menu: &'static str,
    /// Gagal menghapus latar, mengubah format, membuat PDF, mengganti nama, dan mengompres.
    pub shelf_failures: [&'static str; 5],

    // Editor lirik.
    pub editor_title: &'static str,
    /// Nama kolom pencarian di jendela yang sempit.
    pub find_lyrics: &'static str,
    pub song_title: &'static str,
    pub artist: &'static str,
    pub search: &'static str,
    /// Didahului jumlahnya.
    pub results: &'static str,
    pub no_results: &'static str,
    /// Didahului nama layanannya.
    pub unreachable: &'static str,
    /// Untuk hasil yang liriknya tidak sinkron.
    pub no_times: &'static str,
    /// Untuk hasil yang ternyata tidak punya lirik.
    pub no_lyrics: &'static str,
    /// Selama lirik hasil yang dipilih diambil, lalu akibatnya.
    pub fetching: &'static str,
    pub no_lyrics_here: &'static str,
    pub fetch_failed: &'static str,
    pub same_lyrics: &'static str,
    pub save_to_keep: &'static str,
    /// Untuk hasil yang liriknya ada di editor.
    pub opened: &'static str,
    /// Lirik mana yang ada di editor. Tiga yang berakhir dengan "dari" diikuti nama layanannya.
    pub in_editor: &'static str,
    pub fetching_from: &'static str,
    pub result_from: &'static str,
    pub saved_from: &'static str,
    pub saved_edit: &'static str,
    pub saved_lyrics: &'static str,
    pub pasted_lyrics: &'static str,
    /// Yang ditulis untuk lagu yang belum punya lirik.
    pub new_lyrics: &'static str,
    pub no_lyrics_yet: &'static str,
    /// Keterangan di belakangnya.
    pub not_saved: &'static str,
    pub changed: &'static str,
    /// Yang waktunya digeser tombol di sampingnya.
    pub all_lines: &'static str,
    pub this_line: &'static str,
    /// Satuan detik, dan tanda desimalnya.
    pub seconds: &'static str,
    pub decimal: &'static str,
    pub play_line: &'static str,
    pub stamp_line: &'static str,
    pub line_without_time: &'static str,
    /// Baris yang tidak ada teksnya.
    pub gap: &'static str,
    /// Tombol yang muncul saat baris yang sedang dinyanyikan tidak terlihat.
    pub current_line: &'static str,
    pub empty_editor: &'static str,
    pub write_lyrics: &'static str,
    pub revert: &'static str,
    pub paste: &'static str,
    pub nothing_to_paste: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub fetch_again: &'static str,
    pub save: &'static str,
    pub do_not_save: &'static str,
    pub unsaved: &'static str,
    /// Didahului jumlahnya, sama seperti `untimed`.
    pub lines: &'static str,
    pub untimed: &'static str,
    pub saved: &'static str,
    pub saved_empty: &'static str,
    pub saved_untimed: &'static str,
    pub save_failed: &'static str,
    pub other_song: &'static str,
    /// Peringatan sebelum lirik hasil edit dibuang.
    pub refetch_title: &'static str,
    pub refetch_warning: &'static str,

    // Dialog ubah format gambar.
    pub convert_title: &'static str,
    pub convert: &'static str,
    pub cancel: &'static str,
    pub format: &'static str,
    pub image_size: &'static str,
    /// Ukuran asli, tiga ukuran tetap, dan ukuran sendiri.
    pub image_sizes: [&'static str; 5],
    pub keep_metadata: &'static str,
    pub quality: &'static str,

    // Kalender. `locale` untuk nama hari dan bulan.
    pub locale: &'static str,
    pub calendar: &'static str,
    pub calendars: &'static str,
    pub reminder_lists: &'static str,
    /// Hari ini, dan hari lain.
    pub no_events: [&'static str; 2],
    pub free_time: &'static str,
    pub all_day: &'static str,
    /// Menandai pengingat selesai, dan membatalkannya.
    pub complete: [&'static str; 2],
    pub calendar_denied: &'static str,
    pub reminders_denied: &'static str,
    pub open_system_settings: &'static str,

    // Cermin.
    pub mirror: &'static str,
    pub camera_denied: &'static str,

    // Bagian-bagian lain di jendela pengaturan.
    pub behavior: &'static str,
    pub appearance: &'static str,
    /// Layar, letak, dan ukuran notch-nya.
    pub placement: &'static str,
    pub games: &'static str,
    pub about: &'static str,
    pub login: &'static str,
    pub display: &'static str,
    /// Pilihan layar tempat notch tampil.
    pub shown_on: &'static str,
    /// Pilihan layar pertama.
    pub automatic: &'static str,
    /// Urutannya sama dengan `Choice::ALL`.
    pub choices: [&'static str; 14],
    pub height_choices: [&'static str; 3],
    pub fullscreen_choices: [&'static str; 3],
    pub slider_choices: [&'static str; 3],
    pub peek_choices: [&'static str; 2],
    /// Urutannya sama dengan `LyricPlace::ALL`.
    pub place_choices: [&'static str; 3],
    /// Lirik di dalam notch tidak bisa tampil di balik notch asli.
    pub inside_hint: &'static str,
    pub spot_hint: &'static str,
    /// Urutannya sama dengan `PlayerStyle::ALL`.
    pub player_choices: [&'static str; 3],
    pub player_hint: &'static str,
    /// Urutannya sama dengan `Roll::ALL`.
    pub roll_choices: [&'static str; 2],
    /// Urutannya sama dengan `Weight::ALL`.
    pub weight_choices: [&'static str; 3],
    /// Urutannya sama dengan `Backdrop::ALL`.
    pub backdrop_choices: [&'static str; 3],
    /// Urutannya sama dengan `Lock::ALL`.
    pub lock_choices: [&'static str; 4],
    /// Tombol yang ditahan untuk meraih notch yang terkunci.
    pub unlock: &'static str,
    pub unlock_hint: &'static str,
    /// Cara melepas lirik dari notch.
    pub overlay_hint: &'static str,
    /// Urutannya sama dengan `Source::ALL`.
    pub sources: [&'static str; 5],
    /// Untuk aplikasi YouTube Music.
    pub youtube_hint: &'static str,
    /// Pilihan tab di browser.
    pub youtube_tab: &'static str,
    /// `YoutubeTab::Playing` dan `YoutubeTab::Latest`.
    pub youtube_tab_choices: [&'static str; 2],
    pub open_tabs: &'static str,
    /// Nama tab yang tidak sedang membuka video.
    pub youtube_home: &'static str,
    pub youtube_tab_hint: &'static str,
    pub option_choices: [&'static str; 3],
    /// Urutannya sama dengan `Number::ALL`.
    pub numbers: [&'static str; 16],
    /// Nama kisi tempat ukuran sampul dan pemutar diubah.
    pub sizes: &'static str,
    pub accent: &'static str,
    pub accent_choices: [&'static str; 2],
    pub accent_color: &'static str,
    /// Urutannya sama dengan `ShortcutAction::ALL`.
    pub shortcuts: [&'static str; 2],
    /// Pintasan yang kosong, dan yang sedang direkam.
    pub no_shortcut: &'static str,
    pub press_keys: &'static str,
    pub version: &'static str,
    pub app_name: &'static str,
    pub created_by: &'static str,
    pub license: &'static str,
    pub groups: Groups,
    pub fonts: Fonts,

    // HUD. Urutannya sama dengan `levels::Kind`.
    pub levels: [&'static str; 3],
    pub muted: &'static str,
    pub accessibility_denied: &'static str,

    /// Lagu bukan favorit, dan favorit.
    pub favorite: [&'static str; 2],
}

/// Auto-update, di menu dan di jendela pengaturan.
pub struct Update {
    pub automatic: &'static str,
    pub check: &'static str,
    pub checking: &'static str,
    pub up_to_date: &'static str,
    /// Diikuti nomor versinya.
    pub downloading: &'static str,
    /// Didahului nomor versinya.
    pub ready: &'static str,
    pub restart: &'static str,
    /// Diikuti penyebabnya.
    pub failed: &'static str,
}

/// Judul kelompok di jendela pengaturan. Kelompok lain memakai judul yang sudah ada di `Strings`.
pub struct Groups {
    // Di sidebar.
    pub app: &'static str,
    pub music: &'static str,
    pub features: &'static str,

    // Di menu.
    pub shown: &'static str,

    // Di dalam setiap bagian.
    pub theme: &'static str,
    pub open_notch: &'static str,
    pub closed_notch: &'static str,
    /// Letak notch di layar.
    pub spot: &'static str,
    pub closed_size: &'static str,
    pub hiding: &'static str,
    pub opening: &'static str,
    pub locking: &'static str,
    pub scrolling: &'static str,
    pub shortcuts: &'static str,
    pub colors: &'static str,
    pub outline: &'static str,
    pub source: &'static str,
    pub buttons: &'static str,
    pub letters: &'static str,
    pub lines: &'static str,
    pub words: &'static str,
    pub files: &'static str,
}

/// Pilihan jenis font lirik.
pub struct Fonts {
    pub title: &'static str,
    pub default: &'static str,
    /// Judul di daftar font.
    pub chinese: &'static str,
    pub other: &'static str,
    pub hint: &'static str,
}

/// Pembuat aplikasi ini.
pub const AUTHOR_URL: &str = "https://github.com/ludfiwahyu";

/// Nama bahasa selalu ditulis dalam bahasanya sendiri. Urutannya sama dengan `Language::ALL`.
pub const LANGUAGE_NAMES: [&str; 2] = ["Bahasa Indonesia", "English"];

impl Language {
    pub fn strings(self) -> &'static Strings {
        match self {
            Self::Indonesian => &INDONESIAN,
            Self::English => &ENGLISH,
        }
    }
}
