//! Daftar semua pengaturan yang bisa diubah, supaya jendela pengaturan cukup menyebut namanya.

use super::*;
use crate::strings::Strings;

/// Keadaan notch yang memperlihatkan hasil sebuah pengaturan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preview {
    Open,
    Closed,
}

/// Pengaturan yang hanya menyala atau mati.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Toggle {
    ClosedLyrics,
    Pinyin,
    Glow,
    Tint,
    Battery,
    BatteryPercentage,
    PowerNotices,
    Shelf,
    OpenShelf,
    CopyOnDrag,
    RemoveAfterDrag,
    Calendar,
    HideCompleted,
    HideAllDay,
    FullTitles,
    ScrollToNext,
    Mirror,
    RoundMirror,
    MenuIcon,
    AllDisplays,
    SwitchDisplay,
    OpenOnHover,
    Haptics,
    RememberTab,
    Gestures,
    CloseGesture,
    HideInRecordings,
    LockScreen,
    AlwaysTabs,
    Gear,
    Shadow,
    BigCorners,
    Face,
    ColoredBars,
    ClosedSong,
    Peek,
    Hud,
    HudGradient,
    HudGlow,
    HudAccent,
    HudPercentage,
    HudOpen,
    HudOpenPercentage,
    WideDrop,
    PowerIcons,
    SmallerNext,
    Overlay,
    AutoUpdate,
    OverlayClicks,
    Player,
}

/// Pengaturan yang dipilih dari daftar tetap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    NotchHeight,
    PlainHeight,
    Fullscreen,
    SliderColor,
    PeekStyle,
    Source,
    HudStyle,
    OptionKey,
    ClosedPlace,
    Roll,
    Weight,
    Backdrop,
    Lock,
    PlayerStyle,
}

/// Pengaturan berupa angka.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    HoverDelay,
    GestureDistance,
    PauseDelay,
    CustomHeight,
    CustomPlainHeight,
    NotchX,
    NotchY,
    FontSize,
    ClosedFontSize,
    OverlayFontSize,
    OverlayBackdrop,
    CoverSize,
    PlayerHeight,
    PlayerWidth,
    BackdropOpacity,
    OutlineWidth,
}

impl Toggle {
    pub const ALL: [Self; 50] = [
        Self::ClosedLyrics,
        Self::Pinyin,
        Self::Glow,
        Self::Tint,
        Self::Battery,
        Self::BatteryPercentage,
        Self::PowerNotices,
        Self::Shelf,
        Self::OpenShelf,
        Self::CopyOnDrag,
        Self::RemoveAfterDrag,
        Self::Calendar,
        Self::HideCompleted,
        Self::HideAllDay,
        Self::FullTitles,
        Self::ScrollToNext,
        Self::Mirror,
        Self::RoundMirror,
        Self::MenuIcon,
        Self::AllDisplays,
        Self::SwitchDisplay,
        Self::OpenOnHover,
        Self::Haptics,
        Self::RememberTab,
        Self::Gestures,
        Self::CloseGesture,
        Self::HideInRecordings,
        Self::LockScreen,
        Self::AlwaysTabs,
        Self::Gear,
        Self::Shadow,
        Self::BigCorners,
        Self::Face,
        Self::ColoredBars,
        Self::ClosedSong,
        Self::Peek,
        Self::Hud,
        Self::HudGradient,
        Self::HudGlow,
        Self::HudAccent,
        Self::HudPercentage,
        Self::HudOpen,
        Self::HudOpenPercentage,
        Self::WideDrop,
        Self::PowerIcons,
        Self::SmallerNext,
        Self::Overlay,
        Self::AutoUpdate,
        Self::OverlayClicks,
        Self::Player,
    ];

