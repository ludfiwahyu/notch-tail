//! Semua pengaturan, di satu file TOML yang susunannya sama di setiap platform. Yang belum ada di
//! sebuah platform tetap tersimpan, tetapi tidak tampil di jendela pengaturannya.
//!
//! `options.rs` berisi daftar pengaturan yang bisa diubah, `page.rs` isi jendela pengaturannya, dan
//! `board.rs` kisi tempat ukuran sampul dan pemutar diubah di jendela itu.

pub mod board;
pub mod folders;
mod options;
pub mod page;

pub use options::*;

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::notch::geometry::{Size, Sizes};

pub const MAX_NEXT_LINES: usize = 3;
/// Tempat biasa notch, menempel di tengah atas layar. Satuannya seperti `Settings::notch_x` dan
/// `Settings::notch_y`.
const USUAL_SPOT: (f64, f64) = (50.0, 0.0);

/// Nilai terkecil, terbesar, dan kelipatan sebuah pengaturan.
pub type Range = (f64, f64, f64);
pub const FONT_SIZES: Range = (16.0, 32.0, 1.0);
pub const CLOSED_FONT_SIZES: Range = (12.0, 24.0, 1.0);
/// Sisi sampul, lalu tinggi dan lebar pemutar di notch yang terbuka.
pub const COVER_SIZES: Range = (32.0, 128.0, 1.0);
pub const PLAYER_HEIGHTS: Range = (54.0, 138.0, 1.0);
pub const PLAYER_WIDTHS: Range = (430.0, 578.0, 1.0);
pub const HOVER_DELAYS: Range = (0.0, 1.0, 0.1);
pub const PAUSE_DELAYS: Range = (0.0, 10.0, 1.0);
pub const OUTLINE_WIDTHS: Range = (0.0, 15.0, 1.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// Versi baru dipasang sendiri.
    pub auto_update: bool,
    /// Lirik juga tampil di notch yang tertutup.
    pub closed_lyrics: bool,
    pub closed_place: LyricPlace,
    /// Baris berikutnya yang ikut tampil di bawah notch yang tertutup. Di samping notch selalu satu.
    pub closed_next_lines: usize,
    pub closed_font_size: f64,
    /// Nama font lirik. `None` berarti font bawaan sistem.
    pub font: Option<String>,
    pub weight: Weight,
    pub pinyin: bool,
    pub meaning: Meaning,
    pub roll: Roll,
    /// Baris berikutnya yang ikut tampil di notch yang terbuka dan di lirik yang melayang.
    pub next_lines: usize,
    /// Baris berikutnya lebih kecil daripada baris yang sedang dinyanyikan, dan membesar saat
    /// bergulir.
    pub smaller_next: bool,
    pub text_color: Color,
    pub pinyin_color: Color,
    pub meaning_color: Color,
    /// Tebal garis di sekeliling huruf lirik, dalam persen dari ukuran font-nya supaya sama di semua
    /// tempat. 0 berarti tanpa garis.
    pub outline_width: f64,
    pub outline_color: Color,
    /// Ukuran font lirik saat notch terbuka.
    pub font_size: f64,
    /// Positif membuat lirik muncul lebih cepat, sama seperti tag `[offset:]` di LRC.
    pub offset_ms: i64,
    /// Mati berarti hanya liriknya yang tampil, juga di notch yang tertutup.
    pub player: bool,
    pub player_style: PlayerStyle,
    /// Tombol pemutar, dari kiri ke kanan.
    pub controls: [Control; 5],
    /// Sisi sampul di notch yang terbuka.
    pub cover_size: f64,
    /// Tinggi judul sampai tombol di samping sampul. Semakin kecil keduanya, semakin tinggi letak
    /// liriknya.
    pub player_height: f64,
    /// Lebar pemutar bersama sampulnya.
    pub player_width: f64,
    /// Cahaya sewarna sampul di belakangnya.
    pub glow: bool,
    /// Artis dan waktu sewarna sampul.
    pub tint: bool,
    pub open_on_hover: bool,
    /// Detik kursor harus diam di atas notch sebelum terbuka.
    pub hover_delay: f64,
    pub backdrop: Backdrop,
    /// Kepekatan latar yang tidak hitam penuh, dalam persen.
    pub backdrop_opacity: f64,
    pub shadow: bool,
    /// Sudut notch yang terbuka lebih besar daripada yang tertutup.
    pub big_corners: bool,
    /// Visualizer sewarna sampul.
    pub colored_bars: bool,
    pub slider_color: SliderColor,
    /// `None` berarti warna aksen sistem.
    pub accent: Option<Color>,
    /// Sampul dan visualizer di samping notch yang tertutup.
    pub closed_song: bool,
    /// Detik sebelum keduanya hilang setelah lagu dijeda.
    pub pause_delay: f64,
    /// Lirik dilepas dari notch dan melayang di layar.
    pub overlay: bool,
    pub overlay_font_size: f64,
    /// Kepekatan latar lirik yang melayang, dalam persen.
    pub overlay_backdrop: f64,
    /// Titik tengah atas lirik yang melayang, dalam koordinat layar platformnya.
    pub overlay_position: Option<[f64; 2]>,
    /// Lirik yang melayang bisa diklik dan digeser. Selain itu, klik tembus ke aplikasi di belakangnya.
    pub overlay_clickable: bool,
    pub battery: bool,
    pub battery_percentage: bool,
    /// Keterangan di samping notch saat pengisi daya dipasang atau dilepas.
    pub power_notices: bool,
    pub shelf: bool,
    /// Rak langsung tampil saat notch dibuka, selama ada isinya.
    pub open_shelf: bool,
    /// File yang dibawa dari rak selalu disalin, tidak pernah dipindah.
    pub copy_on_drag: bool,
    pub remove_after_drag: bool,
    /// Nama layanan berbagi di samping rak. Kosong berarti menu Bagikan milik sistem.
    pub share_service: String,
    /// Kalender dan pengingat di samping pemutar.
    pub calendar: bool,
    pub hide_completed: bool,
    pub hide_all_day: bool,
    /// Judul acara ditulis lengkap, berapa pun barisnya.
    pub full_titles: bool,
    /// Langsung menggulir ke acara yang sedang atau akan berlangsung.
    pub scroll_to_next: bool,
    /// ID kalender dan daftar pengingat yang tidak ditampilkan.
    pub hidden_calendars: Vec<String>,
    /// Tombol cermin di atas notch yang terbuka.
    pub mirror: bool,
    pub round_mirror: bool,
    pub menu_icon: bool,
    /// Satu notch di setiap layar.
    pub all_displays: bool,
    /// ID layar pilihan: UUID di macOS, dan nama seperti `\\.\DISPLAY2` di Windows. `None` berarti
    /// layar yang punya notch, atau layar utama.
    pub display: Option<String>,
    /// Pindah ke layar lain selama layar pilihan tidak terpasang.
    pub switch_display: bool,
    /// Letak notch di layar, dari 0 sampai 100: dari kiri ke kanan, dan dari atas ke bawah. Notch
    /// melayang bila tidak menempel di tepi atas.
    pub notch_x: f64,
    pub notch_y: f64,
    /// Tinggi notch yang tertutup di layar dengan notch asli, dan di layar lain.
    pub notch_height: Height,
    pub custom_height: f64,
    pub plain_height: Height,
    pub custom_plain_height: f64,
    pub haptics: bool,
    /// Notch dibuka lagi di tab yang terakhir.
    pub remember_tab: bool,
    /// Menggulir ke bawah membuka notch.
    pub gestures: bool,
    /// Menggulir ke atas menutupnya.
    pub close_gesture: bool,
    /// Jarak gulir sampai notch membuka atau menutup, dalam poin.
    pub gesture_distance: f64,
    pub hide_in_recordings: bool,
    pub lock_screen: bool,
    pub fullscreen: Fullscreen,
    /// Kapan mouse tidak bisa meraih notch dan lirik yang melayang.
    pub lock: Lock,
    /// Selama semuanya ditahan, mouse bisa meraihnya walaupun terkunci.
    pub unlock: Chord,
    /// Urutannya sama dengan `ShortcutAction::ALL`.
    pub shortcuts: Vec<Shortcut>,
    /// Tab tampil walaupun rak kosong.
    pub always_tabs: bool,
    pub gear: bool,
    /// Wajah kecil di samping notch selama tidak ada lagu.
    pub face: bool,
    /// Judul lagu tampil sebentar saat lagu berganti.
    pub peek: bool,
    pub peek_style: PeekStyle,
    pub source: Source,
    /// Tab yang diikuti bila sumbernya YouTube di browser.
    pub youtube_tab: YoutubeTab,
    /// Pengganti HUD volume dan kecerahan milik sistem.
    pub hud: bool,
    pub hud_style: PeekStyle,
    pub hud_gradient: bool,
    pub hud_glow: bool,
    pub hud_accent: bool,
    pub hud_percentage: bool,
    pub hud_open: bool,
    pub hud_open_percentage: bool,
    pub option_key: OptionKey,
    /// Notch membuka saat file dibawa ke sekitarnya, bukan hanya ke atasnya.
    pub wide_drop: bool,
    /// Gambar petir atau colokan di baterai.
    pub power_icons: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    Empty,
    Shuffle,
    Previous,
    PlayPause,
    Next,
    Repeat,
    Volume,
    /// Mundur 15 detik.
    Back,
    /// Maju 15 detik.
    Forward,
    /// Hanya didukung Apple Music.
    Favorite,
}

