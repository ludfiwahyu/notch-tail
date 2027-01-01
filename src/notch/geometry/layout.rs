//! Bentuk notch yang tertutup dan yang terbuka.

use std::ptr;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::*;

/// Yang tampil di kiri dan kanan notch yang tertutup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sides {
    Empty,
    /// Sampul dan visualizer.
    Song,
    /// Wajah kecil di tempat visualizer.
    Face,
    /// Keterangan sesaat, misalnya pengisi daya baru dipasang.
    Notice,
    /// Volume atau kecerahan yang baru diubah.
    Hud,
    /// Sampul dan visualizer, dengan judul dan artis di antaranya.
    Title,
    /// Baris yang sedang dinyanyikan di kiri, dan baris berikutnya di kanan.
    Lyrics(Lane),
}

/// Tempat lirik di samping notch. Lebarnya sama di kiri dan kanan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub width: f64,
    pub height: f64,
    /// Sampul dan visualizer ikut tampil di luarnya.
    pub song: bool,
}

/// Ukuran lirik di bawah notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub width: f64,
    pub height: f64,
}

impl Sides {
    fn has_song(self) -> bool {
        match self {
            Self::Song | Self::Title => true,
            Self::Lyrics(lane) => lane.song,
            Self::Empty | Self::Face | Self::Notice | Self::Hud => false,
        }
    }
}

/// Yang tampil di bawah notch yang tertutup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Below {
    #[default]
    Nothing,
    Lyrics(Block),
    /// HUD atau judul lagu.
    Row,
}

/// Bagian yang berubah saat notch membuka, menutup, atau menampilkan lirik.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub open: bool,
    /// Sudut notch yang terbuka lebih besar.
    pub big_corners: bool,
    /// 0 bila tidak ada lagu yang ditampilkan.
    pub art_opacity: f32,
    /// Termasuk lengkungan luar di kiri dan kanan atas.
    pub width: f64,
    pub height: f64,
    pub art: Rect,
    pub app_icon: Rect,
    /// Visualizer atau wajah. Hanya tampil di notch yang tertutup.
    pub bars: Rect,
    pub sides: Sides,
    pub below: Below,
    /// Tinggi bagian yang sejajar dengan notch asli.
    pub strip: f64,
    /// Tempat lirik, atau keterangan penggantinya. Kosong bila tidak ada.
    pub lyrics: Rect,
    /// Tempat baris berikutnya di kanan notch yang tertutup.
    pub next: Rect,
}

impl Layout {
    pub fn closed(notch: NSSize, sides: Sides, below: Below) -> Self {
        let side = (notch.height - CLOSED_INSET).max(0.0);
        // Lirik di samping notch bisa lebih tinggi daripada notch-nya.
        let strip = match sides {
            Sides::Lyrics(lane) => notch.height.max(lane.height + 2.0 * LANE_PADDING),
            _ => notch.height,
        };
        let (flare, padding) = CLOSED_RADII;
        let mut width = notch.width
            + 2.0
                * match sides {
                    Sides::Empty => flare,
                    Sides::Song | Sides::Face => CLOSED_GAP + side + padding,
                    Sides::Title => 2.0 * CLOSED_GAP + TITLE_WIDTH + side + padding,
                    Sides::Notice => CLOSED_GAP + NOTICE_WIDTH + padding,
                    Sides::Hud => CLOSED_GAP + HUD_WIDTH + padding,
                    Sides::Lyrics(lane) => {
                        let song = if lane.song { LANE_GAP + side } else { 0.0 };
                        LANE_GAP + lane.width + song + padding
                    }
                };
        let mut height = strip;
        let (mut lyrics, mut next) = (Rect::default(), Rect::default());
        if let Sides::Lyrics(lane) = sides {
            let inner = notch.width / 2.0 + LANE_GAP;
            let y = (strip - lane.height) / 2.0;
            let at = |x| Rect::new(x, y, lane.width, lane.height);
            (lyrics, next) = (at(-inner - lane.width), at(inner));
        }
        match below {
            Below::Nothing => {}
            Below::Lyrics(block) => {
                width = width.max(block.width + 2.0 * CLOSED_LYRICS_MARGIN);
                let y = strip + CLOSED_LYRICS_GAP;
                lyrics = Rect::new(-block.width / 2.0, y, block.width, block.height);
                height = y + block.height + CLOSED_LYRICS_PADDING;
            }
            Below::Row => height += ROW_GAP + ROW_HEIGHT + ROW_PADDING,
        }
        let edge = width / 2.0 - padding;
        let top = (strip - side) / 2.0;
        let art = Rect::new(-edge, top, side, side);
        Self {
            open: false,
            big_corners: true,
            art_opacity: if sides.has_song() { 1.0 } else { 0.0 },
            width,
            height,
            art,
            app_icon: app_icon(art, side / BODY_HEIGHT),
            bars: Rect::new(edge - side, top, side, side),
            sides,
            below,
            strip,
            lyrics,
            next,
        }
    }