    pub fn of(self, settings: &mut Settings) -> &mut bool {
        match self {
            Self::ClosedLyrics => &mut settings.closed_lyrics,
            Self::Pinyin => &mut settings.pinyin,
            Self::Glow => &mut settings.glow,
            Self::Tint => &mut settings.tint,
            Self::Battery => &mut settings.battery,
            Self::BatteryPercentage => &mut settings.battery_percentage,
            Self::PowerNotices => &mut settings.power_notices,
            Self::Shelf => &mut settings.shelf,
            Self::OpenShelf => &mut settings.open_shelf,
            Self::CopyOnDrag => &mut settings.copy_on_drag,
            Self::RemoveAfterDrag => &mut settings.remove_after_drag,
            Self::Calendar => &mut settings.calendar,
            Self::HideCompleted => &mut settings.hide_completed,
            Self::HideAllDay => &mut settings.hide_all_day,
            Self::FullTitles => &mut settings.full_titles,
            Self::ScrollToNext => &mut settings.scroll_to_next,
            Self::Mirror => &mut settings.mirror,
            Self::RoundMirror => &mut settings.round_mirror,
            Self::MenuIcon => &mut settings.menu_icon,
            Self::AllDisplays => &mut settings.all_displays,
            Self::SwitchDisplay => &mut settings.switch_display,
            Self::OpenOnHover => &mut settings.open_on_hover,
            Self::Haptics => &mut settings.haptics,
            Self::RememberTab => &mut settings.remember_tab,
            Self::Gestures => &mut settings.gestures,
            Self::CloseGesture => &mut settings.close_gesture,
            Self::HideInRecordings => &mut settings.hide_in_recordings,
            Self::LockScreen => &mut settings.lock_screen,
            Self::AlwaysTabs => &mut settings.always_tabs,
            Self::Gear => &mut settings.gear,
            Self::Shadow => &mut settings.shadow,
            Self::BigCorners => &mut settings.big_corners,
            Self::Face => &mut settings.face,
            Self::ColoredBars => &mut settings.colored_bars,
            Self::ClosedSong => &mut settings.closed_song,
            Self::Peek => &mut settings.peek,
            Self::Hud => &mut settings.hud,
            Self::HudGradient => &mut settings.hud_gradient,
            Self::HudGlow => &mut settings.hud_glow,
            Self::HudAccent => &mut settings.hud_accent,
            Self::HudPercentage => &mut settings.hud_percentage,
            Self::HudOpen => &mut settings.hud_open,
            Self::HudOpenPercentage => &mut settings.hud_open_percentage,
            Self::WideDrop => &mut settings.wide_drop,
            Self::PowerIcons => &mut settings.power_icons,
            Self::SmallerNext => &mut settings.smaller_next,
            Self::Overlay => &mut settings.overlay,
            Self::AutoUpdate => &mut settings.auto_update,
            Self::OverlayClicks => &mut settings.overlay_clickable,
            Self::Player => &mut settings.player,
        }
    }

    /// `None` bila hasilnya tidak terlihat di notch, atau terlihat di kedua keadaan.
    pub fn preview(self) -> Option<Preview> {
        match self {
            Self::ClosedLyrics
            | Self::ClosedSong
            | Self::ColoredBars
            | Self::Face
            | Self::Peek
            | Self::HudPercentage => Some(Preview::Closed),
            Self::Glow
            | Self::Tint
            | Self::AlwaysTabs
            | Self::Gear
            | Self::Shadow
            | Self::BigCorners
            | Self::HudOpen
            | Self::HudOpenPercentage
            | Self::Player => Some(Preview::Open),
            _ => None,
        }
    }

