//! Pengaturan macOS: yang berlaku di semua platform, ditambah yang hanya ada di sini. Semuanya di
//! satu file TOML.

mod options;
pub mod shortcuts;
pub mod window;

pub use notch_tail_core::settings::*;
pub use options::*;

use std::ops::{Deref, DerefMut};
use std::path::Path;

use notch_tail_core::settings as common;
use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use serde::{Deserialize, Serialize};

/// Pengaturan umum dibaca dan diubah langsung, misalnya `settings.pinyin`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub common: common::Settings,
    /// Lirik dilepas dari notch dan melayang di layar.
    pub overlay: bool,
    pub overlay_font_size: f64,
    /// Kepekatan latar lirik yang melayang, dalam persen.
    pub overlay_backdrop: f64,
    /// Titik tengah atas lirik yang melayang, dalam koordinat layar AppKit.
    pub overlay_position: Option<[f64; 2]>,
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
    /// Wajah kecil di samping notch selama tidak ada lagu.
    pub face: bool,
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

impl Deref for Settings {
    type Target = common::Settings;

    fn deref(&self) -> &common::Settings {
        &self.common
    }
}

impl DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut common::Settings {
        &mut self.common
    }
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

impl Default for Settings {
    fn default() -> Self {
        Self {
            common: common::Settings::default(),
            overlay: false,
            overlay_font_size: 28.0,
            overlay_backdrop: 70.0,
            overlay_position: None,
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
            face: false,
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
        let mut settings: Self = common::load(path);
        // Nilai yang diedit langsung di file harus tetap muat di jendela notch.
        settings.common.clamp();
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

    pub fn save(&self, path: &Path) {
        common::save(self, path);
    }

    /// Lirik tampil di notch yang tertutup.
    pub fn shows_closed_lyrics(&self) -> bool {
        self.closed_lyrics && !self.overlay
    }

    pub fn accent_color(&self) -> Retained<NSColor> {
        self.accent
            .map_or_else(NSColor::controlAccentColor, |color| color.with_alpha(1.0))
    }
}

pub trait WithAlpha {
    fn with_alpha(self, alpha: f64) -> Retained<NSColor>;
}

impl WithAlpha for Color {
    fn with_alpha(self, alpha: f64) -> Retained<NSColor> {
        let [red, green, blue] = [self.0, self.1, self.2].map(|value| f64::from(value) / 255.0);
        NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
    }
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

impl Fullscreen {
    pub const ALL: [Self; 3] = [Self::Always, Self::Player, Self::Never];
}

impl OptionKey {
    pub const ALL: [Self; 3] = [Self::OpenSettings, Self::ShowHud, Self::Nothing];
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn survives_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("notch-tail-settings-{}", std::process::id()));
        let path = dir.join("settings.toml");
        assert_eq!(Settings::load(&path), Settings::default());

        let settings = Settings {
            common: common::Settings {
                auto_update: false,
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
                offset_ms: -300,
                controls: Control::ALL[5..].try_into().unwrap(),
                glow: false,
                tint: false,
                open_on_hover: false,
                hover_delay: 0.5,
                shadow: false,
                big_corners: false,
                colored_bars: false,
                slider_color: SliderColor::Accent,
                accent: Some(Color(255, 0, 0)),
                closed_song: false,
                pause_delay: 5.0,
            },
            overlay: true,
            overlay_font_size: 40.0,
            overlay_backdrop: 25.0,
            overlay_position: Some([700.5, 300.0]),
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
            face: true,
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
            common: common::Settings {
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
                ..common::Settings::default()
            },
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
}
