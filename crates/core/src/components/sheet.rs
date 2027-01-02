//! Isi sebuah popup, misalnya menu: baris-barisnya, letaknya, dan akibat mouse serta keyboard di sana.

use std::time::{Duration, Instant};

use super::Key;
use super::button::{self, Face, Look, RADIUS};
use super::painter::{Icon, Painter, Ruler};
use super::switch;
use crate::notch::geometry::{Point, Rect, Size};
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{Font, Limit, Paint};
use crate::utils::palette::Palette;

/// Popup selebar isinya, di antara dua batas ini. Nama yang lebih panjang dipotong.
const WIDTHS: (f64, f64) = (280.0, 360.0);
/// Jarak baris dari tepi popup.
const PADDING: f64 = 6.0;
/// Jarak isi baris dari tepi barisnya.
const INSET: f64 = 10.0;
const ROW: f64 = 32.0;
/// Tempat ikon, di kiri nama barisnya.
const ICON_COLUMN: f64 = 28.0;
/// Jarak paling dekat antara nama baris dan kontrolnya.
const GAP: f64 = 16.0;
/// Tinggi pemisah, yang garisnya ada di tengah.
const LINE: f64 = 9.0;
/// Tinggi nama kelompok, dan jarak tulisannya dari baris di bawahnya.
const GROUP: f64 = 22.0;
const GROUP_GAP: f64 = 3.0;
/// Kotak ikon di samping judul, dan jaraknya dari judul serta dari baris di sekitarnya.
const TILE: f64 = 36.0;
const TILE_GAP: f64 = 12.0;
const HEADING_GAP: f64 = 8.0;
const NOTE_GAP: f64 = 6.0;
/// Tombol kurang dan tambah, dan nilai di antaranya.
const STEP: f64 = 24.0;
const VALUE: f64 = 64.0;
/// Tinggi pilihan yang berdampingan, dan jarak tulisannya dari tepi pilihannya.
const OPTION: f64 = 24.0;
const OPTION_INSET: f64 = 10.0;
/// Tombol di baris paling bawah.
const BUTTON: f64 = 30.0;
const BUTTON_INSET: f64 = 16.0;
const BUTTON_GAP: f64 = 8.0;

const TEXT: Font = Font::Regular(13.0);
const TITLE: Font = Font::Bold(14.0);
const DETAIL: Font = Font::Regular(12.0);
const CAPTION: Font = Font::Bold(11.0);
const ICON: f64 = 14.0;
const TILE_ICON: f64 = 18.0;
const STEP_ICON: f64 = 10.0;

const SLIDING: Curve = Curve::Ease(Duration::from_millis(160));

