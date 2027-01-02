//! Bentuk, ukuran, dan susunan isi notch, serta kapan notch membuka dan menutup.
//!
//! Titik asal koordinat di sini berada di tengah tepi atas notch, dan y bertambah ke bawah. Letak notch
//! itu sendiri di layar ada di `Spot`.

mod hover;
mod layout;
mod parts;
mod spot;
#[cfg(test)]
mod tests;

pub use hover::*;
pub use layout::*;
pub use parts::*;
pub use spot::*;

use std::ops::{Add, Sub};
use std::time::Duration;

use crate::settings::{COVER_SIZES, Height, PLAYER_HEIGHTS, PLAYER_WIDTHS};

/// Lebar notch di layar yang tidak punya notch asli.
const DEFAULT_NOTCH_WIDTH: f64 = 185.0;
/// Tinggi notch asli di kebanyakan MacBook.
const DEFAULT_NOTCH_HEIGHT: f64 = 32.0;
/// Dipakai saat menu bar disembunyikan, sehingga tingginya terbaca 0.
const MIN_NOTCH_HEIGHT: f64 = 24.0;

/// Lebar notch yang terbuka.
const OPEN_WIDTH: f64 = 640.0;
/// Radius lengkungan luar di atas dan sudut dalam di bawah.
const OPEN_RADII: (f64, f64) = (19.0, 24.0);
const CLOSED_RADII: (f64, f64) = (6.0, 14.0);
/// Jarak isi dari tepi notch yang terbuka.
const OPEN_PADDING: f64 = OPEN_RADII.0 + 12.0;
const HEADER_GAP: f64 = 8.0;
/// Tinggi rak file, dan pemutar yang paling besar. Bersama header dan jaraknya menjadi 190.
const BODY_HEIGHT: f64 = PLAYER_HEIGHTS.1;
/// Lebar isi notch yang terbuka.
pub const BODY_WIDTH: f64 = PLAYER_WIDTHS.1;
/// Pemutar yang lebih pendek dari ini menjadi ringkas: tombolnya di samping judul.
const FULL_PLAYER: f64 = 112.0;
/// Tinggi isi pemutar yang tidak ringkas, tanpa jarak di antaranya.
const PACKED_PLAYER: f64 = 104.0;
/// Tinggi judul dan artis, masing-masing.
const TITLE_HEIGHT: f64 = 17.0;
const SCRUBBER_HEIGHT: f64 = 14.0;
/// Lebar waktu di kiri dan kanan slider posisi di pemutar yang ringkas.
const TIME_WIDTH: f64 = 44.0;
/// Jarak sampul dari tepi pemutar.
const ART_INSET: f64 = 5.0;
/// Lebar terkecil judul dan tombol di samping sampul.
const MIN_CONTROLS: f64 = 340.0;
/// Sudut sampul di notch yang terbuka dan tertutup. Di sampul yang kecil, sudutnya paling banyak
/// sebagian ini dari sisinya.
const ART_RADII: (f64, f64) = (13.0, 4.0);
const ART_ROUNDNESS: f64 = 0.25;
/// Sudut sampul di dalam notch yang tertutup, sebagai bagian dari sisinya.
const INSIDE_ROUNDNESS: f64 = 0.2;
/// Tinggi pesan saat pemutar tidak bisa ditampilkan.
const MESSAGE_HEIGHT: f64 = 18.0;
const COLUMN_GAP: f64 = 13.0;
const LYRICS_GAP: f64 = 14.0;
const BOTTOM_PADDING: f64 = 12.0;
/// Ukuran dan kepekatan sampul saat lagu dijeda.
const PAUSED_ART: (f64, f32) = (0.85, 0.5);

