//! Pengaturan pengguna di satu file TOML.

mod options;
pub mod shortcuts;
pub mod window;

pub use options::*;

use std::fs;
use std::path::Path;

use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use serde::{Deserialize, Serialize};

pub const MIN_FONT_SIZE: f64 = 16.0;
pub const MAX_FONT_SIZE: f64 = 32.0;
pub const MAX_NEXT_LINES: usize = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// Lirik juga tampil di notch yang tertutup.
    pub closed_lyrics: bool,
    pub closed_place: PeekStyle,
    /// Baris berikutnya ikut tampil di bawah notch yang tertutup. Di samping notch selalu tampil.
    pub closed_next: bool,
    pub closed_font_size: f64,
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
    /// Ukuran font lirik saat notch terbuka.
    pub font_size: f64,
    /// Lirik dilepas dari notch dan melayang di layar.
    pub overlay: bool,
    pub overlay_font_size: f64,
    /// Kepekatan latar lirik yang melayang, dalam persen.
    pub overlay_backdrop: f64,
    /// Titik tengah atas lirik yang melayang, dalam koordinat layar AppKit.
    pub overlay_position: Option<[f64; 2]>,
    /// Positif membuat lirik muncul lebih cepat, sama seperti tag `[offset:]` di LRC.
    pub offset_ms: i64,
    /// Tombol pemutar, dari kiri ke kanan.
    pub controls: [Control; 5],
    /// Cahaya sewarna sampul di belakangnya.
    pub glow: bool,
    /// Artis dan waktu sewarna sampul.
    pub tint: bool,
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
    /// Nama layanan berbagi di samping rak. Kosong berarti menu Bagikan milik macOS.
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
    /// UUID layar pilihan. `None` berarti layar yang punya notch, atau layar utama.
    pub display: Option<String>,
    /// Pindah ke layar lain selama layar pilihan tidak terpasang.
    pub switch_display: bool,
    /// Tinggi notch yang tertutup di layar dengan notch asli, dan di layar lain.
    pub notch_height: Height,
    pub custom_height: f64,
    pub plain_height: Height,
    pub custom_plain_height: f64,
    pub open_on_hover: bool,
    /// Detik kursor harus diam di atas notch sebelum terbuka.
    pub hover_delay: f64,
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
    /// Urutannya sama dengan `ShortcutAction::ALL`.
    pub shortcuts: Vec<Shortcut>,
    /// Tab tampil walaupun rak kosong.
    pub always_tabs: bool,
    pub gear: bool,
    pub shadow: bool,
    /// Sudut notch yang terbuka lebih besar daripada yang tertutup.
    pub big_corners: bool,
    /// Wajah kecil di samping notch selama tidak ada lagu.
    pub face: bool,
    /// Visualizer sewarna sampul.
    pub colored_bars: bool,
    pub slider_color: SliderColor,
    /// `None` berarti warna aksen macOS.
    pub accent: Option<Color>,
    /// Sampul dan visualizer di samping notch yang tertutup.
    pub closed_song: bool,
    /// Detik sebelum keduanya hilang setelah lagu dijeda.
    pub pause_delay: f64,
    /// Judul lagu tampil sebentar saat lagu berganti.
    pub peek: bool,
    pub peek_style: PeekStyle,
    pub source: Source,
    /// Pengganti HUD volume dan kecerahan milik macOS.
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

/// Kapan notch yang tertutup menyembunyikan isinya di layar penuh.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fullscreen {
    Always,
    /// Hanya bila yang memenuhi layar adalah aplikasi pemutarnya.
    Player,
    Never,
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

/// Arah baris lirik bergulir.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Roll {
    /// Baris berikutnya ada di bawah dan naik.
    Up,
    /// Baris berikutnya ada di kanan dan bergeser ke kiri.
    Left,
}

