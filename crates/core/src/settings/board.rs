//! Kisi di jendela pengaturan, tempat sampul dan pemutar diubah ukurannya dengan menyeretnya. Isinya
//! disusun dengan geometri notch, jadi sama seperti di notch yang terbuka. Aplikasinya hanya
//! menggambar `shapes` dan meneruskan mouse.

use crate::notch::geometry::{
    BODY_WIDTH, BUTTON, Body, Columns, Header, Layout, PLAY_BUTTON, Player, Point, Rect, Size,
    Sizes,
};
use crate::settings::{COVER_SIZES, PLAYER_HEIGHTS, PLAYER_WIDTHS, Range};
use crate::utils::drawing::{BLACK, Paint, WHITE};

/// Jarak garis kisi, dalam poin di notch.
const CELL: f64 = 5.0;
/// Garis yang lebih terang, setiap sekian kotak.
const MAJOR: usize = 5;
/// Poin di jendela pengaturan untuk satu poin di notch, paling banyak.
const LARGEST_SCALE: f64 = 0.8;
/// Banyaknya baris kotak, dan yang di atas pemutarnya.
const ROWS: f64 = 41.0;
const ROWS_ABOVE: usize = 2;
/// Lebar dan tinggi contoh lirik di bawah pemutarnya.
const LYRICS: [Size; 2] = [Size::new(300.0, 12.0), Size::new(210.0, 10.0)];
const LYRICS_GAP: f64 = 8.0;
const RADIUS: f64 = 8.0;
/// Sisi pegangan di sudut, dan selisihnya selama dipegang.
const HANDLE: f64 = 10.0;
const HELD: f64 = 2.0;
/// Jarak kursor dari sudutnya yang masih memegang sudut itu.
const REACH: f64 = 12.0;
/// Notch di kisi. Ukurannya tidak berpengaruh, karena hanya isi di bawahnya yang tampil.
const NOTCH: Size = Size::new(185.0, 32.0);

/// Yang bisa diubah ukurannya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Cover,
    Player,
}

/// Bagian yang sedang diseret, dan jarak kursor dari sudut kanan bawahnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub part: Part,
    offset: Point,
}

/// Persegi bersudut bulat. `border` adalah tebal garis tepinya, bila hanya itu yang digambar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub area: Rect,
    pub radius: f64,
    pub paint: Paint,
    pub border: Option<f64>,
}

impl Shape {
    fn filled(area: Rect, radius: f64, paint: Paint) -> Self {
        Self {
            area,
            radius,
            paint,
            border: None,
        }
    }

    fn bordered(area: Rect, radius: f64, width: f64, paint: Paint) -> Self {
        Self {
            border: Some(width),
            ..Self::filled(area, radius, paint)
        }
    }
}

/// Kisi yang sudah punya tempat.
#[derive(Clone, Copy, Debug)]
pub struct Board {
    area: Rect,
    sizes: Sizes,
    /// Poin di jendela pengaturan untuk satu poin di notch.
    scale: f64,
    /// Letak sudut kiri atas isi notch di jendela pengaturan.
    origin: Point,
}

impl Board {
    pub const HEIGHT: f64 = ROWS * CELL * LARGEST_SCALE;

    pub fn new(sizes: Sizes, area: Rect) -> Self {
        let scale = scale(area.width);
        let left = ((area.width - BODY_WIDTH * scale) / 2.0).floor();
        Self {
            area,
            sizes,
            scale,
            origin: Point::new(area.x + left, area.y + ROWS_ABOVE as f64 * CELL * scale),
        }
    }

    /// Bagian di titik itu.
    pub fn grip_at(&self, point: Point) -> Option<Grip> {
        let Player { art, beside, .. } = parts(self.sizes);
        let parts = [(Part::Cover, art), (Part::Player, beside)];
        let parts = parts.map(|(part, rect)| (part, self.placed(rect)));
        let away = |rect: Rect| {
            let corner = corner(rect);
            (point.x - corner.x).abs().max((point.y - corner.y).abs())
        };
        let at_corner = parts.iter().find(|(_, rect)| away(*rect) <= REACH);
        let inside = || parts.iter().find(|(_, rect)| rect.contains(point));
        let (part, rect) = *at_corner.or_else(inside)?;
        let corner = corner(rect);
        let offset = Point::new(point.x - corner.x, point.y - corner.y);
        Some(Grip { part, offset })
    }