    /// Mengubahnya ada pengaruhnya, dengan pengaturan lain seperti sekarang.
    pub fn applies(self, settings: &Settings) -> bool {
        match self {
            // Lirik yang melayang tidak tampil di notch.
            Self::ClosedLyrics => !settings.overlay,
            Self::SmallerNext => {
                settings.next_lines > 0
                    || settings.shows_closed_lyrics()
                        && (settings.closed_next_lines > 0
                            || settings.closed_place == LyricPlace::Beside)
            }
            Self::BatteryPercentage | Self::PowerIcons => settings.battery,
            Self::OpenShelf
            | Self::CopyOnDrag
            | Self::RemoveAfterDrag
            | Self::WideDrop
            | Self::AlwaysTabs
            | Self::RememberTab => settings.shelf,
            Self::HideCompleted | Self::HideAllDay | Self::FullTitles | Self::ScrollToNext => {
                settings.calendar
            }
            Self::RoundMirror => settings.mirror,
            Self::SwitchDisplay => !settings.all_displays && settings.display.is_some(),
            Self::CloseGesture => settings.gestures,
            Self::HudGradient
            | Self::HudGlow
            | Self::HudAccent
            | Self::HudPercentage
            | Self::HudOpen => settings.hud,
            Self::HudOpenPercentage => settings.hud && settings.hud_open,
            Self::ClosedSong => settings.player,
            Self::ColoredBars => settings.shows_closed_song(),
            Self::Glow => settings.shows_cover(),
            Self::OverlayClicks => settings.overlay,
            // Bayangannya akan terlihat di balik latar yang tembus pandang.
            Self::Shadow => settings.backdrop == Backdrop::Black,
            Self::BigCorners => settings.backdrop != Backdrop::Objects,
            _ => true,
        }
    }
}

impl Choice {
    pub const ALL: [Self; 14] = [
        Self::NotchHeight,
        Self::PlainHeight,
        Self::Fullscreen,
        Self::SliderColor,
        Self::PeekStyle,
        Self::Source,
        Self::HudStyle,
        Self::OptionKey,
        Self::ClosedPlace,
        Self::Roll,
        Self::Weight,
        Self::Backdrop,
        Self::Lock,
        Self::PlayerStyle,
    ];

    /// Letak pilihan sekarang di daftarnya.
    pub fn get(self, settings: &Settings) -> usize {
        match self {
            Self::NotchHeight => index(&Height::ALL, settings.notch_height),
            Self::PlainHeight => index(&Height::ALL, settings.plain_height),
            Self::Fullscreen => index(&Fullscreen::ALL, settings.fullscreen),
            Self::SliderColor => index(&SliderColor::ALL, settings.slider_color),
            Self::PeekStyle => index(&PeekStyle::ALL, settings.peek_style),
            Self::Source => index(&Source::ALL, settings.source),
            Self::HudStyle => index(&PeekStyle::ALL, settings.hud_style),
            Self::OptionKey => index(&OptionKey::ALL, settings.option_key),
            Self::ClosedPlace => index(&LyricPlace::ALL, settings.closed_place),
            Self::Roll => index(&Roll::ALL, settings.roll),
            Self::Weight => index(&Weight::ALL, settings.weight),
            Self::Backdrop => index(&Backdrop::ALL, settings.backdrop),
            Self::Lock => index(&Lock::ALL, settings.lock),
            Self::PlayerStyle => index(&PlayerStyle::ALL, settings.player_style),
        }
    }

    pub fn set(self, settings: &mut Settings, index: usize) {
        match self {
            Self::NotchHeight => settings.notch_height = Height::ALL[index],
            Self::PlainHeight => settings.plain_height = Height::ALL[index],
            Self::Fullscreen => settings.fullscreen = Fullscreen::ALL[index],
            Self::SliderColor => settings.slider_color = SliderColor::ALL[index],
            Self::PeekStyle => settings.peek_style = PeekStyle::ALL[index],
            Self::Source => settings.source = Source::ALL[index],
            Self::HudStyle => settings.hud_style = PeekStyle::ALL[index],
            Self::OptionKey => settings.option_key = OptionKey::ALL[index],
            Self::ClosedPlace => settings.closed_place = LyricPlace::ALL[index],
            Self::Roll => settings.roll = Roll::ALL[index],
            Self::Weight => settings.weight = Weight::ALL[index],
            Self::Backdrop => settings.backdrop = Backdrop::ALL[index],
            Self::Lock => settings.lock = Lock::ALL[index],
            Self::PlayerStyle => settings.player_style = PlayerStyle::ALL[index],
        }
    }

