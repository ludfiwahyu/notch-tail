//! Lirik yang dilepas dari notch dan melayang di atas aplikasi lain: kapan tampil, seberapa besar, dan
//! di mana letaknya.
//!
//! `y` bertambah ke bawah. Letak di layar memakai satuan layar, dan yang lain memakai poin.

use std::mem;
use std::time::{Duration, Instant};

use super::layout::Style;
use super::{Content, GAP_DELAY, now as content_now, sample};
use crate::features::music::sync::State;
use crate::notch::geometry::{Point, Rect, Size};
use crate::settings::Settings;
use crate::utils::time::Linger;

/// Jarak teks dari tepi latarnya.
pub const PADDING: Size = Size::new(22.0, 12.0);
pub const CORNER_RADIUS: f64 = 16.0;
/// Lebar teks paling sedikit dan paling banyak.
const WIDTHS: (f64, f64) = (160.0, 860.0);
/// Lebar latar yang paling lebar. Jendelanya selalu selebar ini, supaya latarnya bisa melebar dengan
/// halus di dalamnya.
pub const WIDEST: f64 = WIDTHS.1 + 2.0 * PADDING.width;
/// Jarak dari tepi layar.
const MARGIN: f64 = 12.0;
/// Jarak dari tepi atas sebelum pertama kali dipindahkan. Di sana tidak menutupi jendela pengaturan,
/// yang terbuka di bawah notch.
const FIRST_TOP: f64 = 60.0;
/// Bayangan teks, supaya tetap terbaca tanpa latar: lebar kaburnya dan kepekatannya.
pub const SHADOW: (f64, f64) = (3.0, 0.8);
/// Kepekatannya selama akan kembali ke notch bila dilepas.
pub const RETURNING_OPACITY: f64 = 0.45;

/// Layar tempat liriknya melayang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Bagian yang tidak tertutup bilah milik sistem.
    pub area: Rect,
    /// Satuan layar per poin.
    pub scale: f64,
}

/// Yang harus tampil di satu tick.
#[derive(Debug)]
pub struct Moment {
    pub content: Content,
    /// Bagian baris sekarang yang sudah dinyanyikan.
    pub progress: f64,
    pub visible: bool,
    /// Lagunya baru saja berganti, jadi lebarnya dihitung dari awal.
    pub new_song: bool,
}

/// Keadaan lirik yang melayang.
#[derive(Default)]
pub struct Floating {
    /// Ukuran latarnya.
    size: Size,
    /// Titik tengah atas latarnya di layar.
    top: Point,
    /// Jarak kursor dari titik itu selama diseret.
    grab: Option<Point>,
    playing: Linger,
    singing: Linger,
    song: String,
}

impl Floating {
    pub fn size(&self) -> Size {
        self.size
    }

    pub fn top(&self) -> Point {
        self.top
    }

    pub fn is_dragged(&self) -> bool {
        self.grab.is_some()
    }

    /// Dipanggil tiap tick. `preview` menampilkannya walaupun tidak ada lagu, dan `hidden`
    /// menyembunyikannya di layar penuh. `still` berarti barisnya berganti tanpa bergulir.
    pub fn follow(
        &mut self,
        state: &State,
        settings: &Settings,
        (preview, hidden): (bool, bool),
        still: bool,
        now: Instant,
    ) -> Moment {
        let song = state.playback();
        let id = song.map_or("", |song| &song.track.id);
        let new_song = self.song != id;
        if new_song {
            self.song = id.to_string();
        }
        let next_lines = settings.next_lines;
        let (mut content, progress) = content_now(state, settings, next_lines, still);
        if preview && content.lines.is_empty() {
            content = sample(settings, next_lines);
        }
        let playing = song.is_some_and(|song| song.playing);
        let delay = Duration::from_secs_f64(settings.pause_delay);
        let playing = self.playing.update(playing, delay, now);
        let singing = !content.lines.is_empty();
        let singing = self.singing.update(singing, GAP_DELAY, now);
        let wanted = self.is_dragged() || preview || (playing && singing && !hidden);
        Moment {
            content,
            progress,
            visible: settings.overlay && wanted,
            new_song,
        }
    }