    /// Ukuran yang sudutnya paling dekat dengan kursor, dalam kelipatan satu poin.
    pub fn dragged(&self, grip: Grip, point: Point) -> Sizes {
        let Sizes { cover, player, .. } = self.sizes;
        let x = (point.x - grip.offset.x - self.origin.x) / self.scale;
        let y = (point.y - grip.offset.y - self.origin.y) / self.scale;
        match grip.part {
            Part::Cover => {
                let cover = nearest(COVER_SIZES, cover, |cover| {
                    let corner = corner(parts(Sizes::new(cover, player)).art);
                    (corner.x - x).hypot(corner.y - y)
                });
                Sizes::new(cover, player)
            }
            Part::Player => {
                let at = |size| corner(parts(Sizes::new(cover, size)).beside);
                let width = nearest(PLAYER_WIDTHS, player.width, |width| {
                    (at(Size { width, ..player }).x - x).abs()
                });
                let height = nearest(PLAYER_HEIGHTS, player.height, |height| {
                    (at(Size { height, ..player }).y - y).abs()
                });
                Sizes::new(cover, Size::new(width, height))
            }
        }
    }

    /// Gambarnya, dari belakang ke depan. `active` adalah bagian di bawah kursor atau yang sedang
    /// diseret.
    pub fn shapes(&self, accent: Paint, active: Option<Part>) -> Vec<Shape> {
        let accent = accent.visible_on(BLACK);
        let mut shapes = vec![Shape::filled(self.area, RADIUS, BLACK)];
        self.draw_grid(&mut shapes);
        let player = parts(self.sizes);
        let mut add = |rect: Rect, radius: f64, paint: Paint| {
            shapes.push(Shape::filled(self.placed(rect), radius * self.scale, paint));
        };
        let columns = Columns::new(NOTCH, self.sizes, false, false);
        let layout = Layout::open(NOTCH, Body::Player { playing: true }, columns, 1.0);
        let art_radius = layout.art_radius();
        add(player.art, art_radius, accent.faded(0.45));
        add(player.beside, 6.0, WHITE.faded(0.07));
        // Isinya berupa garis, karena yang dipilih di sini hanya ukurannya.
        let bar = |rect: Rect, part: f64, height: f64| {
            let y = rect.y + (rect.height - height) / 2.0;
            Rect::new(rect.x, y, rect.width * part, height)
        };
        for (rect, paint) in [
            (bar(player.title, 0.62, 9.0), 0.85),
            (bar(player.artist, 0.38, 7.0), 0.45),
            (bar(player.scrubber, 1.0, 4.0), 0.22),
            (bar(player.scrubber, 0.35, 4.0), 0.8),
            (bar(player.elapsed, 26.0 / player.elapsed.width, 6.0), 0.35),
        ] {
            add(rect, rect.height / 2.0, WHITE.faded(paint));
        }
        let mut total = bar(player.total, 26.0 / player.total.width, 6.0);
        total.x = player.total.x + player.total.width - total.width;
        add(total, 3.0, WHITE.faded(0.35));
        let slots = player.slots([BUTTON, BUTTON, PLAY_BUTTON, BUTTON, BUTTON]);
        for slot in slots {
            let side = slot.height * 0.55;
            let (x, y) = (slot.x + slot.width / 2.0, slot.y + slot.height / 2.0);
            let dot = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
            add(dot, side / 2.0, WHITE.faded(0.75));
        }
        let mut y = layout.lyrics.y - Header::new(NOTCH).body.y;
        for (Size { width, height }, paint) in LYRICS.into_iter().zip([0.85, 0.35]) {
            let line = Rect::new((BODY_WIDTH - width) / 2.0, y, width, height);
            add(line, height / 2.0, WHITE.faded(paint));
            y += height + LYRICS_GAP;
        }
        for (part, rect, radius) in [
            (Part::Cover, player.art, art_radius),
            (Part::Player, player.beside, 6.0),
        ] {
            let rect = self.placed(rect);
            let is_active = active == Some(part);
            let edge = if is_active { accent } else { WHITE.faded(0.4) };
            shapes.push(Shape::bordered(rect, radius * self.scale, 1.0, edge));
            let side = HANDLE + if is_active { HELD } else { 0.0 };
            let Point { x, y } = corner(rect);
            let handle = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
            shapes.push(Shape::filled(handle, 3.0, WHITE));
            shapes.push(Shape::bordered(handle, 3.0, 2.0, accent));
        }
        shapes
    }

