//! Isi notch yang terbuka selain sampul dan lirik: judul, slider posisi, dan tombol pemutar.

use notch_tail_core::notch::geometry::{self, Point, Rect, Size};
use notch_tail_core::utils::time;
use windows::core::Result;

use crate::components::button::{Button, ICON_SIZE, Ink, icons};
use crate::components::scrubber::Scrubber;
use crate::features::music::{Playback, Repeat};
use crate::notch::Action;
use crate::settings::{Control, Settings, SliderColor};
use crate::utils::drawing::{Canvas, Font, Paint, WHITE, Writer};

const PLAY_ICON_SIZE: f64 = 24.0;
const BUTTON: Size = Size::new(30.0, 30.0);
const PLAY_BUTTON: Size = Size::new(40.0, 40.0);
const TITLE: Font = Font::Bold(13.0);
const ARTIST: Font = Font::Regular(13.0);
const DIGITS: Font = Font::Regular(10.5);
pub const GRAY: Paint = Paint::gray(1.0, 0.65);

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerView {
    title: (Rect, String),
    artist: (Rect, String),
    elapsed: (Rect, String),
    /// Kosong bila durasinya tidak diketahui.
    total: (Rect, String),
    /// Warna artis dan waktu.
    tint: Paint,
    /// `None` bila durasinya tidak diketahui.
    scrubber: Option<Scrubber>,
    /// Durasi lagunya, bila posisinya bisa dipindah.
    seekable: Option<i64>,
    pub buttons: Vec<Button<Action>>,
}

impl PlayerView {
    /// `tint` adalah warna dari sampul, `accent` warna aksen bila pengguna belum memilih sendiri, dan
    /// `dragged` posisi yang sedang dituju slider.
    pub fn new(
        column: Rect,
        settings: &Settings,
        song: &Playback,
        tint: [f64; 3],
        accent: Paint,
        dragged: Option<i64>,
        mouse: Point,
    ) -> Self {
        let parts = geometry::Player::new(column);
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
        let known = duration > 0;
        Self {
            title: (parts.title, song.track.name.clone()),
            artist: (parts.artist, song.track.artist.clone()),
            elapsed: (parts.elapsed, time::clock(position)),
            total: (
                parts.total,
                if known {
                    time::clock(duration)
                } else {
                    String::new()
                },
            ),
            tint: if settings.tint { artwork } else { GRAY },
            scrubber: known
                .then(|| Scrubber::new(parts.scrubber, position, duration, dragged, slider)),
            seekable: (known && song.supports(Control::Back)).then_some(duration),
            buttons: buttons(parts, settings.controls, song, mouse, dragged.is_some()),
        }
    }

    /// Letak slider posisi dan durasi lagunya, bila bisa digeser.
    pub fn slider(&self) -> Option<(Rect, i64)> {
        Some((self.scrubber?.area, self.seekable?))
    }

    pub fn draw(&self, canvas: &Canvas, writer: &Writer) -> Result<()> {
        for ((rect, text), font, paint) in [
            (&self.title, TITLE, WHITE),
            (&self.artist, ARTIST, self.tint),
            (&self.elapsed, DIGITS, self.tint),
        ] {
            let text = writer.cut(text, font, rect.width)?;
            canvas.write(&text, Point::new(rect.x, middle(*rect, text.size)), paint);
        }
        let (rect, text) = &self.total;
        let text = writer.line(text, DIGITS)?;
        let left = rect.x + rect.width - text.size.width;
        canvas.write(&text, Point::new(left, middle(*rect, text.size)), self.tint);
        if let Some(scrubber) = &self.scrubber {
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

fn buttons(
    parts: geometry::Player,
    controls: [Control; 5],
    song: &Playback,
    mouse: Point,
    dragging: bool,
) -> Vec<Button<Action>> {
    let size = |control| match control {
        Control::PlayPause => PLAY_BUTTON,
        _ => BUTTON,
    };
    let slots = parts.slots(controls.map(size));
    let button = |(control, rect): (Control, Rect)| {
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
            hovered: !dragging && rect.contains(mouse),
        })
    };
    controls.into_iter().zip(slots).filter_map(button).collect()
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
        Control::Volume => (icons::VOLUME, false),
        Control::Back => (icons::BACK, false),
        Control::Forward => (icons::FORWARD, false),
        Control::Favorite => (icons::HEART, song.favorite == Some(true)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::music::Track;
    use crate::settings::Color;
    use notch_tail_core::notch::geometry::{Columns, Size};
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

    fn view(song: &Playback, dragged: Option<i64>) -> PlayerView {
        let column = Columns::new(Size::new(185.0, 32.0), false, false).player;
        let outside = Point::new(0.0, 900.0);
        PlayerView::new(
            column,
            &Settings::default(),
            song,
            [1.0; 3],
            Paint::from(Color(0, 0, 255)),
            dragged,
            outside,
        )
    }

    #[test]
    fn a_song_without_duration_has_no_scrubber() {
        let live = view(&song(0), None);
        assert!(live.scrubber.is_none() && live.slider().is_none());
        assert_eq!(live.elapsed.1, "1:05");
        assert_eq!(live.total.1, "");
        let usual = view(&song(269_000), None);
        assert!(usual.slider().is_some());
        assert_eq!(usual.total.1, "4:29");
    }

    #[test]
    fn time_follows_the_slider_while_it_is_dragged() {
        let dragged = view(&song(269_000), Some(120_000));
        assert_eq!(dragged.elapsed.1, "2:00");
    }

    #[test]
    fn buttons_show_their_state() {
        let view = view(&song(269_000), None);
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