    pub fn open(notch: NSSize, body: Body, lyrics: f64) -> Self {
        let header = Header::new(notch);
        let (body_height, (art_scale, art_opacity)) = match body {
            Body::Message => (MESSAGE_HEIGHT, (1.0, 0.0)),
            Body::Columns => (BODY_HEIGHT, (1.0, 0.0)),
            Body::Player { playing: true } => (BODY_HEIGHT, (1.0, 1.0)),
            Body::Player { playing: false } => (BODY_HEIGHT, PAUSED_ART),
            Body::Shelf => (BODY_HEIGHT, (1.0, 0.0)),
        };
        let bottom = header.body.y + body_height;
        let mut height = bottom + BOTTOM_PADDING;
        if lyrics > 0.0 {
            height += LYRICS_GAP + lyrics;
        }
        let art = Player::new(header.body).art.scaled(art_scale);
        let edge = OPEN_WIDTH / 2.0 - OPEN_PADDING;
        Self {
            open: true,
            big_corners: true,
            art_opacity,
            width: OPEN_WIDTH,
            height,
            art,
            app_icon: app_icon(art, art_scale),
            bars: Self::closed(notch, Sides::Song, Below::Nothing).bars,
            sides: Sides::Empty,
            below: Below::Nothing,
            strip: notch.height,
            lyrics: Rect::new(-edge, bottom + LYRICS_GAP, 2.0 * edge, lyrics),
            next: Rect::default(),
        }
    }

    /// Daerah yang membuka notch saat kursor diam di atasnya. Lirik di bawah notch yang tertutup
    /// tidak termasuk, supaya tetap terbaca saat kursor lewat. HUD termasuk, karena slidernya bisa
    /// digeser.
    pub fn hover_area(self) -> Rect {
        let height = if self.open || self.below == Below::Row {
            self.height
        } else {
            self.strip
        };
        // Kursor di tepi atas layar bisa sedikit melewati tepinya.
        Rect::new(-self.width / 2.0, -1.0, self.width, height + 1.0)
    }

    /// Daerah yang membuka notch saat file dibawa mendekat. Lebih luas, karena notch-nya kecil.
    pub fn drop_area(self) -> Rect {
        let area = self.hover_area();
        if self.open {
            return area;
        }
        let width = area.width.max(DROP_WIDTH);
        Rect::new(-width / 2.0, area.y, width, area.height + DROP_MARGIN)
    }

    /// Baris di bawah notch yang tertutup.
    pub fn row(self) -> Rect {
        let edge = self.width / 2.0 - CLOSED_RADII.1;
        let y = self.height - ROW_PADDING - ROW_HEIGHT;
        Rect::new(4.0 - edge, y, 2.0 * edge - 12.0, ROW_HEIGHT)
    }