    fn draw_grid(&self, shapes: &mut Vec<Shape>) {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.area;
        let cell = CELL * self.scale;
        let mut add = |line: Rect, is_major: bool| {
            let paint = WHITE.faded(if is_major { 0.16 } else { 0.07 });
            shapes.push(Shape::filled(line, 0.0, paint));
        };
        // Kotaknya dimulai dari sudut isi notch, supaya ukurannya bisa dihitung dari sana.
        let before = ((self.origin.x - x) / cell).floor();
        let across = ((x + width - self.origin.x) / cell).ceil();
        for index in -before as i64..across as i64 {
            let at = (self.origin.x + index as f64 * cell).round();
            if at > x && at + 1.0 < x + width {
                add(Rect::new(at, y, 1.0, height), index % MAJOR as i64 == 0);
            }
        }
        for index in 1..(height / cell).ceil() as usize {
            let at = (y + index as f64 * cell).round();
            let is_major = (index + MAJOR - ROWS_ABOVE).is_multiple_of(MAJOR);
            add(Rect::new(x, at, width, 1.0), is_major);
        }
    }

    /// Letak bagian notch itu di jendela pengaturan.
    fn placed(&self, rect: Rect) -> Rect {
        Rect::new(
            self.origin.x + rect.x * self.scale,
            self.origin.y + rect.y * self.scale,
            rect.width * self.scale,
            rect.height * self.scale,
        )
    }
}

/// Kelipatan yang membuat jarak garis kisinya kelipatan setengah poin, jadi garisnya tajam.
fn scale(width: f64) -> f64 {
    let step = 0.5 / CELL;
    let scale = (width - HANDLE - HELD) / BODY_WIDTH;
    ((scale / step).floor() * step).clamp(step, LARGEST_SCALE)
}

/// Isi pemutar, dihitung dari sudut kiri atas isi notch.
fn parts(sizes: Sizes) -> Player {
    let column = Rect::new(0.0, 0.0, BODY_WIDTH, sizes.height());
    Player::new(column, sizes)
}

fn corner(rect: Rect) -> Point {
    Point::new(rect.x + rect.width, rect.y + rect.height)
}