/// Asal tinggi notch yang tertutup.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Height {
    Notch,
    MenuBar,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SliderColor {
    White,
    Artwork,
    Accent,
}

/// Letak keterangan sesaat di notch yang tertutup.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeekStyle {
    Below,
    Beside,
}

/// Letak lirik di notch yang tertutup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricPlace {
    #[default]
    Below,
    /// Baris yang sedang dinyanyikan di kiri notch, dan baris berikutnya di kanannya.
    Beside,
    /// Menempel di tepi atas layar, diapit sampul dan visualizer. Notch asli menutupi tempat ini.
    Inside,
}

/// Tampilan pemutar di notch yang terbuka.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerStyle {
    /// Sampul, judul, slider posisi, dan tombol.
    #[default]
    Full,
    /// Hanya deretan tombolnya.
    Buttons,
    /// Sampul di kiri dan tombol di kanan, dengan lirik di antaranya.
    Around,
}

/// Tema latar notch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    #[default]
    Black,
    /// Seluruh latarnya tembus pandang.
    Clear,
    /// Hanya gelap di belakang setiap objek, misalnya sampul dan visualizer. Di antaranya kosong.
    Objects,
}

/// Arah baris lirik bergulir.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Roll {
    /// Baris berikutnya ada di bawah dan naik.
    Up,
    /// Baris berikutnya ada di kanan dan bergeser ke kiri.
    Left,
}