const TAB: Size = Size::new(46.0, 26.0);
const HEADER_BUTTON: f64 = 30.0;
const HEADER_BUTTON_GAP: f64 = 4.0;
/// Persentase dan gambar baterai.
const BATTERY_WIDTH: f64 = 74.0;
const SLOT_GAP: f64 = 6.0;
/// Tombol pemutar biasa, dan tombol putar yang lebih besar.
pub const BUTTON: Size = Size::new(30.0, 30.0);
pub const PLAY_BUTTON: Size = Size::new(40.0, 40.0);
const SHELF_GAP: f64 = 12.0;
/// Jarak antar kolom, lebar kalender, dan sisi cermin: bila hanya salah satunya yang tampil, dan
/// bila keduanya tampil.
const COLUMNS: [(f64, f64, f64); 2] = [(15.0, 215.0, BODY_HEIGHT), (10.0, 170.0, 125.0)];
const DROP_WIDTH: f64 = 420.0;
const DROP_MARGIN: f64 = 24.0;
/// Lebar slider volume di samping tombolnya.
const VOLUME_WIDTH: f64 = 48.0;
/// Ikon aplikasi pemutar di sudut sampul, dan seberapa jauh ikon itu keluar dari sampul.
const APP_ICON: f64 = 30.0;
const APP_ICON_OFFSET: f64 = 10.0;
/// Sudut latar di belakang setiap objek di notch yang terbuka dan tertutup, dan jarak objeknya dari
/// tepi latar itu.
pub const PAD_RADII: (f64, f64) = (14.0, 8.0);
const PAD_MARGIN: f64 = 4.0;
/// Ukuran terkecilnya di notch yang terbuka, dibanding `APP_ICON`.
const APP_ICON_SCALE: f64 = 0.55;
/// Lebar keterangan di kiri dan kanan notch yang tertutup: status baterai, HUD, dan judul lagu.
const NOTICE_WIDTH: f64 = 126.0;
const HUD_WIDTH: f64 = 92.0;
const TITLE_WIDTH: f64 = 97.0;

/// Baris HUD atau judul lagu di bawah notch yang tertutup.
const ROW_HEIGHT: f64 = 16.0;
const ROW_GAP: f64 = 8.0;
const ROW_PADDING: f64 = 10.0;
const HUD_ICON: f64 = 20.0;
/// Lebar slider HUD di notch yang terbuka, dengan dan tanpa persentase di kanannya.
const HUD_BARS: (f64, f64) = (65.0, 108.0);
const HUD_VALUE: f64 = 35.0;
const HUD_GAP: f64 = 8.0;
const HUD_PADDING: f64 = 10.0;
const HUD_HEIGHT: f64 = 28.0;

/// Selisih tinggi notch dengan sampul dan visualizer di sampingnya.
const CLOSED_INSET: f64 = 12.0;
/// Sisi sampul paling besar di samping lirik yang berada di dalam notch.
const INSIDE_COVER: f64 = 44.0;
/// Jarak sampul dan visualizer dari notch asli.
const CLOSED_GAP: f64 = 7.0;
/// Lebar lirik di bawah notch yang tertutup, paling sedikit dan paling banyak.
const CLOSED_LYRICS_WIDTHS: (f64, f64) = (304.0, 484.0);
const CLOSED_LYRICS_GAP: f64 = 2.0;
const CLOSED_LYRICS_PADDING: f64 = 9.0;
/// Jarak teks lirik dari tepi samping notch yang tertutup.
const CLOSED_LYRICS_MARGIN: f64 = 18.0;
/// Lebar lirik di kiri dan di kanan notch yang tertutup, paling sedikit dan paling banyak.
const LANE_WIDTHS: (f64, f64) = (120.0, 280.0);
/// Jaraknya dari notch asli dan dari sampul.
const LANE_GAP: f64 = 10.0;
/// Jaraknya dari tepi atas dan bawah notch.
const LANE_PADDING: f64 = 4.0;
/// Jarak notch yang tertutup dari ikon aplikasi ini di menu bar.
const ICON_GAP: f64 = 4.0;

/// Ruang di sekeliling notch untuk bayangannya.
const SHADOW: f64 = 20.0;

/// Tinggi keterangan saat lirik tidak ada.
pub const NOTE_HEIGHT: f64 = 18.0;

/// Tinggi daerah di tepi atas layar yang membuka notch yang sedang disembunyikan.
pub const HIDDEN_HEIGHT: f64 = 10.0;