/// Nilai yang `distance`-nya paling kecil. Di antara yang sama jauhnya, dipilih yang paling dekat
/// dengan `current`.
fn nearest((min, max, step): Range, current: f64, distance: impl Fn(f64) -> f64) -> f64 {
    let steps = ((max - min) / step) as usize;
    let values = (0..=steps).map(|index| min + index as f64 * step);
    let rank = |value: f64| (distance(value), (value - current).abs());
    let (_, best) = values
        .map(|value| (rank(value), value))
        .min_by(|((near, change), _), ((other, rest), _)| {
            near.total_cmp(other).then(change.total_cmp(rest))
        })
        .expect("selalu ada nilai terkecilnya");
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    /// Lebar kisi di jendela pengaturan yang paling sempit, yang biasa, dan yang sangat lebar.
    const WIDTHS: [f64; 3] = [336.0, 476.0, 1200.0];

    fn board(sizes: Sizes, width: f64) -> Board {
        Board::new(sizes, Rect::new(212.0, 40.0, width, Board::HEIGHT))
    }

    fn corners(board: &Board) -> [(Part, Point); 2] {
        let player = parts(board.sizes);
        [(Part::Cover, player.art), (Part::Player, player.beside)]
            .map(|(part, rect)| (part, corner(board.placed(rect))))
    }

    /// Gabungan ukuran terkecil, bawaan, dan terbesar.
    fn all_sizes() -> Vec<Sizes> {
        let usual = Settings::default().sizes();
        let covers = [COVER_SIZES.0, usual.cover, COVER_SIZES.1];
        let widths = [PLAYER_WIDTHS.0, 501.0, PLAYER_WIDTHS.1];
        let heights = [PLAYER_HEIGHTS.0, usual.player.height, PLAYER_HEIGHTS.1];
        let mut all = Vec::new();
        for cover in covers {
            for width in widths {
                let sizes = heights.map(|height| Sizes::new(cover, Size::new(width, height)));
                all.extend(sizes);
            }
        }
        all
    }

    #[test]
    fn holding_a_corner_without_moving_changes_nothing() {
        for width in WIDTHS {
            for sizes in all_sizes() {
                let board = board(sizes, width);
                for (part, at) in corners(&board) {
                    for away in [0.0, 5.0, -9.0] {
                        let point = Point::new(at.x + away, at.y + away);
                        let grip = board.grip_at(point).expect("sudutnya bisa dipegang");
                        assert_eq!(grip.part, part);
                        assert_eq!(board.dragged(grip, point), sizes);
                    }
                }
            }
        }
    }

    #[test]
    fn every_cover_size_can_be_dragged_to() {
        for sizes in all_sizes() {
            let start = board(sizes, 476.0);
            let (_, at) = corners(&start)[0];
            let grip = start.grip_at(at).unwrap();
            let (min, max, _) = COVER_SIZES;
            for cover in (min as u32..=max as u32).map(f64::from) {
                let end = board(Sizes::new(cover, sizes.player), 476.0);
                let (_, at) = corners(&end)[0];
                assert_eq!(start.dragged(grip, at).cover, cover);
            }
        }
    }

    #[test]
    fn the_player_corner_follows_the_cursor() {
        let start = board(Settings::default().sizes(), 476.0);
        let (_, at) = corners(&start)[1];
        let grip = start.grip_at(at).unwrap();
        for (across, down) in [(-20.0, 10.0), (-55.0, 45.0), (-3.0, -8.0), (0.0, 1.0)] {
            let point = Point::new(at.x + across, at.y + down);
            let sizes = start.dragged(grip, point);
            let (_, now) = corners(&board(sizes, 476.0))[1];
            assert!((now.x - point.x).abs() <= 1.0, "{sizes:?}");
            assert!((now.y - point.y).abs() <= 1.0, "{sizes:?}");
            assert_eq!(sizes.cover, start.sizes.cover);
        }
        // Di luar batasnya, yang dipilih yang terbesar.
        let far = Point::new(at.x + 500.0, at.y + 500.0);
        assert_eq!(start.dragged(grip, far).player, Sizes::LARGEST.player);
    }

    #[test]
    fn both_parts_can_be_held_anywhere_inside() {
        let board = board(Settings::default().sizes(), 476.0);
        let player = parts(board.sizes);
        for (part, rect) in [(Part::Cover, player.art), (Part::Player, player.beside)] {
            let Rect { x, y, .. } = board.placed(rect);
            let grip = board.grip_at(Point::new(x + 8.0, y + 8.0)).unwrap();
            assert_eq!(grip.part, part);
        }
        assert_eq!(board.grip_at(Point::new(board.area.x + 2.0, 42.0)), None);
    }

    #[test]
    fn everything_is_drawn_inside_the_grid() {
        for width in WIDTHS {
            for sizes in all_sizes() {
                let board = board(sizes, width);
                for shape in board.shapes(WHITE, Some(Part::Player)) {
                    let Rect {
                        x,
                        y,
                        width,
                        height,
                    } = shape.area;
                    let (right, low) = (x + width, y + height);
                    let area = board.area;
                    assert!(width > 0.0 && height > 0.0, "{shape:?}");
                    assert!(x >= area.x && right <= area.x + area.width, "{shape:?}");
                    assert!(y >= area.y && low <= area.y + area.height, "{shape:?}");
                }
            }
        }
    }

    #[test]
    fn grid_lines_are_sharp_and_evenly_spaced() {
        let board = board(Sizes::LARGEST, 476.0);
        let shapes = board.shapes(WHITE, None);
        let lines: Vec<f64> = shapes
            .iter()
            .filter(|shape| shape.area.width == 1.0)
            .map(|shape| shape.area.x)
            .collect();
        assert!(lines.len() > 100, "kisinya rapat");
        for pair in lines.windows(2) {
            assert_eq!(pair[1] - pair[0], 4.0);
        }
    }
}