/// Asal lagu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Spotify,
    AppleMusic,
    YoutubeMusic,
    /// Aplikasi mana pun yang sedang memutar sesuatu.
    NowPlaying,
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
    /// Kode tombol macOS. `None` berarti pintasannya dimatikan.
    pub key: Option<u16>,
    pub command: bool,
    pub shift: bool,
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

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::Indonesian,
            closed_lyrics: true,
            closed_place: PeekStyle::Below,
            closed_next: false,
            closed_font_size: 16.0,
            pinyin: true,
            meaning: Meaning::Indonesian,
            roll: Roll::Up,
            next_lines: 1,
            smaller_next: false,
            text_color: Color(255, 255, 255),
            pinyin_color: Color(255, 255, 255),
            meaning_color: Color(255, 224, 138),
            font_size: 22.0,
            overlay: false,
            overlay_font_size: 28.0,
            overlay_backdrop: 70.0,
            overlay_position: None,
            offset_ms: 0,
            controls: [
                Control::Shuffle,
                Control::Previous,
                Control::PlayPause,
                Control::Next,
                Control::Repeat,
            ],
            glow: true,
            tint: true,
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
            notch_height: Height::Notch,
            custom_height: 32.0,
            plain_height: Height::MenuBar,
            custom_plain_height: 32.0,
            open_on_hover: true,
            hover_delay: 0.3,
            haptics: true,
            remember_tab: false,
            gestures: true,
            close_gesture: true,
            gesture_distance: 200.0,
            hide_in_recordings: false,
            lock_screen: false,
            fullscreen: Fullscreen::Player,
            shortcuts: ShortcutAction::defaults(),
            always_tabs: true,
            gear: true,
            shadow: true,
            big_corners: true,
            face: false,
            colored_bars: true,
            slider_color: SliderColor::White,
            accent: None,
            closed_song: true,
            pause_delay: 3.0,
            peek: false,
            peek_style: PeekStyle::Below,
            source: Source::Spotify,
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
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("{} tidak valid, memakai bawaan: {error}", path.display());
            Self::default()
        });
        // Nilai yang diedit langsung di file harus tetap muat di jendela notch.
        settings.next_lines = settings.next_lines.min(MAX_NEXT_LINES);
        for number in Number::ALL {
            let (min, max, _) = number.range();
            let value = number.of(&mut settings);
            *value = value.clamp(min, max);
        }
        settings
            .shortcuts
            .resize(ShortcutAction::ALL.len(), Shortcut::default());
        settings
    }

    /// Lirik tampil di notch yang tertutup.
    pub fn shows_closed_lyrics(&self) -> bool {
        self.closed_lyrics && !self.overlay
    }

    pub fn accent_color(&self) -> Retained<NSColor> {
        self.accent
            .map_or_else(NSColor::controlAccentColor, |color| color.with_alpha(1.0))
    }

    pub fn save(&self, path: &Path) {
        let text = toml::to_string(self).expect("semua field bisa ditulis sebagai TOML");
        let dir = path.parent().expect("path file selalu punya folder");
        if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(path, text)) {
            eprintln!("gagal menyimpan {}: {error}", path.display());
        }
    }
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

impl ShortcutAction {
    pub const ALL: [Self; 2] = [Self::Peek, Self::Open];

    /// Shift+Command+H dan Shift+Command+I.
    fn defaults() -> Vec<Shortcut> {
        [(4, "H"), (34, "I")]
            .map(|(key, name)| Shortcut {
                key: Some(key),
                command: true,
                shift: true,
                name: name.into(),
                ..Shortcut::default()
            })
            .into()
    }
}

impl Shortcut {
    /// Ditulis seperti di menu macOS.
    pub fn describe(&self) -> Option<String> {
        self.key?;
        let modifiers = [
            (self.control, '⌃'),
            (self.option, '⌥'),
            (self.shift, '⇧'),
            (self.command, '⌘'),
        ];
        let modifiers = modifiers.iter().filter(|(on, _)| *on).map(|(_, sign)| sign);
        Some(modifiers.collect::<String>() + &self.name)
    }
}