    /// Menyesuaikan latar dengan teks setinggi `height` yang baris paling lebarnya `widest`.
    /// Mengembalikan `true` bila ukurannya berubah.
    pub fn fit(&mut self, widest: f64, height: f64, screen: Screen) -> bool {
        let room = room(screen);
        let width = ((widest / 2.0).ceil() * 2.0).clamp(WIDTHS.0.min(room), room);
        let size = Size::new(width + 2.0 * PADDING.width, height + 2.0 * PADDING.height);
        mem::replace(&mut self.size, size) != size
    }

    /// Kembali ke letak pilihan pengguna, kecuali selama diseret. `near` mencari layar yang paling
    /// dekat dengan sebuah titik.
    pub fn settle(&mut self, position: Option<Point>, near: impl Fn(Point) -> Screen) {
        if !self.is_dragged() {
            let top = position.unwrap_or_else(|| first_position(near(self.top)));
            self.move_to(top, near(top));
        }
    }

    /// Diseret oleh kursor di titik itu. `visible` berarti latarnya sudah terlihat.
    pub fn drag(&mut self, mouse: Point, visible: bool, screen: Screen) {
        let scale = screen.scale;
        let grab = self.grab.unwrap_or_else(|| {
            if visible && self.frame(scale).contains(mouse) {
                let (x, y) = (mouse.x - self.top.x, mouse.y - self.top.y);
                Point::new(x / scale, y / scale)
            } else {
                // Baru dilepas dari notch, jadi langsung berada di bawah kursor.
                Point::new(0.0, self.size.height / 2.0)
            }
        });
        self.grab = Some(grab);
        self.top = Point::new(mouse.x - grab.x * scale, mouse.y - grab.y * scale);
    }

    /// Selesai diseret. Mengembalikan letaknya yang seluruhnya terlihat di layar.
    pub fn drop(&mut self, near: impl Fn(Point) -> Screen) -> Point {
        self.grab = None;
        self.move_to(self.top, near(self.top));
        self.top
    }

    /// Latarnya di layar.
    pub fn frame(&self, scale: f64) -> Rect {
        let (width, height) = (self.size.width * scale, self.size.height * scale);
        Rect::new(self.top.x - width / 2.0, self.top.y, width, height)
    }

    fn move_to(&mut self, top: Point, screen: Screen) {
        self.top = clamped(top, self.size, screen);
    }
}

/// Gaya teksnya di `screen`. `pixels` adalah piksel per poin di sana.
pub fn style(settings: &Settings, screen: Screen, still: bool, pixels: f64) -> Style {
    let (size, next_lines) = (settings.overlay_font_size, settings.next_lines);
    Style::new(settings, size, room(screen), next_lines, still, pixels)
}

/// Lebar teks yang muat di `screen`.
fn room(Screen { area, scale }: Screen) -> f64 {
    WIDTHS
        .1
        .min(area.width / scale - 2.0 * (PADDING.width + MARGIN))
}

/// Titik tengah atas yang membuat latar seukuran `size` seluruhnya berada di `screen`.
fn clamped(top: Point, size: Size, Screen { area, scale }: Screen) -> Point {
    let half = (size.width / 2.0 + MARGIN) * scale;
    let (left, right) = (area.x + half, area.x + area.width - half);
    let high = area.y + MARGIN * scale;
    let low = area.y + area.height - (size.height + MARGIN) * scale;
    Point::new(
        top.x.min(right).max(left),
        // Bila tidak muat, yang terpotong bagian bawahnya.
        top.y.min(low).max(high),
    )
}