/// Asal lagu. Setiap platform menentukan mana yang tersedia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Spotify,
    AppleMusic,
    /// Video YouTube di browser.
    Youtube,
    /// Aplikasi YouTube Music.
    YoutubeMusic,
    /// Aplikasi mana pun yang sedang memutar sesuatu.
    NowPlaying,
}

/// Tab YouTube yang diikuti di browser.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YoutubeTab {
    /// Tab yang sedang berbunyi, sampai berhenti.
    #[default]
    Playing,
    /// Tab yang terakhir diputar.
    Latest,
    /// Tab dengan ID ini, selama masih terbuka.
    One(String),
}

/// Bahasa menu dan pengaturan.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "id")]
    Indonesian,
    #[serde(rename = "en")]
    English,
}

/// Bahasa arti lirik.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Meaning {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "id")]
    Indonesian,
    #[serde(rename = "en")]
    English,
}

/// Merah, hijau, biru. Ditulis sebagai "#RRGGBB".
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub u8, pub u8, pub u8);

/// Tebal huruf lirik.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Light,
    /// Huruf Mandarin yang tebal goresannya saling menempel di layar biasa.
    #[default]
    Regular,
    Bold,
}

/// Huruf untuk menulis lirik.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typeface {
    /// `None` berarti font bawaan sistem.
    pub family: Option<String>,
    pub weight: Weight,
}

/// Kapan notch yang tertutup menyembunyikan isinya di layar penuh.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fullscreen {
    Always,
    /// Hanya bila yang memenuhi layar adalah aplikasi pemutarnya.
    Player,
    Never,
}

/// Kapan klik selalu tembus ke aplikasi di belakang notch dan lirik yang melayang.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lock {
    Never,
    /// Selama sebuah permainan dimainkan, juga di dalam jendela.
    #[default]
    Games,
    /// Selama sebuah permainan atau aplikasi layar penuh dipakai.
    Fullscreen,
    Always,
}

/// Aplikasi yang sedang dipakai di sebuah layar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Front {
    /// Memenuhi seluruh layarnya.
    pub covers: bool,
    pub game: bool,
}

/// Tombol-tombol yang ditahan bersamaan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chord {
    /// Kode tombol milik sistemnya. Kosong berarti tidak ada.
    pub keys: Vec<u16>,
    /// Nama tombol-tombolnya, untuk ditampilkan.
    pub name: String,
}

/// Yang terjadi saat tombol volume atau kecerahan ditekan bersama Option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKey {
    #[default]
    OpenSettings,
    ShowHud,
    Nothing,
}

/// Kombinasi tombol yang berlaku di semua aplikasi.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    /// Kode tombol milik sistemnya. `None` berarti pintasannya dimatikan.
    pub key: Option<u16>,
    /// Tombol Windows di Windows.
    pub command: bool,
    pub shift: bool,
    /// Alt di Windows.
    pub option: bool,
    pub control: bool,
    /// Nama tombolnya, untuk ditampilkan.
    pub name: String,
}