    /// Nama setiap pilihannya.
    pub fn names(self, text: &Strings) -> Vec<&'static str> {
        match self {
            Self::NotchHeight | Self::PlainHeight => text.height_choices.into(),
            Self::Fullscreen => text.fullscreen_choices.into(),
            Self::SliderColor => text.slider_choices.into(),
            Self::PeekStyle | Self::HudStyle => text.peek_choices.into(),
            Self::ClosedPlace => text.place_choices.into(),
            Self::Source => text.sources.into(),
            Self::OptionKey => text.option_choices.into(),
            Self::Roll => text.roll_choices.into(),
            Self::Weight => text.weight_choices.into(),
            Self::Backdrop => text.backdrop_choices.into(),
            Self::Lock => text.lock_choices.into(),
            Self::PlayerStyle => text.player_choices.into(),
        }
    }

    /// Sama seperti `Toggle::preview`.
    pub fn preview(self) -> Option<Preview> {
        match self {
            Self::ClosedPlace | Self::PeekStyle | Self::HudStyle => Some(Preview::Closed),
            Self::SliderColor | Self::Backdrop | Self::PlayerStyle => Some(Preview::Open),
            _ => None,
        }
    }

    /// Sama seperti `Toggle::applies`.
    pub fn applies(self, settings: &Settings) -> bool {
        match self {
            Self::HudStyle | Self::OptionKey => settings.hud,
            Self::ClosedPlace => settings.shows_closed_lyrics(),
            Self::PlayerStyle => settings.player,
            Self::SliderColor => settings.shows_titles(),
            _ => true,
        }
    }
}

/// Letak `value` di daftarnya, atau yang pertama bila tidak ada.
pub(super) fn index<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|item| *item == value).unwrap_or(0)
}

impl Number {
    pub const ALL: [Self; 16] = [
        Self::HoverDelay,
        Self::GestureDistance,
        Self::PauseDelay,
        Self::CustomHeight,
        Self::CustomPlainHeight,
        Self::NotchX,
        Self::NotchY,
        Self::FontSize,
        Self::ClosedFontSize,
        Self::OverlayFontSize,
        Self::OverlayBackdrop,
        Self::CoverSize,
        Self::PlayerHeight,
        Self::PlayerWidth,
        Self::BackdropOpacity,
        Self::OutlineWidth,
    ];

    pub fn of(self, settings: &mut Settings) -> &mut f64 {
        match self {
            Self::HoverDelay => &mut settings.hover_delay,
            Self::GestureDistance => &mut settings.gesture_distance,
            Self::PauseDelay => &mut settings.pause_delay,
            Self::CustomHeight => &mut settings.custom_height,
            Self::CustomPlainHeight => &mut settings.custom_plain_height,
            Self::NotchX => &mut settings.notch_x,
            Self::NotchY => &mut settings.notch_y,
            Self::FontSize => &mut settings.font_size,
            Self::ClosedFontSize => &mut settings.closed_font_size,
            Self::OverlayFontSize => &mut settings.overlay_font_size,
            Self::OverlayBackdrop => &mut settings.overlay_backdrop,
            Self::CoverSize => &mut settings.cover_size,
            Self::PlayerHeight => &mut settings.player_height,
            Self::PlayerWidth => &mut settings.player_width,
            Self::BackdropOpacity => &mut settings.backdrop_opacity,
            Self::OutlineWidth => &mut settings.outline_width,
        }
    }

    /// Sama seperti `Toggle::preview`.
    pub fn preview(self) -> Option<Preview> {
        match self {
            Self::ClosedFontSize | Self::PauseDelay => Some(Preview::Closed),
            Self::FontSize
            | Self::CoverSize
            | Self::PlayerHeight
            | Self::PlayerWidth
            | Self::BackdropOpacity => Some(Preview::Open),
            _ => None,
        }
    }

