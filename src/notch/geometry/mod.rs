//! Bentuk, ukuran, dan susunan isi notch, serta kapan notch membuka dan menutup.
//!
//! Titik asal koordinat di sini berada di tengah tepi atas layar, dan y bertambah ke bawah.

mod hover;
mod layout;
mod parts;
#[cfg(test)]
mod tests;

pub use hover::*;
pub use layout::*;
pub use parts::*;

use std::time::Duration;

use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::settings::Height;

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
/// Tinggi pemutar atau rak file. Bersama header dan jaraknya menjadi 190.
const BODY_HEIGHT: f64 = 138.0;
/// Jarak sampul dari tepi pemutar.
const ART_INSET: f64 = 5.0;
/// Tinggi pesan saat pemutar tidak bisa ditampilkan.
const MESSAGE_HEIGHT: f64 = 18.0;
const COLUMN_GAP: f64 = 13.0;
const LYRICS_GAP: f64 = 14.0;
const BOTTOM_PADDING: f64 = 12.0;
/// Ukuran dan kepekatan sampul saat lagu dijeda.
const PAUSED_ART: (f64, f32) = (0.85, 0.5);

const TAB: NSSize = NSSize::new(46.0, 26.0);
const HEADER_BUTTON: f64 = 30.0;
const HEADER_BUTTON_GAP: f64 = 4.0;
/// Persentase dan gambar baterai.
const BATTERY_WIDTH: f64 = 74.0;
const SLOT_GAP: f64 = 6.0;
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
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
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

    pub fn contains(self, point: NSPoint) -> bool {
        (self.x..=self.x + self.width).contains(&point.x)
            && (self.y..=self.y + self.height).contains(&point.y)
    }

    /// Letaknya di jendela, yang titik asalnya di kiri bawah.
    pub fn in_window(self, window: NSSize) -> NSRect {
        NSRect::new(
            NSPoint::new(
                window.width / 2.0 + self.x,
                window.height - self.y - self.height,
            ),
            NSSize::new(self.width, self.height),
        )
    }
}

/// Ukuran notch asli. `sides` adalah lebar menu bar di kiri dan kanan notch, dan `inset` tinggi
/// notch; semuanya 0 di layar tanpa notch, yang memakai lebar bawaan dan tinggi menu bar.
pub fn notch_size(screen_width: f64, sides: (f64, f64), inset: f64, menu_bar: f64) -> NSSize {
    if inset > 0.0 && sides.0 > 0.0 && sides.1 > 0.0 {
        NSSize::new(screen_width - sides.0 - sides.1, inset)
    } else {
        NSSize::new(DEFAULT_NOTCH_WIDTH, menu_bar.max(MIN_NOTCH_HEIGHT))
    }
}

/// Ukuran notch yang tertutup menurut pilihan pengguna. `real` berarti layarnya punya notch asli.
pub fn closed_size(
    notch: NSSize,
    real: bool,
    menu_bar: f64,
    (height, custom): (Height, f64),
) -> NSSize {
    let height = match height {
        Height::Notch if real => notch.height,
        Height::Notch => DEFAULT_NOTCH_HEIGHT,
        Height::MenuBar => menu_bar.max(MIN_NOTCH_HEIGHT),
        Height::Custom => custom,
    };
    NSSize::new(notch.width, height)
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

/// Jendela yang muat untuk notch terbuka dengan lirik setinggi `lyrics`, dan untuk notch tertutup
/// dengan lirik di sampingnya. Menempel di tengah atas layar.
pub fn window_frame(screen: NSRect, notch: NSSize, lyrics: f64) -> NSRect {
    let open = Layout::open(notch, Body::Player { playing: true }, lyrics);
    let lane = Lane {
        width: LANE_WIDTHS.1,
        height: 0.0,
        song: true,
    };
    let closed = Layout::closed(notch, Sides::Lyrics(lane), Below::Nothing);
    let size = NSSize::new(
        open.width.max(closed.width) + 2.0 * SHADOW,
        (open.height + SHADOW).ceil(),
    );
    let origin = NSPoint::new(
        screen.origin.x + (screen.size.width - size.width) / 2.0,
        screen.origin.y + screen.size.height - size.height,
    );
    NSRect::new(origin, size)
}

/// Titik di layar dalam koordinat modul ini.
pub fn from_screen(point: NSPoint, screen: NSRect) -> NSPoint {
    NSPoint::new(
        point.x - screen.origin.x - screen.size.width / 2.0,
        screen.origin.y + screen.size.height - point.y,
    )
}