/// Yang dijalankan oleh pintasan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShortcutAction {
    Peek,
    Open,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::Indonesian,
            auto_update: true,
            closed_lyrics: true,
            closed_place: LyricPlace::default(),
            closed_next_lines: 1,
            closed_font_size: 16.0,
            font: None,
            weight: Weight::default(),
            pinyin: true,
            meaning: Meaning::Indonesian,
            roll: Roll::Up,
            next_lines: 1,
            smaller_next: false,
            text_color: Color(255, 255, 255),
            pinyin_color: Color(255, 255, 255),
            meaning_color: Color(255, 224, 138),
            outline_width: 0.0,
            // Terlihat di notch yang hitam, dan tetap membuat huruf putih terbaca di latar yang terang.
            outline_color: Color(37, 84, 217),
            font_size: 22.0,
            offset_ms: 0,
            player: true,
            player_style: PlayerStyle::default(),
            controls: [
                Control::Shuffle,
                Control::Previous,
                Control::PlayPause,
                Control::Next,
                Control::Repeat,
            ],
            cover_size: 66.0,
            player_height: 76.0,
            player_width: PLAYER_WIDTHS.1,
            glow: true,
            tint: true,
            open_on_hover: true,
            hover_delay: 0.3,
            backdrop: Backdrop::Black,
            backdrop_opacity: 50.0,
            shadow: true,
            big_corners: true,
            colored_bars: true,
            slider_color: SliderColor::White,
            accent: None,
            closed_song: true,
            pause_delay: 3.0,
            overlay: false,
            overlay_font_size: 28.0,
            overlay_backdrop: 70.0,
            overlay_position: None,
            overlay_clickable: false,
            battery: true,
            battery_percentage: true,
            power_notices: true,
            shelf: true,
            open_shelf: true,
            copy_on_drag: false,
            remove_after_drag: false,
            share_service: "AirDrop".into(),
            calendar: false,
            hide_completed: true,
            hide_all_day: false,
            full_titles: false,
            scroll_to_next: true,
            hidden_calendars: Vec::new(),
            mirror: false,
            round_mirror: false,
            menu_icon: true,
            all_displays: false,
            display: None,
            switch_display: true,
            notch_x: USUAL_SPOT.0,
            notch_y: USUAL_SPOT.1,
            notch_height: Height::Notch,
            custom_height: 32.0,
            plain_height: Height::MenuBar,
            custom_plain_height: 32.0,
            haptics: true,
            remember_tab: false,
            gestures: true,
            close_gesture: true,
            gesture_distance: 200.0,
            hide_in_recordings: false,
            lock_screen: false,
            fullscreen: Fullscreen::Player,
            lock: Lock::default(),
            unlock: Chord::default(),
            shortcuts: vec![Shortcut::default(); ShortcutAction::ALL.len()],
            always_tabs: true,
            gear: true,
            face: false,
            peek: false,
            peek_style: PeekStyle::Below,
            source: Source::Spotify,
            youtube_tab: YoutubeTab::default(),
            hud: false,
            hud_style: PeekStyle::Below,
            hud_gradient: false,
            hud_glow: false,
            hud_accent: false,
            hud_percentage: false,
            hud_open: true,
            hud_open_percentage: true,
            option_key: OptionKey::OpenSettings,
            wide_drop: true,
            power_icons: true,
        }
    }
}

impl Settings {
    /// Pengaturan di file itu. Yang tidak ada di sana, atau semuanya bila filenya tidak valid, sama
    /// dengan `defaults`.
    pub fn load(path: &Path, defaults: &Self) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return defaults.clone();
        };
        let mut settings = merge(&text, defaults).unwrap_or_else(|error| {
            eprintln!("{} tidak valid, memakai bawaan: {error}", path.display());
            defaults.clone()
        });
        settings.clamp();
        settings
    }

    pub fn save(&self, path: &Path) {
        let text = toml::to_string(self).expect("semua field bisa ditulis sebagai TOML");
        let dir = path.parent().expect("path file selalu punya folder");
        if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(path, text)) {
            eprintln!("gagal menyimpan {}: {error}", path.display());
        }
    }

    /// Nilai yang diedit langsung di file harus tetap muat di jendela notch.
    pub fn clamp(&mut self) {
        for lines in [&mut self.next_lines, &mut self.closed_next_lines] {
            *lines = (*lines).min(MAX_NEXT_LINES);
        }
        for number in Number::ALL {
            let (min, max, _) = number.range();
            let value = number.of(self);
            *value = value.clamp(min, max);
        }
        let actions = ShortcutAction::ALL.len();
        self.shortcuts.resize(actions, Shortcut::default());
    }

    /// Tampilan dan ukuran pemutar di notch yang terbuka.
    pub fn sizes(&self) -> Sizes {
        self.full_sizes().with_style(self.shown_player())
    }

    /// Ukuran sampul dan pemutar yang dipilih, di tampilan yang lengkap.
    pub fn full_sizes(&self) -> Sizes {
        let player = Size::new(self.player_width, self.player_height);
        Sizes::new(self.cover_size, player)
    }

    /// Tampilan pemutarnya, atau `None` bila disembunyikan.
    fn shown_player(&self) -> Option<PlayerStyle> {
        let style = match self.player_style {
            // Lirik yang melayang tidak bisa diapit.
            PlayerStyle::Around if self.overlay => PlayerStyle::Full,
            style => style,
        };
        self.player.then_some(style)
    }

    /// Sampulnya tampil di notch yang terbuka.
    pub fn shows_cover(&self) -> bool {
        !matches!(self.shown_player(), None | Some(PlayerStyle::Buttons))
    }

    /// Judul, artis, dan slider posisinya tampil di notch yang terbuka.
    pub fn shows_titles(&self) -> bool {
        self.shown_player() == Some(PlayerStyle::Full)
    }

    /// Sampul dan visualizer tampil di notch yang tertutup.
    pub fn shows_closed_song(&self) -> bool {
        self.player && self.closed_song
    }

    /// Letak notch di layar, dari kiri ke kanan dan dari atas ke bawah.
    pub fn spot(&self) -> (f64, f64) {
        (self.notch_x, self.notch_y)
    }

    /// Notch tidak di tempat biasanya, jadi tidak menutupi notch asli.
    pub fn is_notch_moved(&self) -> bool {
        self.spot() != USUAL_SPOT
    }

    /// Kepekatan latar notch, dari 0 sampai 1.
    pub fn darkness(&self) -> f64 {
        match self.backdrop {
            Backdrop::Black => 1.0,
            Backdrop::Clear | Backdrop::Objects => self.backdrop_opacity / 100.0,
        }
    }

    /// Mouse tidak bisa meraih notch dan lirik yang melayang selama `front` dipakai. `unlocked`
    /// berarti semua tombol di `unlock` sedang ditahan.
    pub fn is_locked(&self, front: Front, unlocked: bool) -> bool {
        let locks = match self.lock {
            Lock::Never => false,
            Lock::Games => front.game,
            Lock::Fullscreen => front.game || front.covers,
            Lock::Always => true,
        };
        locks && !unlocked
    }

    /// Lirik yang melayang bisa diklik dan digeser. Arti parameternya sama seperti di `is_locked`.
    pub fn reaches_overlay(&self, front: Front, unlocked: bool) -> bool {
        unlocked || self.overlay_clickable && !self.is_locked(front, unlocked)
    }

    /// Lirik tampil di notch yang tertutup.
    pub fn shows_closed_lyrics(&self) -> bool {
        self.closed_lyrics && !self.overlay
    }

    /// Huruf untuk lirik, dan huruf untuk pinyin-nya. Banyak font Mandarin menulis nada pinyin selebar
    /// satu huruf Han, jadi pinyin selalu memakai font bawaan sistem.
    pub fn typefaces(&self) -> [Typeface; 2] {
        [self.font.clone(), None].map(|family| Typeface {
            family,
            weight: self.weight,
        })
    }
}

