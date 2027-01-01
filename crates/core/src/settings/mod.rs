//! Pengaturan yang berlaku di semua platform. Pengaturan khusus platform ada di folder `settings`
//! milik aplikasinya, dan ditulis di file TOML yang sama.

use std::fs;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const MAX_NEXT_LINES: usize = 3;

/// Nilai terkecil, terbesar, dan kelipatan sebuah pengaturan.
pub type Range = (f64, f64, f64);
pub const FONT_SIZES: Range = (16.0, 32.0, 1.0);
pub const CLOSED_FONT_SIZES: Range = (12.0, 24.0, 1.0);
pub const HOVER_DELAYS: Range = (0.0, 1.0, 0.1);
pub const PAUSE_DELAYS: Range = (0.0, 10.0, 1.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// Versi baru dipasang sendiri.
    pub auto_update: bool,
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
    /// Positif membuat lirik muncul lebih cepat, sama seperti tag `[offset:]` di LRC.
    pub offset_ms: i64,
    /// Tombol pemutar, dari kiri ke kanan.
    pub controls: [Control; 5],
    /// Cahaya sewarna sampul di belakangnya.
    pub glow: bool,
    /// Artis dan waktu sewarna sampul.
    pub tint: bool,
    pub open_on_hover: bool,
    /// Detik kursor harus diam di atas notch sebelum terbuka.
    pub hover_delay: f64,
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
    YoutubeMusic,
    /// Aplikasi mana pun yang sedang memutar sesuatu.
    NowPlaying,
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
            auto_update: true,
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
            open_on_hover: true,
            hover_delay: 0.3,
            shadow: true,
            big_corners: true,
            colored_bars: true,
            slider_color: SliderColor::White,
            accent: None,
            closed_song: true,
            pause_delay: 3.0,
        }
    }
}

impl Settings {
    /// Nilai yang diedit langsung di file harus tetap muat di jendela notch.
    pub fn clamp(&mut self) {
        self.next_lines = self.next_lines.min(MAX_NEXT_LINES);
        for (value, (min, max, _)) in [
            (&mut self.font_size, FONT_SIZES),
            (&mut self.closed_font_size, CLOSED_FONT_SIZES),
            (&mut self.hover_delay, HOVER_DELAYS),
            (&mut self.pause_delay, PAUSE_DELAYS),
        ] {
            *value = value.clamp(min, max);
        }
    }
}

/// Isi file pengaturan, atau bawaannya bila filenya tidak ada atau tidak valid.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(text) = fs::read_to_string(path) else {
        return T::default();
    };
    toml::from_str(&text).unwrap_or_else(|error| {
        eprintln!("{} tidak valid, memakai bawaan: {error}", path.display());
        T::default()
    })
}

pub fn save<T: Serialize>(settings: &T, path: &Path) {
    let text = toml::to_string(settings).expect("semua field bisa ditulis sebagai TOML");
    let dir = path.parent().expect("path file selalu punya folder");
    if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(path, text)) {
        eprintln!("gagal menyimpan {}: {error}", path.display());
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

impl Height {
    pub const ALL: [Self; 3] = [Self::Notch, Self::MenuBar, Self::Custom];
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

    fn temporary(name: &str) -> std::path::PathBuf {
        let name = format!("notch-tail-core-{name}-{}.toml", std::process::id());
        std::env::temp_dir().join(name)
    }

    #[test]
    fn auto_update_is_on_by_default() {
        assert!(Settings::default().auto_update);
        let path = temporary("old");
        fs::write(&path, "pinyin = false\n").unwrap();
        let settings: Settings = load(&path);
        assert!(settings.auto_update, "file dari versi sebelum auto-update");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn settings_of_another_platform_are_ignored() {
        let path = temporary("other");
        fs::write(
            &path,
            "haptics = false\nlanguage = \"en\"\nsource = \"apple_music\"\n\n[[shortcuts]]\nkey = 4\n",
        )
        .unwrap();
        let expected = Settings {
            language: Language::English,
            ..Settings::default()
        };
        assert_eq!(load::<Settings>(&path), expected);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn an_invalid_file_falls_back_to_the_defaults() {
        let path = temporary("invalid");
        fs::write(&path, "language = \"jp\"\n").unwrap();
        assert_eq!(load::<Settings>(&path), Settings::default());
        fs::remove_file(&path).unwrap();
        assert_eq!(load::<Settings>(&path), Settings::default(), "tidak ada");
    }

    #[test]
    fn edited_values_stay_within_their_range() {
        let mut settings = Settings {
            font_size: 400.0,
            closed_font_size: 1.0,
            hover_delay: -1.0,
            pause_delay: 99.0,
            next_lines: 9,
            ..Settings::default()
        };
        settings.clamp();
        assert_eq!(settings.font_size, FONT_SIZES.1);
        assert_eq!(settings.closed_font_size, CLOSED_FONT_SIZES.0);
        assert_eq!(settings.hover_delay, HOVER_DELAYS.0);
        assert_eq!(settings.pause_delay, PAUSE_DELAYS.1);
        assert_eq!(settings.next_lines, MAX_NEXT_LINES);
        let mut defaults = Settings::default();
        defaults.clamp();
        assert_eq!(defaults, Settings::default());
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
