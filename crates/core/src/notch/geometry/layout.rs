//! Bentuk notch yang tertutup dan yang terbuka.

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
    /// Lirik di dalam notch-nya, diapit sampul dan visualizer.
    Inside(Lane),
}

/// Tempat lirik di samping notch, yang sama lebarnya di kiri dan kanan, atau di dalamnya.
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
            Self::Lyrics(lane) | Self::Inside(lane) => lane.song,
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
    /// Tidak menempel di tepi atas layar, jadi keempat sudutnya membulat.
    pub floats: bool,
    /// Letak notch-nya, dihitung dari tengah tepi atas layar.
    pub at: Point,
}

impl Layout {
    pub fn closed(notch: Size, sides: Sides, below: Below) -> Self {
        // Lirik di samping atau di dalam notch bisa lebih tinggi daripada notch-nya.
        let strip = match sides {
            Sides::Lyrics(lane) | Sides::Inside(lane) => {
                notch.height.max(lane.height + 2.0 * LANE_PADDING)
            }
            _ => notch.height,
        };
        let small = (notch.height - CLOSED_INSET).max(0.0);
        let side = match sides {
            // Mengikuti tinggi liriknya.
            Sides::Inside(_) => (strip - CLOSED_INSET).min(INSIDE_COVER).max(small),
            _ => small,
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
                    Sides::Inside(lane) => {
                        let wider = (lane.width - notch.width) / 2.0;
                        let beside = if lane.song {
                            LANE_GAP + side + padding
                        } else {
                            CLOSED_LYRICS_MARGIN
                        };
                        (wider + beside).max(flare)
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
        if let Sides::Inside(lane) = sides {
            let y = (strip - lane.height) / 2.0;
            lyrics = Rect::new(-lane.width / 2.0, y, lane.width, lane.height);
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
        // Visualizer tidak ikut membesar, jadi berada di tengah tempatnya.
        let inset = (side - small) / 2.0;
        Self {
            open: false,
            big_corners: true,
            art_opacity: if sides.has_song() { 1.0 } else { 0.0 },
            width,
            height,
            art,
            app_icon: app_icon(art, side / BODY_HEIGHT),
            bars: Rect::new(edge - side + inset, top + inset, small, small),
            sides,
            below,
            strip,
            lyrics,
            next,
            floats: false,
            at: Point::ZERO,
        }
    }

    /// Selama pemutarnya tidak tampil, sampulnya yang tembus pandang tetap berada di tempatnya.
    /// `lyrics` adalah tinggi liriknya.
    pub fn open(notch: Size, body: Body, columns: Columns, lyrics: f64) -> Self {
        let sizes = columns.sizes;
        let player = sizes.height();
        let (body_height, (art_scale, art_opacity)) = match body {
            Body::Message => (MESSAGE_HEIGHT, (1.0, 0.0)),
            Body::Columns => (BODY_HEIGHT, (1.0, 0.0)),
            Body::Player { playing: true } => (player, (1.0, 1.0)),
            Body::Player { playing: false } => (player, PAUSED_ART),
            Body::Shelf => (BODY_HEIGHT, (1.0, 0.0)),
        };
        let top = Header::new(notch).body.y;
        let beside = match body {
            Body::Player { .. } => columns.lyrics(),
            _ => None,
        };
        let (lyrics, bottom) = if let Some(area) = beside {
            // Lirik yang lebih pendek berada di tengah isi di sampingnya.
            let height = body_height.max(lyrics);
            let y = top + ((height - lyrics) / 2.0).floor();
            let area = Rect {
                y,
                height: lyrics,
                ..area
            };
            (area, top + height)
        } else {
            let gap = if body_height > 0.0 { LYRICS_GAP } else { 0.0 };
            let y = top + body_height + gap;
            let edge = OPEN_WIDTH / 2.0 - OPEN_PADDING;
            let bottom = if lyrics > 0.0 {
                y + lyrics
            } else {
                top + body_height
            };
            (Rect::new(-edge, y, 2.0 * edge, lyrics), bottom)
        };
        let closed = Self::closed(notch, Sides::Song, Below::Nothing);
        let art = columns.parts().art;
        // Tanpa sampul, yang dari notch tertutup memudar di tempatnya.
        let (art, art_opacity) = if art.width > 0.0 {
            (art.scaled(art_scale), art_opacity)
        } else {
            (closed.art, 0.0)
        };
        let icon_scale = (sizes.cover / Sizes::LARGEST.cover).max(APP_ICON_SCALE);
        Self {
            open: true,
            big_corners: true,
            art_opacity,
            width: OPEN_WIDTH,
            height: bottom + BOTTOM_PADDING,
            art,
            app_icon: app_icon(art, art_scale * icon_scale),
            bars: closed.bars,
            sides: Sides::Empty,
            below: Below::Nothing,
            strip: notch.height,
            lyrics,
            next: Rect::default(),
            floats: false,
            at: Point::ZERO,
        }
    }

    /// Radius lengkungan luar di atas, dan sudut dalam di bawah.
    fn radii(self) -> (f64, f64) {
        if self.open && self.big_corners {
            OPEN_RADII
        } else {
            CLOSED_RADII
        }
    }

    /// Ukuran bentuknya. Yang melayang tidak punya lengkungan luar.
    pub fn body(self) -> Size {
        let flares = if self.floats {
            2.0 * self.radii().0
        } else {
            0.0
        };
        Size::new(self.width - flares, self.height)
    }

    /// Lengkungan sudut sampulnya.
    pub fn art_radius(self) -> f64 {
        let (open, closed) = ART_RADII;
        match self.sides {
            _ if self.open => open.min(ART_ROUNDNESS * self.art.width),
            Sides::Inside(_) => INSIDE_ROUNDNESS * self.art.width,
            _ => closed,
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
        let width = self.body().width;
        // Kursor di tepi atas layar bisa sedikit melewati tepinya.
        Rect::new(-width / 2.0, -1.0, width, height + 1.0)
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

    /// Ada lirik di notch yang tertutup.
    pub fn has_closed_lyrics(self) -> bool {
        matches!(self.sides, Sides::Lyrics(_) | Sides::Inside(_))
            || matches!(self.below, Below::Lyrics(_))
    }

    /// Daerah lirik, yang bisa diseret keluar dari notch.
    pub fn has_lyrics_at(self, point: Point) -> bool {
        [self.lyrics, self.next]
            .into_iter()
            .any(|rect| rect.height > 0.0 && rect.contains(point))
    }

    /// Latar di belakang objek di kiri, di kanan, dan di bawah notch yang tertutup, untuk tema yang
    /// hanya gelap di belakang objeknya. Lirik dan judul di samping notch tidak berlatar. `notch`
    /// adalah ukuran notch yang tertutup.
    pub fn pads(self, notch: Size) -> [Option<Rect>; 3] {
        if self.open {
            return [None; 3];
        }
        let [left, right] = match self.sides {
            Sides::Notice => notice_sides(notch).map(Some),
            Sides::Hud => hud_sides(notch).map(Some),
            Sides::Face => [None, Some(self.bars)],
            sides if sides.has_song() => [Some(self.art), Some(self.bars)],
            _ => [None; 2],
        };
        // Yang setinggi notch-nya disamakan dengan latar sampul.
        let side = |object: Option<Rect>| {
            object.map(|object| {
                let height = object.height.min(self.art.height);
                let object = Rect {
                    y: (self.strip - height) / 2.0,
                    height,
                    ..object
                };
                object.grown(PAD_MARGIN)
            })
        };
        let edge = self.width / 2.0 - CLOSED_RADII.1;
        let row = (self.below == Below::Row).then(|| Rect {
            x: -edge,
            width: 2.0 * edge,
            ..self.row().grown(PAD_MARGIN)
        });
        [side(left), side(right), row]
    }

    /// Bentuk notch. Jumlah bagiannya selalu sama, jadi perubahannya bisa dianimasikan.
    pub fn outline(self) -> [Segment; 9] {
        let (top, bottom) = self.radii();
        let Size { width, height: low } = self.body();
        let (left, right) = (-width / 2.0, width / 2.0);
        let line = |x, y| Segment::Line(Point::new(x, y));
        let curve = |cx, cy, x, y| Segment::Curve {
            control: Point::new(cx, cy),
            to: Point::new(x, y),
        };
        if self.floats {
            let radius = bottom.min(low / 2.0);
            return [
                Segment::Move(Point::new(left + radius, 0.0)),
                curve(left, 0.0, left, radius),
                line(left, low - radius),
                curve(left, low, left + radius, low),
                line(right - radius, low),
                curve(right, low, right, low - radius),
                line(right, radius),
                curve(right, 0.0, right - radius, 0.0),
                line(left + radius, 0.0),
            ];
        }
        [
            Segment::Move(Point::new(left, 0.0)),
            curve(left + top, 0.0, left + top, top),
            line(left + top, low - bottom),
            curve(left + top, low, left + top + bottom, low),
            line(right - top - bottom, low),
            curve(right - top, low, right - top, low - bottom),
            line(right - top, top),
            curve(right - top, 0.0, right, 0.0),
            line(left, 0.0),
        ]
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
pub fn widest_lane(notch: Size, song: bool, icon: Option<f64>) -> f64 {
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

/// Lebar lirik setinggi `height` paling banyak di dalam notch yang tertutup. Arti `song` dan `icon`
/// sama seperti di `widest_lane`.
pub fn widest_inside(notch: Size, height: f64, song: bool, icon: Option<f64>) -> f64 {
    let (min, max) = (narrowest_inside(notch), CLOSED_LYRICS_WIDTH);
    let lane = Lane {
        width: min,
        height,
        song,
    };
    let rest = Layout::closed(notch, Sides::Inside(lane), Below::Nothing).width - min;
    let room = icon.map_or(max, |icon| 2.0 * (icon - ICON_GAP) - rest);
    ((room / 2.0).floor() * 2.0).clamp(min, max)
}

/// Lebar lirik di dalam notch yang tertutup, paling banyak `widest`.
pub fn inside_width(notch: Size, text: f64, widest: f64) -> f64 {
    even(text, (narrowest_inside(notch), widest))
}

/// Notch-nya tidak menyempit saat liriknya tampil.
fn narrowest_inside(notch: Size) -> f64 {
    let width = notch.width - 2.0 * (LANE_GAP - CLOSED_GAP);
    (width / 2.0).ceil() * 2.0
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