/// Isi file di atas pengaturan bawaannya.
fn merge(text: &str, defaults: &Settings) -> Result<Settings, toml::de::Error> {
    let mut file: Table = text.parse()?;
    // Dulu baris berikutnya di notch yang tertutup hanya bisa dinyalakan atau dimatikan.
    if let Some(Value::Boolean(on)) = file.remove("closed_next") {
        let lines = file.entry("closed_next_lines");
        lines.or_insert(Value::Integer(on.into()));
    }
    let mut table = Table::try_from(defaults).expect("semua field bisa ditulis sebagai TOML");
    table.extend(file);
    table.try_into()
}

impl Control {
    pub const ALL: [Self; 10] = [
        Self::Empty,
        Self::Shuffle,
        Self::Previous,
        Self::PlayPause,
        Self::Next,
        Self::Repeat,
        Self::Volume,
        Self::Back,
        Self::Forward,
        Self::Favorite,
    ];
}

impl Height {
    pub const ALL: [Self; 3] = [Self::Notch, Self::MenuBar, Self::Custom];
}

impl SliderColor {
    pub const ALL: [Self; 3] = [Self::White, Self::Artwork, Self::Accent];
}

impl PeekStyle {
    pub const ALL: [Self; 2] = [Self::Below, Self::Beside];
}

impl LyricPlace {
    pub const ALL: [Self; 3] = [Self::Below, Self::Beside, Self::Inside];

    /// Letaknya di layar yang punya notch asli bila `real`.
    pub fn on(self, real: bool) -> Self {
        match self {
            Self::Inside if real => Self::Below,
            place => place,
        }
    }
}

impl PlayerStyle {
    pub const ALL: [Self; 3] = [Self::Full, Self::Buttons, Self::Around];
}

impl Backdrop {
    pub const ALL: [Self; 3] = [Self::Black, Self::Clear, Self::Objects];
}

impl Roll {
    pub const ALL: [Self; 2] = [Self::Up, Self::Left];
}

impl Source {
    pub const ALL: [Self; 5] = [
        Self::Spotify,
        Self::AppleMusic,
        Self::Youtube,
        Self::YoutubeMusic,
        Self::NowPlaying,
    ];
}

impl Language {
    pub const ALL: [Self; 2] = [Self::Indonesian, Self::English];
}

impl Meaning {
    pub const ALL: [Self; 3] = [Self::Off, Self::Indonesian, Self::English];

    /// Kode bahasa tujuan terjemahan.
    pub fn code(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Indonesian => Some("id"),
            Self::English => Some("en"),
        }
    }
}

impl Weight {
    pub const ALL: [Self; 3] = [Self::Light, Self::Regular, Self::Bold];
}

impl Fullscreen {
    pub const ALL: [Self; 3] = [Self::Always, Self::Player, Self::Never];
}

impl Lock {
    pub const ALL: [Self; 4] = [Self::Never, Self::Games, Self::Fullscreen, Self::Always];
}

impl OptionKey {
    pub const ALL: [Self; 3] = [Self::OpenSettings, Self::ShowHud, Self::Nothing];
}