    /// Keterangan di tempat lirik.
    pub fn note(self) -> Rect {
        Rect {
            height: NOTE_HEIGHT,
            ..self.lyrics
        }
    }

    /// Daerah lirik, yang bisa diseret keluar dari notch.
    pub fn has_lyrics_at(self, point: NSPoint) -> bool {
        [self.lyrics, self.next]
            .into_iter()
            .any(|rect| rect.height > 0.0 && rect.contains(point))
    }

    /// Bentuk notch di jendela. Jumlah titiknya selalu sama, jadi perubahannya bisa dianimasikan.
    pub fn path(self, window: NSSize) -> CFRetained<CGMutablePath> {
        let (top, bottom) = if self.open && self.big_corners {
            OPEN_RADII
        } else {
            CLOSED_RADII
        };
        let NSRect { origin, size } =
            Rect::new(-self.width / 2.0, 0.0, self.width, self.height).in_window(window);
        let (left, right) = (origin.x, origin.x + size.width);
        let (low, high) = (origin.y, origin.y + size.height);
        let path = CGMutablePath::new();
        let shape = Some(&*path);
        // SAFETY: transform kosong diperbolehkan.
        unsafe {
            let line = |x, y| CGMutablePath::add_line_to_point(shape, ptr::null(), x, y);
            let curve = |cx, cy, x, y| {
                CGMutablePath::add_quad_curve_to_point(shape, ptr::null(), cx, cy, x, y);
            };
            CGMutablePath::move_to_point(shape, ptr::null(), left, high);
            curve(left + top, high, left + top, high - top);
            line(left + top, low + bottom);
            curve(left + top, low, left + top + bottom, low);
            line(right - top - bottom, low);
            curve(right - top, low, right - top, low + bottom);
            line(right - top, high - top);
            curve(right - top, high, right, high);
            line(left, high);
        }
        path
    }
}

/// Lebar lirik di notch yang terbuka.
pub const OPEN_LYRICS_WIDTH: f64 = OPEN_WIDTH - 2.0 * OPEN_PADDING;

/// Lebar lirik paling banyak di bawah notch yang tertutup.
pub const CLOSED_LYRICS_WIDTH: f64 = CLOSED_LYRICS_WIDTHS.1;

/// Lebar lirik di bawah notch yang tertutup, untuk teks selebar `text`.
pub fn closed_lyrics_width(text: f64) -> f64 {
    even(text, CLOSED_LYRICS_WIDTHS)
}

/// Lebar lirik paling banyak di setiap sisi notch yang tertutup, supaya ikon menu bar yang berjarak
/// `icon` dari tengah layar tetap bisa diklik.
pub fn widest_lane(notch: NSSize, song: bool, icon: Option<f64>) -> f64 {
    let (min, max) = LANE_WIDTHS;
    let lane = Lane {
        width: 0.0,
        height: 0.0,
        song,
    };
    let rest = Layout::closed(notch, Sides::Lyrics(lane), Below::Nothing).width / 2.0;
    let room = icon.map_or(max, |icon| icon - ICON_GAP - rest);
    ((room / 2.0).floor() * 2.0).clamp(min, max)
}

/// Lebar lirik di setiap sisi notch yang tertutup, paling banyak `widest`.
pub fn lane_width(text: f64, widest: f64) -> f64 {
    even(text, (LANE_WIDTHS.0, widest))
}

/// Lebar genap, supaya tengahnya tepat di batas piksel.
fn even(width: f64, (min, max): (f64, f64)) -> f64 {
    ((width / 2.0).ceil() * 2.0).clamp(min, max)
}

fn app_icon(art: Rect, scale: f64) -> Rect {
    let side = APP_ICON * scale;
    let shift = APP_ICON_OFFSET * scale - side;
    Rect::new(
        art.x + art.width + shift,
        art.y + art.height + shift,
        side,
        side,
    )
}