    /// Sama seperti `Toggle::applies`.
    pub fn applies(self, settings: &Settings) -> bool {
        match self {
            Self::HoverDelay => settings.open_on_hover,
            Self::GestureDistance => settings.gestures,
            Self::PauseDelay => {
                settings.shows_closed_song() || settings.closed_lyrics || settings.overlay
            }
            Self::FontSize => !settings.overlay,
            Self::ClosedFontSize => settings.shows_closed_lyrics(),
            Self::OverlayFontSize | Self::OverlayBackdrop => settings.overlay,
            // Di samping kalender, pemutarnya setinggi kalendernya.
            Self::CoverSize => !settings.calendar && settings.shows_cover(),
            Self::PlayerHeight | Self::PlayerWidth => !settings.calendar && settings.shows_titles(),
            Self::BackdropOpacity => settings.backdrop != Backdrop::Black,
            _ => true,
        }
    }

    /// Nilai terkecil, terbesar, dan kelipatannya.
    pub fn range(self) -> Range {
        match self {
            Self::HoverDelay => HOVER_DELAYS,
            Self::GestureDistance => (100.0, 300.0, 100.0),
            Self::PauseDelay => PAUSE_DELAYS,
            Self::CustomHeight => (15.0, 45.0, 1.0),
            Self::CustomPlainHeight => (15.0, 40.0, 1.0),
            Self::NotchX | Self::NotchY => (0.0, 100.0, 0.5),
            Self::FontSize => FONT_SIZES,
            Self::ClosedFontSize => CLOSED_FONT_SIZES,
            Self::OverlayFontSize => (16.0, 48.0, 1.0),
            Self::OverlayBackdrop => (0.0, 100.0, 5.0),
            Self::CoverSize => COVER_SIZES,
            Self::PlayerHeight => PLAYER_HEIGHTS,
            Self::PlayerWidth => PLAYER_WIDTHS,
            Self::BackdropOpacity => (0.0, 100.0, 1.0),
            Self::OutlineWidth => OUTLINE_WIDTHS,
        }
    }

    /// Kelipatan terdekat yang masih di dalam batasnya.
    pub fn snapped(self, value: f64) -> f64 {
        let (min, max, step) = self.range();
        let steps = ((value - min) / step).round();
        // Kelipatan 0,1 tidak bisa ditulis tepat, jadi sisanya dibuang.
        let value = ((min + steps * step) * 1e6).round() / 1e6;
        value.clamp(min, max)
    }

    pub fn describe(self, value: f64) -> String {
        match self {
            Self::HoverDelay => format!("{value:.1} s"),
            Self::PauseDelay => format!("{value:.0} s"),
            Self::OverlayBackdrop | Self::BackdropOpacity | Self::OutlineWidth => {
                format!("{value:.0}%")
            }
            // Tanpa desimal bila nilainya bulat.
            Self::NotchX | Self::NotchY => format!("{value}%"),
            _ => format!("{value:.0} pt"),
        }
    }
}

/// Yang diperlihatkan sebentar di notch setelah pengaturannya diubah.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    Title,
    Level,
}

impl Settings {
    /// `None` bila hasil perubahannya sudah terlihat sendiri.
    pub fn sample_since(&self, old: &Self) -> Option<Sample> {
        let title = |settings: &Self| (settings.peek, settings.peek_style);
        let level = |settings: &Self| {
            let look = [
                settings.hud_gradient,
                settings.hud_glow,
                settings.hud_accent,
                settings.hud_percentage,
                settings.hud_open,
                settings.hud_open_percentage,
            ];
            (look, settings.hud_style)
        };
        if title(self) != title(old) {
            Some(Sample::Title)
        } else if level(self) != level(old) {
            Some(Sample::Level)
        } else {
            None
        }
    }
}