impl ShortcutAction {
    pub const ALL: [Self; 2] = [Self::Peek, Self::Open];
}

impl Shortcut {
    /// `signs` adalah tulisan untuk Control, Option, Shift, dan Command.
    pub fn describe(&self, signs: [&str; 4]) -> Option<String> {
        self.key?;
        let held = [self.control, self.option, self.shift, self.command];
        let signs = signs.into_iter().zip(held);
        let held: String = signs
            .filter(|(_, held)| *held)
            .map(|(sign, _)| sign)
            .collect();
        Some(held + &self.name)
    }
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.strip_prefix('#')
            .filter(|digits| digits.len() == 6 && !digits.starts_with('+'))
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .map(|rgb| Self((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
            .ok_or_else(|| format!("warna \"{text}\" harus berbentuk #RRGGBB"))
    }
}

impl From<Color> for String {
    fn from(Color(red, green, blue): Color) -> Self {
        format!("#{red:02X}{green:02X}{blue:02X}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notch_is_locked_until_its_keys_are_held() {
        let desktop = Front::default();
        let game = |covers| Front { covers, game: true };
        let film = Front {
            covers: true,
            game: false,
        };
        for (lock, locked) in [
            (Lock::Never, [false; 4]),
            (Lock::Games, [false, true, true, false]),
            (Lock::Fullscreen, [false, true, true, true]),
            (Lock::Always, [true; 4]),
        ] {
            let settings = Settings {
                lock,
                ..Settings::default()
            };
            let fronts = [desktop, game(false), game(true), film];
            let found = fronts.map(|front| settings.is_locked(front, false));
            assert_eq!(found, locked, "{lock:?}");
            assert!(fronts.iter().all(|front| !settings.is_locked(*front, true)));
        }
    }

    #[test]
    fn floating_lyrics_are_reached_when_asked_or_while_the_keys_are_held() {
        let game = Front {
            covers: true,
            game: true,
        };
        let reaches = |overlay_clickable, front| {
            let settings = Settings {
                overlay_clickable,
                ..Settings::default()
            };
            [false, true].map(|unlocked| settings.reaches_overlay(front, unlocked))
        };
        assert_eq!(reaches(false, Front::default()), [false, true]);
        assert_eq!(reaches(true, Front::default()), [true, true]);
        assert_eq!(reaches(true, game), [false, true]);
    }

    fn temporary(name: &str) -> std::path::PathBuf {
        let name = format!("notch-tail-core-{name}-{}.toml", std::process::id());
        std::env::temp_dir().join(name)
    }

    fn load(path: &Path) -> Settings {
        Settings::load(path, &Settings::default())
    }

    #[test]
    fn auto_update_is_on_by_default() {
        assert!(Settings::default().auto_update);
        let path = temporary("old");
        fs::write(&path, "pinyin = false\n").unwrap();
        let settings = load(&path);
        assert!(settings.auto_update, "file dari versi sebelum auto-update");
        fs::remove_file(&path).unwrap();
    }

    /// Bawaan yang berbeda di sebuah platform berlaku sampai pengguna mengubahnya.
    #[test]
    fn a_platform_has_its_own_defaults() {
        let path = temporary("platform");
        let defaults = Settings {
            source: Source::NowPlaying,
            fullscreen: Fullscreen::Always,
            ..Settings::default()
        };
        assert_eq!(Settings::load(&path, &defaults), defaults, "tanpa file");
        fs::write(&path, "fullscreen = \"never\"\nunknown = 1\n").unwrap();
        let expected = Settings {
            fullscreen: Fullscreen::Never,
            ..defaults.clone()
        };
        assert_eq!(Settings::load(&path, &defaults), expected);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_old_switch_for_the_next_line_is_still_read() {
        let path = temporary("next");
        for (text, lines) in [
            ("closed_next = true\n", 1),
            ("closed_next = false\n", 0),
            ("closed_next = false\nclosed_next_lines = 3\n", 3),
            ("", 1),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(load(&path).closed_next_lines, lines, "{text}");
        }
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn an_invalid_file_falls_back_to_the_defaults() {
        let path = temporary("invalid");
        fs::write(&path, "language = \"jp\"\n").unwrap();
        assert_eq!(load(&path), Settings::default());
        fs::remove_file(&path).unwrap();
        assert_eq!(load(&path), Settings::default(), "tidak ada");
    }

    #[test]
    fn edited_values_stay_within_their_range() {
        let mut settings = Settings {
            font_size: 400.0,
            closed_font_size: 1.0,
            cover_size: 10.0,
            player_height: 900.0,
            player_width: 0.0,
            hover_delay: -1.0,
            pause_delay: 99.0,
            next_lines: 9,
            closed_next_lines: 9,
            ..Settings::default()
        };
        settings.clamp();
        assert_eq!(settings.font_size, FONT_SIZES.1);
        assert_eq!(settings.closed_font_size, CLOSED_FONT_SIZES.0);
        assert_eq!(settings.cover_size, COVER_SIZES.0);
        assert_eq!(settings.player_height, PLAYER_HEIGHTS.1);
        assert_eq!(settings.player_width, PLAYER_WIDTHS.0);
        assert_eq!(settings.hover_delay, HOVER_DELAYS.0);
        assert_eq!(settings.pause_delay, PAUSE_DELAYS.1);
        assert_eq!(settings.next_lines, MAX_NEXT_LINES);
        assert_eq!(settings.closed_next_lines, MAX_NEXT_LINES);
        let mut defaults = Settings::default();
        defaults.clamp();
        assert_eq!(defaults, Settings::default());
    }

    #[test]
    fn survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("notch-tail-settings-{}", std::process::id()));
        let path = dir.join("settings.toml");
        assert_eq!(load(&path), Settings::default());

        let settings = Settings {
            auto_update: false,
            language: Language::English,
            closed_lyrics: false,
            closed_place: LyricPlace::Inside,
            closed_next_lines: 2,
            font: Some("KaiTi".into()),
            weight: Weight::Bold,
            closed_font_size: 20.0,
            pinyin: false,
            meaning: Meaning::Off,
            roll: Roll::Left,
            next_lines: 3,
            smaller_next: true,
            text_color: Color(0, 128, 255),
            pinyin_color: Color(1, 2, 3),
            meaning_color: Color(255, 255, 255),
            outline_width: 7.0,
            outline_color: Color(4, 5, 6),
            font_size: 18.0,
            offset_ms: -300,
            player: false,
            player_style: PlayerStyle::Around,
            controls: Control::ALL[5..].try_into().unwrap(),
            cover_size: 120.0,
            player_height: 60.0,
            player_width: 500.0,
            glow: false,
            tint: false,
            open_on_hover: false,
            hover_delay: 0.5,
            backdrop: Backdrop::Objects,
            backdrop_opacity: 35.0,
            shadow: false,
            big_corners: false,
            colored_bars: false,
            slider_color: SliderColor::Accent,
            accent: Some(Color(255, 0, 0)),
            closed_song: false,
            pause_delay: 5.0,
            overlay: true,
            overlay_font_size: 40.0,
            overlay_backdrop: 25.0,
            overlay_position: Some([700.5, 300.0]),
            overlay_clickable: true,
            battery: false,
            battery_percentage: false,
            power_notices: false,
            shelf: false,
            open_shelf: false,
            copy_on_drag: true,
            remove_after_drag: true,
            share_service: "Mail".into(),
            calendar: true,
            hide_completed: false,
            hide_all_day: true,
            full_titles: true,
            scroll_to_next: false,
            hidden_calendars: vec!["kerja".into()],
            mirror: true,
            round_mirror: true,
            menu_icon: false,
            all_displays: true,
            display: Some("37D8832A-2D66-02CA-B9F7-8F30A301B230".into()),
            switch_display: false,
            notch_x: 97.5,
            notch_y: 100.0,
            notch_height: Height::Custom,
            custom_height: 40.0,
            plain_height: Height::Notch,
            custom_plain_height: 20.0,
            haptics: false,
            remember_tab: true,
            gestures: false,
            close_gesture: false,
            gesture_distance: 300.0,
            hide_in_recordings: true,
            lock_screen: true,
            fullscreen: Fullscreen::Never,
            lock: Lock::Always,
            unlock: Chord {
                keys: vec![122, 123],
                name: "F11+F12".into(),
            },
            shortcuts: vec![
                Shortcut::default(),
                Shortcut {
                    key: Some(49),
                    control: true,
                    option: true,
                    name: "Space".into(),
                    ..Shortcut::default()
                },
            ],
            always_tabs: false,
            gear: false,
            face: true,
            peek: true,
            peek_style: PeekStyle::Beside,
            source: Source::NowPlaying,
            youtube_tab: YoutubeTab::One("42.67334.7".into()),
            hud: true,
            hud_style: PeekStyle::Beside,
            hud_gradient: true,
            hud_glow: true,
            hud_accent: true,
            hud_percentage: true,
            hud_open: false,
            hud_open_percentage: false,
            option_key: OptionKey::Nothing,
            wide_drop: false,
            power_icons: false,
        };
        settings.save(&path);
        assert_eq!(load(&path), settings);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Pengaturan spotify-lyric bisa disalin apa adanya: field yang tidak dipakai lagi diabaikan.
    #[test]
    fn reads_settings_from_spotify_lyric() {
        let path = std::env::temp_dir().join(format!("notch-tail-old-{}", std::process::id()));
        let old = r##"
            language = "en"
            visible = false
            pinyin = false
            meaning = "en"
            next_lines = 2
            same_size = true
            text_color = "#00FF7D"
            pinyin_color = "#64FFFF"
            meaning_color = "#C5B0FF"
            background_color = "#000000"
            text_transparency = 0.41225
            background_transparency = 0.73177734375
            hotkey = "control-command"
            offset_ms = -200

            [frame]
            x = 465.0
            y = 134.0
            width = 481.0
            height = 129.0
        "##;
        fs::write(&path, old).unwrap();
        let expected = Settings {
            language: Language::English,
            closed_lyrics: true,
            pinyin: false,
            meaning: Meaning::English,
            next_lines: 2,
            text_color: Color(0, 255, 125),
            pinyin_color: Color(100, 255, 255),
            meaning_color: Color(197, 176, 255),
            font_size: 22.0,
            offset_ms: -200,
            ..Settings::default()
        };
        assert_eq!(load(&path), expected);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn edited_values_stay_within_the_window() {
        let path = std::env::temp_dir().join(format!("notch-tail-edited-{}", std::process::id()));
        let edited = "font_size = 400.0\nnext_lines = 9\nhover_delay = -1.0\nshortcuts = []\n";
        fs::write(&path, edited).unwrap();
        let settings = load(&path);
        assert_eq!(settings.hover_delay, 0.0);
        assert_eq!(settings.shortcuts, vec![Shortcut::default(); 2]);
        assert_eq!(settings.font_size, FONT_SIZES.1);
        assert_eq!(settings.next_lines, MAX_NEXT_LINES);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn every_choice_can_be_set_and_read_back() {
        let mut settings = Settings::default();
        for choice in Choice::ALL {
            choice.set(&mut settings, 1);
            assert_eq!(choice.get(&settings), 1, "{choice:?}");
        }
    }

    #[test]
    fn the_theme_decides_what_the_player_shows() {
        let mut settings = Settings::default();
        let shown = |settings: &Settings| {
            [
                settings.shows_closed_song(),
                settings.shows_cover(),
                settings.shows_titles(),
            ]
        };
        assert_eq!(shown(&settings), [true, true, true]);
        settings.player_style = PlayerStyle::Buttons;
        assert_eq!(shown(&settings), [true, false, false]);
        settings.player_style = PlayerStyle::Around;
        assert_eq!(shown(&settings), [true, true, false]);
        // Lirik yang melayang tidak bisa diapit.
        settings.overlay = true;
        assert_eq!(settings.sizes().style, Some(PlayerStyle::Full));
        settings.player = false;
        assert_eq!(settings.sizes().style, None);
        assert_eq!(shown(&settings), [false, false, false]);
    }

    #[test]
    fn lyrics_are_never_behind_a_real_notch() {
        for place in LyricPlace::ALL {
            assert_eq!(place.on(false), place);
        }
        assert_eq!(LyricPlace::Inside.on(true), LyricPlace::Below);
        assert_eq!(LyricPlace::Beside.on(true), LyricPlace::Beside);
    }

    #[test]
    fn floating_lyrics_leave_the_notch() {
        let mut settings = Settings::default();
        assert!(Toggle::ClosedLyrics.applies(&settings));
        assert!(!Number::OverlayFontSize.applies(&settings));
        settings.overlay = true;
        assert!(!settings.shows_closed_lyrics());
        assert!(!Toggle::ClosedLyrics.applies(&settings));
        assert!(!Choice::ClosedPlace.applies(&settings));
        assert!(Number::OverlayFontSize.applies(&settings));
    }

    #[test]
    fn numbers_stay_within_their_range() {
        for number in Number::ALL {
            let (min, max, step) = number.range();
            let default = *number.of(&mut Settings::default());
            assert!(min < max && step > 0.0, "{number:?}");
            assert!((min..=max).contains(&default), "{number:?}");
        }
    }

    #[test]
    fn toggles_are_listed_in_order() {
        for (index, toggle) in Toggle::ALL.into_iter().enumerate() {
            assert_eq!(toggle as usize, index, "{toggle:?}");
        }
    }

    #[test]
    fn shortcuts_are_written_with_their_signs() {
        let shortcut = Shortcut {
            key: Some(4),
            command: true,
            shift: true,
            name: "H".into(),
            ..Shortcut::default()
        };
        let text = shortcut.describe(["⌃", "⌥", "⇧", "⌘"]);
        assert_eq!(text.as_deref(), Some("⇧⌘H"));
        assert_eq!(Shortcut::default().describe([""; 4]), None);
    }

    #[test]
    fn only_settings_of_the_notch_need_a_sample() {
        let old = Settings::default();
        let changed = |change: fn(&mut Settings)| {
            let mut new = old.clone();
            change(&mut new);
            new.sample_since(&old)
        };
        assert_eq!(changed(|new| new.peek = true), Some(Sample::Title));
        assert_eq!(changed(|new| new.hud_glow = true), Some(Sample::Level));
        assert_eq!(changed(|new| new.pinyin = false), None);
    }

    #[test]
    fn colors_are_written_as_hex() {
        assert_eq!(String::from(Color(0, 128, 255)), "#0080FF");
        assert_eq!(
            Color::try_from("#0080ff".to_string()),
            Ok(Color(0, 128, 255))
        );
        for text in ["0080FF", "#08F", "#GG0000", "#+80000", ""] {
            assert!(Color::try_from(text.to_string()).is_err(), "{text}");
        }
    }
}
