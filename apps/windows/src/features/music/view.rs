//! Isi notch yang terbuka selain sampul dan lirik: judul, slider posisi, dan tombol pemutar.

use notch_tail_core::features::hud::{Icon, volume_icon};
use notch_tail_core::notch::geometry::{self, Point, Rect, Size, split_volume};
use notch_tail_core::utils::time;
use windows::core::Result;

use crate::components::button::{Button, ICON_SIZE, Ink, icons};
use crate::components::scrubber::Scrubber;
use crate::features::music::{Playback, Repeat};
use crate::notch::Action;
use crate::settings::{Control, Settings, SliderColor};
use crate::utils::drawing::{Canvas, Font, Paint, WHITE, Writer};

const PLAY_ICON_SIZE: f64 = 24.0;
pub const TITLE: Font = Font::Bold(13.0);
pub const ARTIST: Font = Font::Regular(13.0);
const DIGITS: Font = Font::Regular(10.5);
pub const GRAY: Paint = Paint::gray(1.0, 0.65);

/// Slider yang bisa digeser di notch yang terbuka.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slider {
    /// Volume atau kecerahan di HUD.
    Level,
    Position,
    Volume,
}

/// Yang sedang dilakukan pengguna di notch.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub mouse: Point,
    /// Slider yang sedang digeser, dan nilai yang dituju.
    pub dragged: Option<(Slider, i64)>,
    /// Slider volume di samping tombolnya sedang terbuka.
    pub volume_open: bool,
}