impl Height {
    pub const ALL: [Self; 3] = [Self::Notch, Self::MenuBar, Self::Custom];
}

impl Fullscreen {
    pub const ALL: [Self; 3] = [Self::Always, Self::Player, Self::Never];
}

impl SliderColor {
    pub const ALL: [Self; 3] = [Self::White, Self::Artwork, Self::Accent];
}

impl PeekStyle {
    pub const ALL: [Self; 2] = [Self::Below, Self::Beside];
}

impl Roll {
    pub const ALL: [Self; 2] = [Self::Up, Self::Left];
}

impl Source {
    pub const ALL: [Self; 4] = [
        Self::Spotify,
        Self::AppleMusic,
        Self::YoutubeMusic,
        Self::NowPlaying,
    ];
}

impl OptionKey {
    pub const ALL: [Self; 3] = [Self::OpenSettings, Self::ShowHud, Self::Nothing];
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

impl Color {
    pub fn with_alpha(self, alpha: f64) -> Retained<NSColor> {
        let [red, green, blue] = [self.0, self.1, self.2].map(|value| f64::from(value) / 255.0);
        NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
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
    fn survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("notch-tail-settings-{}", std::process::id()));
        let path = dir.join("settings.toml");
        assert_eq!(Settings::load(&path), Settings::default());

        let settings = Settings {
            language: Language::English,
            closed_lyrics: false,
            closed_place: PeekStyle::Beside,
            closed_next: true,
            closed_font_size: 20.0,
            pinyin: false,
            meaning: Meaning::Off,
            roll: Roll::Left,
            next_lines: 3,
            smaller_next: true,
            text_color: Color(0, 128, 255),
            pinyin_color: Color(1, 2, 3),
            meaning_color: Color(255, 255, 255),
            font_size: 18.0,
            overlay: true,
            overlay_font_size: 40.0,
            overlay_backdrop: 25.0,
            overlay_position: Some([700.5, 300.0]),
            offset_ms: -300,
            controls: Control::ALL[5..].try_into().unwrap(),
            glow: false,
            tint: false,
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
            notch_height: Height::Custom,
            custom_height: 40.0,
            plain_height: Height::Notch,
            custom_plain_height: 20.0,
            open_on_hover: false,
            hover_delay: 0.5,
            haptics: false,
            remember_tab: true,
            gestures: false,
            close_gesture: false,
            gesture_distance: 300.0,
            hide_in_recordings: true,
            lock_screen: true,
            fullscreen: Fullscreen::Never,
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
            shadow: false,
            big_corners: false,
            face: true,
            colored_bars: false,
            slider_color: SliderColor::Accent,
            accent: Some(Color(255, 0, 0)),
            closed_song: false,
            pause_delay: 5.0,
            peek: true,
            peek_style: PeekStyle::Beside,
            source: Source::NowPlaying,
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
        assert_eq!(Settings::load(&path), settings);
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
        assert_eq!(Settings::load(&path), expected);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn edited_values_stay_within_the_window() {
        let path = std::env::temp_dir().join(format!("notch-tail-edited-{}", std::process::id()));
        let edited = "font_size = 400.0\nnext_lines = 9\nhover_delay = -1.0\nshortcuts = []\n";
        fs::write(&path, edited).unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.hover_delay, 0.0);
        assert_eq!(settings.shortcuts, vec![Shortcut::default(); 2]);
        assert_eq!(settings.font_size, MAX_FONT_SIZE);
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
    fn floating_lyrics_leave_the_notch() {
        let mut settings = Settings::default();
        assert!(Toggle::ClosedNext.applies(&settings));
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
    fn shortcuts_are_written_like_in_a_menu() {
        let [peek, open] = ShortcutAction::defaults().try_into().unwrap();
        assert_eq!(peek.describe().as_deref(), Some("⇧⌘H"));
        assert_eq!(open.describe().as_deref(), Some("⇧⌘I"));
        assert_eq!(Shortcut::default().describe(), None);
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