/// Di bawah notch, di tengah layar.
fn first_position(Screen { area, scale }: Screen) -> Point {
    Point::new(area.x + area.width / 2.0, area.y + FIRST_TOP * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: Screen = Screen {
        area: Rect::new(0.0, 37.0, 1512.0, 865.0),
        scale: 1.0,
    };
    const MONITOR: Screen = Screen {
        area: Rect::new(-3840.0, 0.0, 3840.0, 2080.0),
        scale: 2.0,
    };
    const SIZE: Size = Size::new(400.0, 100.0);

    fn near(point: Point) -> Screen {
        if point.x < 0.0 { MONITOR } else { LAPTOP }
    }

    fn floating() -> Floating {
        Floating {
            size: SIZE,
            ..Floating::default()
        }
    }

    #[test]
    fn stays_fully_visible_on_the_nearest_screen() {
        for (x, y) in [
            (700.0, 500.0),
            (-5_000.0, 9_000.0),
            (5_000.0, -100.0),
            (-10.0, 60.0),
        ] {
            let point = Point::new(x, y);
            let screen = near(point);
            let mut floating = floating();
            floating.settle(Some(point), near);
            let (frame, area) = (floating.frame(screen.scale), screen.area);
            assert!(frame.x >= area.x && frame.y >= area.y);
            assert!(frame.x + frame.width <= area.x + area.width);
            assert!(frame.y + frame.height <= area.y + area.height);
        }
        let inside = Point::new(700.0, 500.0);
        assert_eq!(clamped(inside, SIZE, LAPTOP), inside, "tidak digeser");
    }

    #[test]
    fn first_appears_below_the_notch() {
        let mut floating = floating();
        floating.settle(None, near);
        assert_eq!(floating.top(), Point::new(756.0, 97.0));
    }

    #[test]
    fn lyrics_pulled_out_of_the_notch_hang_from_the_cursor() {
        let mut floating = floating();
        floating.drag(Point::new(700.0, 300.0), false, LAPTOP);
        assert_eq!(floating.top(), Point::new(700.0, 250.0));
        floating.settle(Some(Point::new(100.0, 100.0)), near);
        assert_eq!(floating.top(), Point::new(700.0, 250.0), "masih diseret");
    }

    #[test]
    fn the_grabbed_spot_stays_under_the_cursor_at_any_scale() {
        let mut floating = floating();
        floating.settle(Some(Point::new(700.0, 300.0)), near);
        floating.drag(Point::new(750.0, 310.0), true, LAPTOP);
        assert_eq!(floating.top(), Point::new(700.0, 300.0), "belum bergeser");
        floating.drag(Point::new(-1000.0, 500.0), true, MONITOR);
        assert_eq!(floating.top(), Point::new(-1100.0, 480.0));
        assert_eq!(floating.drop(near), Point::new(-1100.0, 480.0));
        assert!(!floating.is_dragged());
    }

    #[test]
    fn the_background_follows_the_widest_line() {
        let mut floating = Floating::default();
        assert!(floating.fit(301.0, 60.0, LAPTOP));
        assert_eq!(floating.size(), Size::new(302.0 + 44.0, 84.0));
        assert!(!floating.fit(302.0, 60.0, LAPTOP), "tidak berubah");
        floating.fit(10.0, 60.0, LAPTOP);
        assert_eq!(floating.size().width, WIDTHS.0 + 44.0, "paling sempit");
        floating.fit(5_000.0, 60.0, LAPTOP);
        assert_eq!(floating.size().width, WIDEST, "paling lebar");
        let small = Screen {
            area: Rect::new(0.0, 0.0, 800.0, 600.0),
            scale: 2.0,
        };
        floating.fit(5_000.0, 60.0, small);
        assert_eq!(floating.size().width, 400.0 - 2.0 * MARGIN);
    }

    #[test]
    fn only_visible_when_wanted() {
        let now = Instant::now();
        let state = State::default();
        let mut settings = Settings::default();
        let shows = |settings: &Settings, looks| {
            let mut floating = Floating::default();
            floating.follow(&state, settings, looks, true, now).visible
        };
        assert!(!shows(&settings, (true, false)), "liriknya di notch");
        settings.overlay = true;
        assert!(!shows(&settings, (false, false)), "tidak ada lagu");
        assert!(shows(&settings, (true, false)), "contoh");
        assert!(shows(&settings, (true, true)), "contoh di layar penuh");
    }
}