/// Satu baris. `C` adalah yang dipilih pengguna.
#[derive(Clone, Debug, PartialEq)]
pub enum Item<C> {
    /// Judul popup dan keterangannya.
    Heading {
        icon: Icon,
        title: String,
        details: Vec<String>,
    },
    Line,
    /// Nama kelompok untuk baris-baris di bawahnya.
    Group(&'static str),
    /// Keterangan untuk baris di atasnya.
    Note(String),
    Entry {
        icon: Icon,
        title: &'static str,
        choice: C,
        enabled: bool,
        /// Popup-nya tertutup setelah baris ini dipilih.
        closes: bool,
    },
    Switch {
        icon: Icon,
        title: &'static str,
        choice: C,
        on: bool,
    },
    /// Nilai dengan tombol kurang dan tambah.
    Stepper {
        icon: Icon,
        title: &'static str,
        value: String,
        choices: [C; 2],
    },
    /// Beberapa pilihan berdampingan, dengan satu yang sedang dipakai.
    Options {
        icon: Icon,
        title: &'static str,
        options: Vec<(&'static str, C)>,
        selected: usize,
    },
    /// Tombol berdampingan, dengan yang utama di kiri. `None` hanya menutup popup-nya, dan tombol itu
    /// yang pertama menerima Enter.
    Buttons(Vec<(&'static str, Option<C>)>),
}

impl<C> Item<C> {
    /// Lebar yang membuat isinya tidak terpotong, tanpa jarak dari tepi popup.
    fn width(&self, ruler: &impl Ruler) -> f64 {
        let wide = |text: &str, font| ruler.measure(text, font, Limit::Nothing).width;
        let named = |title: &str, control: f64| {
            let gap = if control > 0.0 { GAP } else { 0.0 };
            2.0 * INSET + ICON_COLUMN + wide(title, TEXT) + gap + control
        };
        match self {
            Self::Heading { title, details, .. } => {
                let details = details.iter().map(|detail| wide(detail, DETAIL));
                let widest = details.fold(wide(title, TITLE), f64::max);
                2.0 * INSET + TILE + TILE_GAP + widest
            }
            Self::Line | Self::Group(_) | Self::Note(_) => 0.0,
            Self::Entry { title, .. } => named(title, 0.0),
            Self::Switch { title, .. } => named(title, switch::SIZE.width),
            Self::Stepper { title, .. } => named(title, 2.0 * STEP + VALUE),
            Self::Options { title, options, .. } => {
                named(title, option_widths(ruler, options).sum())
            }
            Self::Buttons(buttons) => {
                let widths = buttons.iter().map(|(title, _)| wide(title, TEXT));
                let each = widths.fold(0.0, f64::max) + 2.0 * BUTTON_INSET + BUTTON_GAP;
                2.0 * INSET + buttons.len() as f64 * each - BUTTON_GAP
            }
        }
    }

    /// Letaknya di `at`, selebar `width`.
    fn place(&self, ruler: &impl Ruler, at: Point, width: f64) -> Row {
        let Point { x, y } = at;
        let right = x + width - INSET;
        let centered = |x, width, height| Rect::new(x, y + (ROW - height) / 2.0, width, height);
        let (height, parts) = match self {
            Self::Heading { title, details, .. } => {
                let height: f64 = heading(ruler, title, details, width)
                    .map(|(.., size)| size.height)
                    .sum();
                (height.max(TILE) + 2.0 * HEADING_GAP, Vec::new())
            }
            Self::Line => (LINE, Vec::new()),
            Self::Group(_) => (GROUP, Vec::new()),
            Self::Note(text) => {
                let size = ruler.measure(text, DETAIL, note_limit(width));
                (size.height + NOTE_GAP, Vec::new())
            }
            Self::Entry { enabled: false, .. } => (ROW, Vec::new()),
            Self::Entry { .. } | Self::Switch { .. } => (ROW, vec![Rect::new(x, y, width, ROW)]),
            Self::Stepper { .. } => {
                let more = right - STEP;
                let less = more - VALUE - STEP;
                let parts = [less, more].map(|x| centered(x, STEP, STEP));
                (ROW, parts.into())
            }
            Self::Options { options, .. } => {
                let widths: Vec<f64> = option_widths(ruler, options).collect();
                let mut left = right - widths.iter().sum::<f64>();
                let parts = widths.into_iter().map(|width| {
                    left += width;
                    centered(left - width, width, OPTION)
                });
                (ROW, parts.collect())
            }
            Self::Buttons(buttons) => {
                let count = buttons.len() as f64;
                let each = (width - 2.0 * INSET + BUTTON_GAP) / count - BUTTON_GAP;
                let part = |index| {
                    let x = x + INSET + index as f64 * (each + BUTTON_GAP);
                    Rect::new(x, y + HEADING_GAP, each, BUTTON)
                };
                let parts = (0..buttons.len()).map(part).collect();
                (BUTTON + 2.0 * HEADING_GAP, parts)
            }
        };
        Row {
            area: Rect::new(x, y, width, height),
            parts,
        }
    }

    /// Nilainya diatur di popup itu sendiri.
    fn is_set_here(&self) -> bool {
        matches!(
            self,
            Self::Switch { .. } | Self::Stepper { .. } | Self::Options { .. }
        )
    }

    /// Bagian yang dituju keyboard saat baris ini dicapai.
    fn first_part(&self) -> usize {
        match self {
            Self::Options { selected, .. } => *selected,
            Self::Buttons(buttons) => {
                let closes = buttons.iter().position(|(_, choice)| choice.is_none());
                closes.unwrap_or(0)
            }
            _ => 0,
        }
    }
}

fn option_widths<C>(
    ruler: &impl Ruler,
    options: &[(&'static str, C)],
) -> impl Iterator<Item = f64> {
    options.iter().map(|(title, _)| {
        let size = ruler.measure(title, TEXT, Limit::Nothing);
        size.width.ceil() + 2.0 * OPTION_INSET
    })
}

/// Judul, lalu setiap keterangannya yang dilipat bila terlalu panjang, di popup selebar `width`.
fn heading<'a>(
    ruler: &impl Ruler,
    title: &'a str,
    details: &'a [String],
    width: f64,
) -> impl Iterator<Item = (&'a str, Font, Limit, Size)> {
    let room = width - 2.0 * INSET - TILE - TILE_GAP;
    let details = details
        .iter()
        .map(move |detail| (detail.as_str(), DETAIL, Limit::Wrap(room)));
    let texts = std::iter::once((title, TITLE, Limit::Cut(room))).chain(details);
    texts.map(|(text, font, limit)| (text, font, limit, ruler.measure(text, font, limit)))
}

fn note_limit(width: f64) -> Limit {
    Limit::Wrap(width - 2.0 * INSET - ICON_COLUMN)
}

/// Akibat sebuah klik atau tombol keyboard.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick<C> {
    pub choice: Option<C>,
    pub closes: bool,
}

impl<C> Pick<C> {
    const CLOSES: Self = Self {
        choice: None,
        closes: true,
    };
}

/// Bagian ke sekian di baris ke sekian.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    row: usize,
    part: usize,
}

/// Letak sebuah baris.
struct Row {
    area: Rect,
    /// Yang bisa dipilih di baris itu, dari kiri ke kanan.
    parts: Vec<Rect>,
}

/// Titik asalnya di kiri atas popup.
pub struct Sheet<C> {
    items: Vec<Item<C>>,
    rows: Vec<Row>,
    size: Size,
    /// Tinggi seluruh isinya, yang digulir bila melebihi tinggi popup.
    height: f64,
    tallest: f64,
    scroll: f64,
    mouse: Option<Point>,
    highlighted: Option<Spot>,
    /// Sorotannya dipindahkan dengan keyboard.
    shows_focus: bool,
    /// Yang sedang ditekan dengan mouse.
    held: Option<Spot>,
    /// Saklar yang baru diubah, dan letak kenopnya.
    sliding: Option<(usize, Animated<f64>)>,
}

impl<C: Clone + PartialEq> Sheet<C> {
    /// Popup-nya paling tinggi `tallest`.
    pub fn new(ruler: &impl Ruler, items: Vec<Item<C>>, tallest: f64) -> Self {
        let mut sheet = Self {
            items,
            rows: Vec::new(),
            size: Size::ZERO,
            height: 0.0,
            tallest,
            scroll: 0.0,
            mouse: None,
            highlighted: None,
            shows_focus: false,
            held: None,
            sliding: None,
        };
        sheet.arrange(ruler);
        // Sebuah pertanyaan langsung bisa dijawab dengan Enter, dan jawaban itu tidak mengubah apa pun.
        // Formulir yang isinya bisa diatur dijalankan oleh Enter.
        let question = |item: &Item<C>| matches!(item, Item::Buttons(_));
        if let Some(row) = sheet.items.iter().position(question) {
            sheet.focus(row);
        }
        sheet
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Mengganti isinya selagi terbuka. `false` bila isinya sama.
    pub fn refresh(
        &mut self,
        ruler: &impl Ruler,
        items: Vec<Item<C>>,
        animated: bool,
        now: Instant,
    ) -> bool {
        if items == self.items {
            return false;
        }
        let old = std::mem::replace(&mut self.items, items);
        if old.len() != self.items.len() {
            self.sliding = None;
        }
        for (row, (old, new)) in old.iter().zip(&self.items).enumerate() {
            let (Item::Switch { on: from, .. }, Item::Switch { on: to, .. }) = (old, new) else {
                continue;
            };
            if from != to {
                let mut knob = Animated::new(switch::rest(*from), now);
                knob.go(switch::rest(*to), SLIDING.when(animated), now);
                self.sliding = Some((row, knob));
            }
        }
        self.arrange(ruler);
        self.held = self.held.filter(|spot| self.part(*spot).is_some());
        self.highlighted = match self.mouse.filter(|_| !self.shows_focus) {
            Some(mouse) => self.spot_at(mouse),
            None => self.highlighted.filter(|spot| self.part(*spot).is_some()),
        };
        true
    }

    fn arrange(&mut self, ruler: &impl Ruler) {
        let widths = self.items.iter().map(|item| item.width(ruler));
        let widest = widths.fold(0.0, f64::max) + 2.0 * PADDING;
        let width = widest.clamp(WIDTHS.0, WIDTHS.1).ceil();
        let mut y = PADDING;
        self.rows.clear();
        for item in &self.items {
            let row = item.place(ruler, Point::new(PADDING, y), width - 2.0 * PADDING);
            y += row.area.height;
            self.rows.push(row);
        }
        self.height = (y + PADDING).ceil();
        self.size = Size::new(width, self.height.min(self.tallest));
        self.scroll_by(0.0);
    }

    fn part(&self, Spot { row, part }: Spot) -> Option<Rect> {
        self.rows.get(row)?.parts.get(part).copied()
    }

    fn contains(&self, point: Point) -> bool {
        Rect::new(0.0, 0.0, self.size.width, self.size.height).contains(point)
    }

    fn spot_at(&self, point: Point) -> Option<Spot> {
        if !self.contains(point) {
            return None;
        }
        let point = Point::new(point.x, point.y + self.scroll);
        self.rows.iter().enumerate().find_map(|(row, placed)| {
            let part = placed.parts.iter().position(|part| part.contains(point))?;
            Some(Spot { row, part })
        })
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let sliding = self.sliding.as_ref();
        sliding.is_some_and(|(_, knob)| knob.is_moving(now))
    }

    // Mouse.

    pub fn moved(&mut self, point: Point) {
        // Kursor yang diam tidak merebut sorotan dari keyboard.
        if self.mouse.replace(point) != Some(point) {
            self.shows_focus = false;
            self.highlighted = self.spot_at(point);
        }
    }

    pub fn left(&mut self) {
        self.mouse = None;
        if !self.shows_focus {
            self.highlighted = None;
        }
    }

    /// Menekan di luar popup menutupnya.
    pub fn press(&mut self, point: Point) -> Option<Pick<C>> {
        self.moved(point);
        self.held = self.spot_at(point);
        (!self.contains(point)).then_some(Pick::CLOSES)
    }

    pub fn release(&mut self, point: Point) -> Option<Pick<C>> {
        let held = self.held.take()?;
        if self.spot_at(point) != Some(held) {
            return None;
        }
        self.pick(held)
    }

    /// `change` positif menggulir ke bawah.
    pub fn wheel(&mut self, change: f64) {
        self.scroll_by(change);
        if let Some(mouse) = self.mouse {
            self.highlighted = self.spot_at(mouse);
        }
    }

    fn scroll_by(&mut self, change: f64) {
        let most = self.height - self.size.height;
        self.scroll = (self.scroll + change).clamp(0.0, most);
    }

    // Keyboard.

    pub fn key(&mut self, key: Key) -> Option<Pick<C>> {
        match key {
            Key::Escape => return Some(Pick::CLOSES),
            Key::Enter | Key::Space => return self.pick(self.highlighted?),
            Key::Up | Key::Previous => self.step(-1),
            Key::Down | Key::Next => self.step(1),
            Key::Home => {
                self.highlighted = None;
                self.step(1);
            }
            Key::End => {
                self.highlighted = None;
                self.step(-1);
            }
            Key::Left => self.shift(-1),
            Key::Right => self.shift(1),
        }
        None
    }

    /// Ke baris berikutnya yang bisa dipilih. Setelah baris terakhir, kembali ke yang pertama.
    fn step(&mut self, change: isize) {
        let usable = |row: &usize| !self.rows[*row].parts.is_empty();
        let rows: Vec<usize> = (0..self.rows.len()).filter(usable).collect();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let now = self.highlighted.map(|spot| spot.row);
        let now = now.and_then(|now| rows.iter().position(|row| *row == now));
        let next = match now {
            Some(now) => now.checked_add_signed(change).unwrap_or(last),
            None if change < 0 => last,
            None => 0,
        };
        self.focus(rows[next % rows.len()]);
    }

    /// Ke bagian lain di baris yang sama.
    fn shift(&mut self, change: isize) {
        let Some(Spot { row, part }) = self.highlighted else {
            return;
        };
        let last = self.rows[row].parts.len() - 1;
        let part = part.saturating_add_signed(change).min(last);
        self.highlighted = Some(Spot { row, part });
        self.shows_focus = true;
    }

    fn focus(&mut self, row: usize) {
        let part = match &self.items[row] {
            Item::Buttons(_) if self.items.iter().any(Item::is_set_here) => 0,
            item => item.first_part(),
        };
        self.highlighted = Some(Spot { row, part });
        self.shows_focus = true;
        let Rect { y, height, .. } = self.rows[row].area;
        let (above, below) = (y - PADDING, y + height + PADDING - self.size.height);
        let scroll = self.scroll.max(below).min(above);
        self.scroll_by(scroll - self.scroll);
    }

    fn pick(&self, Spot { row, part }: Spot) -> Option<Pick<C>> {
        let (choice, closes) = match self.items.get(row)? {
            Item::Heading { .. } | Item::Line | Item::Group(_) | Item::Note(_) => return None,
            Item::Entry { choice, closes, .. } => (Some(choice), *closes),
            Item::Switch { choice, .. } => (Some(choice), false),
            Item::Stepper { choices, .. } => (choices.get(part), false),
            Item::Options { options, .. } => (options.get(part).map(|(_, choice)| choice), false),
            Item::Buttons(buttons) => (buttons.get(part)?.1.as_ref(), true),
        };
        Some(Pick {
            choice: choice.cloned(),
            closes,
        })
    }

    // Gambarnya.

    /// `origin` adalah letak sudut kiri atas popup.
    pub fn draw(&self, painter: &impl Painter, palette: &Palette, origin: Point, now: Instant) {
        let Size { width, height } = self.size;
        // Isinya tidak menimpa garis tepi popup.
        let inside = Rect::new(origin.x, origin.y + 1.0, width, height - 2.0);
        let pen = Pen {
            painter,
            palette,
            origin: Point::new(origin.x, origin.y - self.scroll),
            shows_focus: self.shows_focus,
        };
        painter.within(inside, &mut || {
            for row in 0..self.rows.len() {
                self.draw_row(&pen, row, now);
            }
        });
    }

    fn draw_row(&self, pen: &Pen<impl Painter>, row: usize, now: Instant) {
        let &Pen {
            painter, palette, ..
        } = pen;
        let area = pen.moved(self.rows[row].area);
        let parts = self.rows[row].parts.iter().map(|part| pen.moved(*part));
        let highlighted = self.highlighted.filter(|spot| spot.row == row);
        let highlighted = highlighted.map(|spot| spot.part);
        let right = area.x + area.width - INSET;
        match &self.items[row] {
            Item::Heading {
                icon,
                title,
                details,
            } => {
                let tile = Rect::new(area.x + INSET, area.y + HEADING_GAP, TILE, TILE);
                painter.rounded(tile, 8.0, palette.accent);
                painter.icon(*icon, TILE_ICON, tile, palette.on_accent);
                let texts = || heading(painter, title, details, area.width);
                let height: f64 = texts().map(|(.., size)| size.height).sum();
                let mut at = Point::new(
                    tile.x + TILE + TILE_GAP,
                    tile.y + ((TILE - height) / 2.0).max(0.0),
                );
                for (index, (text, font, limit, size)) in texts().enumerate() {
                    let paint = if index == 0 {
                        palette.label
                    } else {
                        palette.secondary
                    };
                    painter.write(text, font, limit, at, paint);
                    at.y += size.height;
                }
            }
            Item::Line => {
                // Dari tepi ke tepi popup.
                let (x, width) = (pen.origin.x + 1.0, self.size.width - 2.0);
                let line = Rect::new(x, area.y + (LINE - 1.0) / 2.0, width, 1.0);
                painter.rounded(line, 0.0, palette.line);
            }
            Item::Group(title) => {
                let limit = Limit::Cut(area.width - 2.0 * INSET);
                let height = painter.measure(title, CAPTION, limit).height;
                let y = area.y + GROUP - GROUP_GAP - height;
                let at = Point::new(area.x + INSET, y);
                painter.write(title, CAPTION, limit, at, palette.secondary);
            }
            Item::Note(text) => {
                let at = Point::new(area.x + INSET + ICON_COLUMN, area.y);
                painter.write(text, DETAIL, note_limit(area.width), at, palette.secondary);
            }
            Item::Entry {
                icon,
                title,
                enabled,
                ..
            } => {
                if highlighted.is_some() {
                    painter.rounded(area, RADIUS, palette.hovered);
                }
                let paint = if *enabled {
                    palette.label
                } else {
                    palette.disabled
                };
                pen.named(area, *icon, title, right, paint);
            }
            Item::Switch {
                icon, title, on, ..
            } => {
                if highlighted.is_some() {
                    painter.rounded(area, RADIUS, palette.hovered);
                }
                let Size { width, height } = switch::SIZE;
                let y = area.y + (ROW - height) / 2.0;
                let control = Rect::new(right - width, y, width, height);
                pen.named(area, *icon, title, control.x - GAP, palette.label);
                let sliding = self.sliding.as_ref().filter(|(moving, _)| *moving == row);
                let knob = sliding.map_or(switch::rest(*on), |(_, knob)| knob.at(now));
                switch::draw(painter, palette, control, knob);
            }
            Item::Stepper {
                icon, title, value, ..
            } => {
                let left = right - 2.0 * STEP - VALUE;
                pen.named(area, *icon, title, left - GAP, palette.label);
                for (index, (part, icon)) in parts.zip([Icon::Less, Icon::More]).enumerate() {
                    let look = pen.look(highlighted == Some(index));
                    button::draw(painter, palette, part, Face::Icon(icon, STEP_ICON), look);
                }
                let middle = Rect::new(left + STEP, area.y, VALUE, ROW);
                painter.write_centered(value, TEXT, middle, palette.label);
            }
            Item::Options {
                icon,
                title,
                options,
                selected,
            } => {
                let width: f64 = self.rows[row].parts.iter().map(|part| part.width).sum();
                let left = right - width;
                pen.named(area, *icon, title, left - GAP, palette.label);
                let whole = Rect::new(left, area.y + (ROW - OPTION) / 2.0, width, OPTION);
                painter.rounded(whole, RADIUS, palette.control);
                for (index, (part, (title, _))) in parts.zip(options).enumerate() {
                    let paint = if index == *selected {
                        painter.rounded(part, RADIUS, palette.accent);
                        palette.on_accent
                    } else {
                        palette.label
                    };
                    pen.touch(part, highlighted == Some(index));
                    painter.write_centered(title, TEXT, part, paint);
                }
            }
            Item::Buttons(buttons) => {
                for (index, (part, (title, _))) in parts.zip(buttons).enumerate() {
                    let look = Look {
                        main: index == 0,
                        ..pen.look(highlighted == Some(index))
                    };
                    button::draw(painter, palette, part, Face::Title(title, ""), look);
                }
            }
        }
    }
}

/// Yang dipakai untuk menggambar setiap baris.
struct Pen<'a, P> {
    painter: &'a P,
    palette: &'a Palette,
    /// Letak titik asal isinya, setelah digulir.
    origin: Point,
    shows_focus: bool,
}

impl<P: Painter> Pen<'_, P> {
    fn moved(&self, area: Rect) -> Rect {
        Rect {
            x: area.x + self.origin.x,
            y: area.y + self.origin.y,
            ..area
        }
    }

    /// Ikon dan nama baris, yang dipotong di `right`.
    fn named(&self, area: Rect, icon: Icon, title: &str, right: f64, paint: Paint) {
        let painter = self.painter;
        let column = Rect::new(area.x + INSET, area.y, ICON_COLUMN - GAP / 2.0, ROW);
        painter.icon(icon, ICON, column, paint);
        let x = area.x + INSET + ICON_COLUMN;
        let limit = Limit::Cut(right - x);
        let size = painter.measure(title, TEXT, limit);
        let at = Point::new(x, area.y + (ROW - size.height) / 2.0);
        painter.write(title, TEXT, limit, at, paint);
    }

    fn look(&self, highlighted: bool) -> Look {
        Look {
            highlighted,
            focused: highlighted && self.shows_focus,
            ..Look::default()
        }
    }

    /// Bagian di bawah kursor menjadi lebih terang. Yang dipilih dengan keyboard juga diberi garis tepi.
    fn touch(&self, part: Rect, highlighted: bool) {
        if !highlighted {
            return;
        }
        self.painter.rounded(part, RADIUS, self.palette.hovered);
        if self.shows_focus {
            button::ring(self.painter, self.palette, part, RADIUS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::painter::fake::Sketch;
    use crate::settings::Color;
    use crate::utils::palette::Theme;

    const TALL: f64 = 2_000.0;
    const DARK: Theme = Theme {
        dark: true,
        accent: Color(0, 120, 212),
    };

    fn items(on: bool, selected: usize) -> Vec<Item<char>> {
        let entry = |title, choice, enabled, closes| Item::Entry {
            icon: Icon::Music,
            title,
            choice,
            enabled,
            closes,
        };
        vec![
            Item::Heading {
                icon: Icon::Music,
                title: "Lagu".into(),
                details: vec!["Lirik".into()],
            },
            Item::Line,
            Item::Switch {
                icon: Icon::Lyrics,
                title: "Saklar",
                choice: 's',
                on,
            },
            Item::Stepper {
                icon: Icon::Clock,
                title: "Nilai",
                value: "0 ms".into(),
                choices: ['-', '+'],
            },
            entry("Mati", 'm', false, true),
            Item::Options {
                icon: Icon::Globe,
                title: "Bahasa",
                options: vec![("Indonesia", 'i'), ("English", 'e')],
                selected,
            },
            entry("Cek", 'c', true, false),
            Item::Note("Keterangan".into()),
            entry("Tutup", 't', true, true),
        ]
    }

    fn sheet(tallest: f64) -> Sheet<char> {
        Sheet::new(&Sketch::default(), items(false, 0), tallest)
    }

    fn middle(sheet: &Sheet<char>, row: usize, part: usize) -> Point {
        let part = sheet.rows[row].parts[part];
        let y = part.y + part.height / 2.0 - sheet.scroll;
        Point::new(part.x + part.width / 2.0, y)
    }

    fn click(sheet: &mut Sheet<char>, point: Point) -> Option<Pick<char>> {
        assert_eq!(sheet.press(point), None);
        sheet.release(point)
    }

    fn picks(choice: char, closes: bool) -> Option<Pick<char>> {
        let choice = Some(choice);
        Some(Pick { choice, closes })
    }

    #[test]
    fn rows_follow_each_other_and_their_parts_stay_inside() {
        let sheet = sheet(TALL);
        let mut bottom = PADDING;
        for Row { area, parts } in &sheet.rows {
            assert_eq!(area.y, bottom);
            bottom += area.height;
            let mut left = area.x;
            for part in parts {
                assert!(part.x >= left && part.y >= area.y);
                left = part.x + part.width;
                assert!(left <= area.x + area.width && part.y + part.height <= bottom);
            }
        }
        assert_eq!(sheet.size.height, (bottom + PADDING).ceil());
    }

    #[test]
    fn switches_and_values_change_while_the_popup_stays_open() {
        let mut sheet = sheet(TALL);
        for (row, part, expected) in [
            (2, 0, picks('s', false)),
            (3, 0, picks('-', false)),
            (3, 1, picks('+', false)),
            (5, 1, picks('e', false)),
            (6, 0, picks('c', false)),
            (8, 0, picks('t', true)),
        ] {
            let at = middle(&sheet, row, part);
            assert_eq!(click(&mut sheet, at), expected);
        }
        let notes = [0, 1, 4, 7].map(|row: usize| sheet.rows[row].area);
        for Rect { x, y, .. } in notes {
            assert_eq!(click(&mut sheet, Point::new(x + 2.0, y + 2.0)), None);
        }
    }

    #[test]
    fn a_press_counts_only_when_released_at_the_same_place() {
        let mut sheet = sheet(TALL);
        let (first, second) = (middle(&sheet, 2, 0), middle(&sheet, 8, 0));
        assert_eq!(sheet.press(first), None);
        sheet.moved(second);
        assert_eq!(sheet.release(second), None);
        assert_eq!(sheet.release(second), None, "tidak pernah ditekan");
        assert_eq!(sheet.press(Point::new(-3.0, 20.0)), Some(Pick::CLOSES));
    }

    #[test]
    fn the_keyboard_reaches_everything_and_goes_around() {
        let mut sheet = sheet(TALL);
        let mut seen = Vec::new();
        for _ in 0..6 {
            sheet.key(Key::Down);
            seen.extend(sheet.key(Key::Enter).and_then(|pick| pick.choice));
        }
        assert_eq!(seen, ['s', '-', 'i', 'c', 't', 's'], "yang mati dilewati");
        sheet.key(Key::Previous);
        assert_eq!(sheet.key(Key::Space), picks('t', true));
        sheet.key(Key::Home);
        sheet.key(Key::Next);
        sheet.key(Key::Right);
        assert_eq!(sheet.key(Key::Enter), picks('+', false));
        sheet.key(Key::Right);
        assert_eq!(sheet.key(Key::Enter), picks('+', false), "sudah di ujung");
        sheet.key(Key::End);
        assert_eq!(sheet.key(Key::Enter), picks('t', true));
        assert_eq!(sheet.key(Key::Escape), Some(Pick::CLOSES));
    }

    #[test]
    fn a_short_popup_scrolls_to_the_row_in_use() {
        let mut sheet = sheet(150.0);
        assert_eq!(sheet.size.height, 150.0);
        for _ in 0..12 {
            sheet.key(Key::Down);
            let Spot { row, .. } = sheet.highlighted.unwrap();
            let Rect { y, height, .. } = sheet.rows[row].area;
            let y = y - sheet.scroll;
            assert!(y >= 0.0 && y + height <= 150.0, "baris {row}");
        }
        sheet.wheel(10_000.0);
        assert_eq!(sheet.scroll, sheet.height - 150.0);
        let last = middle(&sheet, 8, 0);
        assert_eq!(click(&mut sheet, last), picks('t', true));
    }

    #[test]
    fn new_contents_keep_the_place_in_use() {
        let ruler = Sketch::default();
        let now = Instant::now();
        let mut sheet = sheet(TALL);
        assert!(!sheet.refresh(&ruler, items(false, 0), true, now));
        sheet.key(Key::Down);
        assert!(sheet.refresh(&ruler, items(true, 0), true, now));
        assert!(sheet.is_moving(now), "kenopnya bergeser");
        assert!(!sheet.is_moving(now + Duration::from_secs(1)));
        assert_eq!(sheet.key(Key::Enter), picks('s', false));
        assert!(sheet.refresh(&ruler, items(false, 1), false, now));
        assert!(!sheet.is_moving(now), "gerakannya dimatikan");

        // Isinya menjadi lebih pendek di bawah kursor.
        let last = middle(&sheet, 8, 0);
        sheet.moved(last);
        sheet.refresh(&ruler, items(true, 0)[..4].to_vec(), true, now);
        assert_eq!(sheet.highlighted, None);
        assert_eq!(click(&mut sheet, Point::new(5.0, 40.0)), None);
    }

    #[test]
    fn a_group_only_names_the_rows_below_it() {
        let mut items = items(true, 0);
        items.insert(2, Item::Group("Kelompok"));
        let (sketch, palette) = (Sketch::default(), Palette::new(DARK));
        let mut sheet = Sheet::new(&sketch, items, TALL);
        let Rect { x, y, .. } = sheet.rows[2].area;
        assert_eq!(click(&mut sheet, Point::new(x + 2.0, y + 2.0)), None);
        sheet.left();
        sheet.key(Key::Down);
        assert_eq!(sheet.key(Key::Enter), picks('s', false), "dilewati");

        sheet.draw(&sketch, &palette, Point::new(0.0, 0.0), Instant::now());
        let texts = sketch.texts.borrow();
        let (_, title, _) = texts.iter().find(|(text, ..)| text == "Kelompok").unwrap();
        assert!(title.y >= y && title.y + title.height <= y + GROUP);
    }

    #[test]
    fn enter_answers_a_question_without_changing_anything() {
        let question = vec![
            Item::Heading {
                icon: Icon::Warning,
                title: "Buang?".into(),
                details: vec!["Hasil editnya hilang. ".repeat(6)],
            },
            Item::Buttons(vec![("Buang", Some('b')), ("Batal", None)]),
        ];
        let mut sheet = Sheet::new(&Sketch::default(), question, TALL);
        assert_eq!(sheet.key(Key::Enter), Some(Pick::CLOSES));
        sheet.key(Key::Left);
        assert_eq!(sheet.key(Key::Enter), picks('b', true));
    }

    #[test]
    fn enter_runs_a_form() {
        let mut form = items(true, 0);
        form.push(Item::Buttons(vec![("Ubah", Some('u')), ("Batal", None)]));
        let mut sheet = Sheet::new(&Sketch::default(), form, TALL);
        assert_eq!(sheet.key(Key::Enter), picks('u', true));
        sheet.key(Key::Right);
        assert_eq!(sheet.key(Key::Enter), Some(Pick::CLOSES));
    }

    #[test]
    fn nothing_is_written_outside_the_popup() {
        let (sketch, palette) = (Sketch::default(), Palette::new(DARK));
        let mut items = items(true, 1);
        items.insert(
            2,
            Item::Group("Kelompok dengan nama yang juga jauh terlalu panjang"),
        );
        if let Item::Heading { title, details, .. } = &mut items[0] {
            *title = "Judul yang sangat panjang ".repeat(5);
            details.push("Keterangan yang sangat panjang ".repeat(5));
        }
        let sheet = Sheet::new(&sketch, items, TALL);
        let Size { width, height } = sheet.size();
        assert_eq!(width, WIDTHS.1);
        let origin = Point::new(24.0, 10.0);
        sheet.draw(&sketch, &palette, origin, Instant::now());
        for (text, area, _) in &*sketch.texts.borrow() {
            assert!(area.x >= origin.x && area.y >= origin.y, "{text}");
            assert!(area.x + area.width <= origin.x + width, "{text}");
            assert!(area.y + area.height <= origin.y + height, "{text}");
        }
    }
}