impl Touch {
    fn dragged(self, wanted: Slider) -> Option<i64> {
        let (slider, value) = self.dragged?;
        (slider == wanted).then_some(value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    /// Judul dan artis, yang digambar pemiliknya karena bisa bergulir. Kosong di tema yang tidak
    /// menampilkannya, seperti waktu dan slider posisinya.
    pub titles: Vec<(Rect, String)>,
    /// Sampulnya, yang membuka aplikasi pemutarnya bila diklik.
    pub cover: Rect,
    elapsed: (Rect, String),
    /// Kosong bila durasinya tidak diketahui.
    total: (Rect, String),
    /// Warna artis dan waktu.
    pub tint: Paint,
    /// `None` bila durasinya tidak diketahui.
    scrubber: Option<Scrubber>,
    /// Durasi lagunya, bila posisinya bisa dipindah.
    seekable: Option<i64>,
    volume: Option<Scrubber>,
    pub buttons: Vec<Button<Action>>,
    /// Latarnya, di tema yang hanya gelap di belakang objek.
    pub pad: Rect,
}

impl PlayerView {
    /// `tint` adalah warna dari sampul, dan `accent` warna aksen bila pengguna belum memilih sendiri.
    pub fn new(
        parts: geometry::Player,
        settings: &Settings,
        song: &Playback,
        tint: [f64; 3],
        accent: Paint,
        touch: Touch,
    ) -> Self {
        let dragged = touch.dragged(Slider::Position);
        let duration = song.track.duration_ms;
        let artwork = Paint::new(tint, 1.0);
        let mut position = dragged.unwrap_or_else(|| song.position_ms());
        if duration > 0 {
            position = position.min(duration);
        }
        let slider = match settings.slider_color {
            SliderColor::White => WHITE,
            SliderColor::Artwork => artwork,
            SliderColor::Accent => settings.accent.map_or(accent, Paint::from),
        };
        let has_titles = parts.has_titles();
        let known = duration > 0 && has_titles;
        let clock = |shown, ms| {
            if shown {
                time::clock(ms)
            } else {
                String::new()
            }
        };
        let titles = [
            (parts.title, song.track.name.clone()),
            (parts.artist, song.track.artist.clone()),
        ];
        let volume_open = touch.volume_open && song.volume.is_some();
        let controls = parts.controls(settings.controls, volume_open);
        let (buttons, volume) = buttons(controls, song, touch);
        Self {
            titles: if has_titles {
                titles.into()
            } else {
                Vec::new()
            },
            cover: parts.art,
            elapsed: (parts.elapsed, clock(has_titles, position)),
            total: (parts.total, clock(known, duration)),
            tint: if settings.tint { artwork } else { GRAY },
            scrubber: known
                .then(|| Scrubber::new(parts.scrubber, position, duration, dragged, slider)),
            seekable: (known && song.supports(Control::Back)).then_some(duration),
            volume,
            buttons,
            pad: parts.pad(controls),
        }
    }

    /// Slider yang bisa digeser, letaknya, dan nilai terbesarnya.
    pub fn sliders(&self) -> impl Iterator<Item = (Slider, Rect, i64)> {
        let position = self.scrubber.zip(self.seekable);
        let position = position.map(|(slider, most)| (Slider::Position, slider.area, most));
        let volume = self.volume.map(|slider| (Slider::Volume, slider.area, 100));
        position.into_iter().chain(volume)
    }

    pub fn draw(&self, canvas: &Canvas, writer: &Writer) -> Result<()> {
        let (rect, text) = &self.elapsed;
        let text = writer.line(text, DIGITS)?;
        let at = Point::new(rect.x, middle(*rect, text.size));
        canvas.write(&text, at, self.tint);
        let (rect, text) = &self.total;
        let text = writer.line(text, DIGITS)?;
        let left = rect.x + rect.width - text.size.width;
        canvas.write(&text, Point::new(left, middle(*rect, text.size)), self.tint);
        for scrubber in [&self.scrubber, &self.volume].into_iter().flatten() {
            scrubber.draw(canvas);
        }
        for button in &self.buttons {
            button.draw(canvas, writer)?;
        }
        Ok(())
    }
}

/// Tepi atas teks yang berada di tengah `rect`.
fn middle(rect: Rect, text: Size) -> f64 {
    rect.y + (rect.height - text.height) / 2.0
}

/// Semua tombol di tempatnya, dan slider volume bila sedang terbuka.
fn buttons(
    (controls, slots): ([Control; 5], [Rect; 5]),
    song: &Playback,
    touch: Touch,
) -> (Vec<Button<Action>>, Option<Scrubber>) {
    let volume = song.volume.filter(|_| touch.volume_open);
    let mut slider = None;
    let button = |(control, mut rect): (Control, Rect)| {
        if let (Control::Volume, Some(volume)) = (control, volume) {
            let (button, area) = split_volume(rect);
            rect = button;
            let dragged = touch.dragged(Slider::Volume);
            slider = Some(Scrubber::new(area, volume, 100, dragged, WHITE));
        }
        let (icon, on) = look(control, song)?;
        Some(Button {
            rect,
            icon,
            size: if control == Control::PlayPause {
                PLAY_ICON_SIZE
            } else {
                ICON_SIZE
            },
            ink: match (song.supports(control), on) {
                (false, _) => Ink::Gray,
                (true, true) => Ink::Red,
                (true, false) => Ink::White,
            },
            action: Action::Control(control),
            hovered: touch.dragged.is_none() && rect.contains(touch.mouse),
        })
    };
    let buttons = controls.into_iter().zip(slots).filter_map(button).collect();
    (buttons, slider)
}

/// Ikon sebuah tombol, dan apakah fungsinya sedang menyala.
fn look(control: Control, song: &Playback) -> Option<(char, bool)> {
    Some(match control {
        Control::Empty => return None,
        Control::Shuffle => (icons::SHUFFLE, song.shuffling),
        Control::Previous => (icons::PREVIOUS, false),
        Control::PlayPause if song.playing => (icons::PAUSE, false),
        Control::PlayPause => (icons::PLAY, false),
        Control::Next => (icons::NEXT, false),
        Control::Repeat if song.repeat == Repeat::One => (icons::REPEAT_ONE, true),
        Control::Repeat => (icons::REPEAT, song.repeat != Repeat::Off),
        Control::Volume => (song.volume.map_or(icons::LOUD, speaker), false),
        Control::Back => (icons::BACK, false),
        Control::Forward => (icons::FORWARD, false),
        Control::Favorite if song.favorite == Some(true) => (icons::FULL_HEART, true),
        Control::Favorite => (icons::HEART, false),
    })
}

fn speaker(volume: i64) -> char {
    match volume_icon(volume) {
        Icon::Muted => icons::MUTED,
        Icon::Quiet => icons::QUIET,
        Icon::Medium => icons::MEDIUM,
        _ => icons::LOUD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::music::Track;
    use crate::settings::{Color, PlayerStyle};
    use notch_tail_core::notch::geometry::{Columns, Size, Sizes};
    use std::time::Instant;

    fn song(duration_ms: i64) -> Playback {
        Playback {
            app: String::new(),
            track: Track {
                id: "1".to_string(),
                name: "晴天".to_string(),
                artist: "周杰伦".to_string(),
                album: String::new(),
                duration_ms,
                artwork_url: String::new(),
            },
            playing: false,
            shuffling: true,
            repeat: Repeat::Off,
            can_repeat_one: true,
            unavailable: vec![Control::Repeat],
            volume: None,
            favorite: None,
            artwork: None,
            read_ms: 65_000,
            read_at: Instant::now(),
        }
    }

    const AWAY: Touch = Touch {
        mouse: Point::new(0.0, 900.0),
        dragged: None,
        volume_open: false,
    };

    fn view(song: &Playback, settings: &Settings, touch: Touch) -> PlayerView {
        let sizes = Sizes::LARGEST.with_style(Some(settings.player_style));
        let parts = Columns::new(Size::new(185.0, 32.0), sizes, false, false).parts();
        let accent = Paint::from(Color(0, 0, 255));
        PlayerView::new(parts, settings, song, [1.0; 3], accent, touch)
    }

    #[test]
    fn a_song_without_duration_has_no_scrubber() {
        let settings = Settings::default();
        let live = view(&song(0), &settings, AWAY);
        assert!(live.scrubber.is_none() && live.sliders().next().is_none());
        assert_eq!(live.elapsed.1, "1:05");
        assert_eq!(live.total.1, "");
        let usual = view(&song(269_000), &settings, AWAY);
        assert!(usual.sliders().next().is_some());
        assert_eq!(usual.total.1, "4:29");
    }

    #[test]
    fn a_theme_without_titles_does_not_follow_the_time() {
        for player_style in [PlayerStyle::Buttons, PlayerStyle::Around] {
            let settings = Settings {
                player_style,
                ..Settings::default()
            };
            let earlier = view(&song(269_000), &settings, AWAY);
            assert_eq!(earlier.sliders().next(), None);
            assert_eq!(earlier.buttons.len(), 5);
            let later = Playback {
                read_ms: 90_000,
                ..song(269_000)
            };
            // Jadi tidak ada yang digambar lagi setiap detik.
            assert_eq!(view(&later, &settings, AWAY), earlier);
        }
    }

    #[test]
    fn time_follows_the_slider_while_it_is_dragged() {
        let touch = Touch {
            dragged: Some((Slider::Position, 120_000)),
            ..AWAY
        };
        let dragged = view(&song(269_000), &Settings::default(), touch);
        assert_eq!(dragged.elapsed.1, "2:00");
    }

    #[test]
    fn the_volume_slider_opens_only_when_the_player_has_a_volume() {
        let mut settings = Settings::default();
        settings.controls[4] = Control::Volume;
        let touch = Touch {
            volume_open: true,
            ..AWAY
        };
        let sliders = |volume, touch| {
            let song = Playback {
                volume,
                ..song(269_000)
            };
            let view = view(&song, &settings, touch);
            let sliders: Vec<_> = view.sliders().map(|(slider, ..)| slider).collect();
            let last = view.buttons.last().unwrap();
            (sliders, last.icon, last.is_enabled())
        };
        let (position, both) = (vec![Slider::Position], [Slider::Position, Slider::Volume]);
        assert_eq!(sliders(None, touch), (position.clone(), icons::LOUD, false));
        assert_eq!(sliders(Some(20), AWAY), (position, icons::QUIET, true));
        assert_eq!(sliders(Some(0), touch), (both.to_vec(), icons::MUTED, true));
    }

    #[test]
    fn buttons_show_their_state() {
        let view = view(&song(269_000), &Settings::default(), AWAY);
        let ink = |control| {
            let mut buttons = view.buttons.iter();
            let button = buttons.find(|button| button.action == Action::Control(control));
            button.map(|button| button.ink)
        };
        assert_eq!(ink(Control::Shuffle), Some(Ink::Red), "menyala");
        assert_eq!(ink(Control::Repeat), Some(Ink::Gray), "tidak didukung");
        assert_eq!(ink(Control::PlayPause), Some(Ink::White));
        assert_eq!(ink(Control::Volume), None, "tidak dipasang");
    }
}