const CLOSE_DELAY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// Satu bagian garis tepi notch, dilanjutkan dari titik terakhir bagian sebelumnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Curve { control: Point, to: Point },
}

impl Segment {
    /// Titik terakhirnya.
    pub fn end(self) -> Point {
        let (Self::Move(to) | Self::Line(to) | Self::Curve { to, .. }) = self;
        to
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn centered(x: f64, y: f64, side: f64) -> Self {
        Self::new(x - side / 2.0, y - side / 2.0, side, side)
    }

    fn scaled(self, scale: f64) -> Self {
        let (x, y) = (self.x + self.width / 2.0, self.y + self.height / 2.0);
        Self::centered(x, y, self.width * scale)
    }

    fn grown(self, margin: f64) -> Self {
        Self::new(
            self.x - margin,
            self.y - margin,
            self.width + 2.0 * margin,
            self.height + 2.0 * margin,
        )
    }

    /// Kotak terkecil yang memuat keduanya.
    fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self::new(x, y, right - x, bottom - y)
    }

    /// Kotak yang kosong tidak memuat titik apa pun.
    pub fn contains(self, point: Point) -> bool {
        self.width > 0.0
            && self.height > 0.0
            && (self.x..=self.x + self.width).contains(&point.x)
            && (self.y..=self.y + self.height).contains(&point.y)
    }
}

/// Ukuran notch asli. `sides` adalah lebar menu bar di kiri dan kanan notch, dan `inset` tinggi
/// notch; semuanya 0 di layar tanpa notch, yang memakai lebar bawaan dan tinggi menu bar.
pub fn notch_size(screen_width: f64, sides: (f64, f64), inset: f64, menu_bar: f64) -> Size {
    if inset > 0.0 && sides.0 > 0.0 && sides.1 > 0.0 {
        Size::new(screen_width - sides.0 - sides.1, inset)
    } else {
        Size::new(DEFAULT_NOTCH_WIDTH, menu_bar.max(MIN_NOTCH_HEIGHT))
    }
}

/// Ukuran notch yang tertutup menurut pilihan pengguna. `real` berarti layarnya punya notch asli.
pub fn closed_size(
    notch: Size,
    real: bool,
    menu_bar: f64,
    (height, custom): (Height, f64),
) -> Size {
    let height = match height {
        Height::Notch if real => notch.height,
        Height::Notch => DEFAULT_NOTCH_HEIGHT,
        Height::MenuBar => menu_bar.max(MIN_NOTCH_HEIGHT),
        Height::Custom => custom,
    };
    Size::new(notch.width, height)
}

/// Bagian atas notch yang terbuka.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Body {
    /// Pesan satu baris, karena tidak ada lagu yang bisa ditampilkan.
    Message,
    /// Pesan yang sama di samping kalender atau cermin.
    Columns,
    Player {
        playing: bool,
    },
    Shelf,
}

/// Yang dipilih di kiri atas notch yang terbuka.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab {
    #[default]
    Player,
    Shelf,
}

/// Ukuran yang cukup untuk notch terbuka dengan lirik setinggi `lyrics`, dan untuk notch tertutup
/// dengan lirik di sampingnya. Lebarnya genap, supaya pembulatan jendela tidak melebihi isinya.
pub fn largest_size(notch: Size, lyrics: f64) -> Size {
    let open = Layout::open(
        notch,
        Body::Player { playing: true },
        Columns::new(notch, Sizes::LARGEST, false, false),
        lyrics,
    );
    let lane = Lane {
        width: LANE_WIDTHS.1,
        height: 0.0,
        song: true,
    };
    let closed = Layout::closed(notch, Sides::Lyrics(lane), Below::Nothing);
    let half = open.width.max(closed.width) / 2.0;
    Size::new(2.0 * half.ceil(), open.height)
}

/// Ukuran yang cukup untuk notch paling besar itu dan bayangannya, kecuali di atasnya.
pub fn window_size(notch: Size, lyrics: f64) -> Size {
    let Size { width, height } = largest_size(notch, lyrics);
    Size::new(width + 2.0 * SHADOW, (height + SHADOW).ceil())
}
