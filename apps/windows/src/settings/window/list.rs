//! Daftar pilihan sebuah popup yang sedang terbuka. Seperti di macOS, pilihan sekarang muncul tepat di
//! atas tombolnya.

use std::rc::Rc;
use std::time::{Duration, Instant};

use notch_tail_core::notch::geometry::{Point, Rect, Size};
use windows::core::Result;

use super::form::{TEXT_SIZE, Tools};
use crate::components::button::icons;
use crate::components::card::{self, CORNER_RADIUS};
use crate::settings::page::{Control, Item};
use crate::utils::drawing::Font;

const ROW: f64 = 26.0;
const HEADING: f64 = 24.0;
const PADDING: f64 = 5.0;
/// Tempat tanda centang, di kiri nama pilihannya.
const CHECK_WIDTH: f64 = 24.0;
/// Jarak paling dekat ke tepi jendela.
const MARGIN: f64 = 8.0;
const HEADING_FONT: Font = Font::Bold(11.0);
/// Kursor yang bergeser lebih dekat dari ini dianggap diam.
const STILL: f64 = 4.0;
/// Huruf yang diketik setelah diam selama ini memulai pencarian baru.
const TYPING_PAUSE: Duration = Duration::from_secs(1);

pub struct List {
    /// Baris pemilik popup-nya.
    pub row: usize,
    items: Rc<[Item]>,
    selected: usize,
    /// Pilihan di bawah kursor, atau yang dipilih dengan keyboard.
    pub highlighted: Option<usize>,
    pub area: Rect,
    /// Jarak setiap pilihan dari atas isinya.
    tops: Vec<f64>,
    height: f64,
    scroll: f64,
    /// Letak kursor saat tombol mouse yang membukanya ditekan, selama tombol itu belum dilepas.
    opened_at: Option<Point>,
    /// Huruf yang sedang diketik untuk mencari pilihan, dan kapan yang terakhir.
    typed: String,
    typed_at: Option<Instant>,
}

/// Akibat tombol mouse dilepas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Released {
    StaysOpen,
    Closes,
    Chooses(usize),
}

impl List {
    /// `control` adalah letak tombolnya di jendela seluas `window`.
    pub fn new(
        row: usize,
        (items, selected): (Rc<[Item]>, usize),
        control: Rect,
        window: Size,
        opened_at: Option<Point>,
    ) -> Self {
        let mut y = PADDING;
        let mut tops = Vec::with_capacity(items.len());
        for item in &*items {
            if item.heading.is_some() {
                y += HEADING;
            }
            tops.push(y);
            y += ROW;
        }
        let height = y + PADDING;
        let visible = height.min(window.height - 2.0 * MARGIN);
        let middle = tops.get(selected).copied().unwrap_or(PADDING) + ROW / 2.0;
        let wanted = control.y + control.height / 2.0 - middle;
        let top = wanted.clamp(MARGIN, window.height - MARGIN - visible);
        let mut list = Self {
            row,
            items,
            selected,
            highlighted: Some(selected),
            area: Rect::new(
                control.x - CHECK_WIDTH + 10.0 - PADDING,
                top,
                control.width + CHECK_WIDTH - 10.0 + 2.0 * PADDING,
                visible,
            ),
            tops,
            height,
            scroll: 0.0,
            opened_at,
            typed: String::new(),
            typed_at: None,
        };
        list.scroll_by(top - wanted);
        list
    }

    /// Pilihannya masih sama dengan yang ada di `control`.
    pub fn belongs_to(&self, control: &Control) -> bool {
        matches!(control, Control::Popup { items, .. } if *items == self.items)
    }

    pub fn item_at(&self, point: Point) -> Option<usize> {
        if !self.area.contains(point) {
            return None;
        }
        let y = point.y - self.area.y + self.scroll;
        let hit = |top: &f64| (*top..*top + ROW).contains(&y);
        self.tops.iter().position(hit)
    }

    pub fn moved(&mut self, point: Point) {
        self.highlighted = self.item_at(point);
    }

    pub fn released(&mut self, point: Point) -> Released {
        let opening = self.opened_at.take();
        let rested = |from: Point| (from.x - point.x).hypot(from.y - point.y) < STILL;
        if opening.is_some_and(rested) {
            return Released::StaysOpen;
        }
        match self.item_at(point) {
            Some(index) => Released::Chooses(index),
            None if self.area.contains(point) => Released::StaysOpen,
            None => Released::Closes,
        }
    }

    pub fn scroll_by(&mut self, change: f64) {
        let most = (self.height - self.area.height).max(0.0);
        self.scroll = (self.scroll + change).clamp(0.0, most);
    }

    /// Memindahkan sorotan sejauh `steps` pilihan.
    pub fn step(&mut self, steps: isize) {
        let now = self.highlighted.unwrap_or(self.selected);
        let last = self.items.len().saturating_sub(1);
        self.highlight(now.saturating_add_signed(steps).min(last));
    }

    /// Nama sebuah pilihan sedang diketik.
    pub fn is_typing(&self, now: Instant) -> bool {
        let paused = |last| now.saturating_duration_since(last) > TYPING_PAUSE;
        self.typed_at.is_some_and(|last| !paused(last))
    }

    /// Menyorot pilihan yang diawali huruf-huruf yang sedang diketik. Satu huruf yang diulang pindah
    /// ke pilihan berikutnya dengan huruf itu.
    pub fn find(&mut self, letter: char, now: Instant) {
        if !self.is_typing(now) {
            self.typed.clear();
        }
        self.typed_at = Some(now);
        self.typed.extend(letter.to_lowercase());
        let first: String = self.typed.chars().take(1).collect();
        let repeated = self.typed.chars().all(|typed| first.starts_with(typed));
        let (wanted, step) = if repeated {
            (&first, 1)
        } else {
            (&self.typed, 0)
        };
        let count = self.items.len();
        let from = self.highlighted.unwrap_or(self.selected) + step;
        let starts = |index: &usize| {
            let title = self.items[*index].title.to_lowercase();
            title.starts_with(wanted.as_str())
        };
        let found = (from..from + count).map(|index| index % count).find(starts);
        if let Some(index) = found {
            self.highlight(index);
        }
    }

    fn highlight(&mut self, index: usize) {
        self.highlighted = Some(index);
        let Some(top) = self.tops.get(index) else {
            return;
        };
        let (above, below) = (top - PADDING, top + ROW + PADDING - self.area.height);
        if self.scroll > above {
            self.scroll_by(above - self.scroll);
        } else if self.scroll < below {
            self.scroll_by(below - self.scroll);
        }
    }

    pub fn draw(&self, tools: &Tools) -> Result<()> {
        let &Tools {
            canvas,
            writer,
            palette,
            ..
        } = tools;
        let area = self.area;
        card::shadow(canvas, area, 1.0)?;
        card::fill(canvas, palette, area);
        let inside = Rect::new(area.x, area.y + 1.0, area.width, area.height - 2.0);
        canvas.within(inside, |canvas| {
            for (index, (item, top)) in self.items.iter().zip(&self.tops).enumerate() {
                let y = area.y + top - self.scroll;
                if y > area.y + area.height || y + ROW < area.y - HEADING {
                    continue;
                }
                let (x, width) = (area.x + PADDING, area.width - 2.0 * PADDING);
                if let Some(heading) = item.heading {
                    let text = writer.cut(heading, HEADING_FONT, width - 16.0)?;
                    let y = y - text.size.height - 3.0;
                    canvas.write(&text, Point::new(x + 8.0, y), palette.secondary);
                }
                let row = Rect::new(x, y, width, ROW);
                let paint = if self.highlighted == Some(index) {
                    canvas.rounded(row, CORNER_RADIUS - 3.0, palette.accent);
                    palette.on_accent
                } else {
                    palette.label
                };
                if index == self.selected {
                    let check = Rect::new(x, y, CHECK_WIDTH, ROW);
                    tools.icon(icons::CHECK, 11.0, check, paint)?;
                }
                let room = width - CHECK_WIDTH - 8.0;
                let text = writer.typed_cut(&item.title, &item.typeface, TEXT_SIZE, room)?;
                let at = Point::new(x + CHECK_WIDTH, y + (ROW - text.size.height) / 2.0);
                canvas.write(&text, at, paint);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size = Size::new(700.0, 400.0);
    const CONTROL: Rect = Rect::new(460.0, 180.0, 200.0, 24.0);

    fn list(count: usize, selected: usize, opened_at: Option<Point>) -> List {
        let item = |index| Item {
            heading: (index == 1).then_some("Judul"),
            ..Item::new(format!("{} pilihan", char::from(b'a' + index as u8 % 26)))
        };
        let items = (0..count).map(item).collect();
        List::new(0, (items, selected), CONTROL, WINDOW, opened_at)
    }

    #[test]
    fn the_current_choice_opens_over_its_button() {
        let middle = Point::new(500.0, CONTROL.y + CONTROL.height / 2.0);
        for (count, selected) in [(3, 0), (3, 2), (60, 30)] {
            let list = list(count, selected, None);
            assert_eq!(
                list.item_at(middle),
                Some(selected),
                "{selected} dari {count}"
            );
        }
        for (count, selected) in [(60, 0), (60, 59), (5, 4)] {
            let Rect { y, height, .. } = list(count, selected, None).area;
            assert!(y >= MARGIN && y + height <= WINDOW.height - MARGIN);
        }
    }

    #[test]
    fn a_click_keeps_the_list_open_and_a_drag_chooses() {
        let start = Point::new(500.0, 192.0);
        let mut clicked = list(4, 0, Some(start));
        assert_eq!(clicked.released(start), Released::StaysOpen);
        assert_eq!(
            clicked.released(start),
            Released::Chooses(0),
            "klik berikutnya"
        );
        let below = Point::new(500.0, 192.0 + HEADING + ROW);
        assert_eq!(
            list(4, 0, Some(start)).released(below),
            Released::Chooses(1)
        );
        let outside = Point::new(10.0, 10.0);
        assert_eq!(list(4, 0, Some(start)).released(outside), Released::Closes);
    }

    #[test]
    fn the_keyboard_reaches_every_choice() {
        let mut list = list(60, 0, None);
        list.step(-1);
        assert_eq!(list.highlighted, Some(0));
        for _ in 0..80 {
            list.step(1);
            let index = list.highlighted.unwrap();
            let y = list.area.y + list.tops[index] - list.scroll;
            assert!(y >= list.area.y && y + ROW <= list.area.y + list.area.height);
        }
        assert_eq!(list.highlighted, Some(59));
    }

    #[test]
    fn typing_a_name_finds_it() {
        let names = ["Arial", "Microsoft JhengHei", "Microsoft YaHei", "SimSun"];
        let items = names.into_iter().map(Item::new).collect();
        let mut list = List::new(0, (items, 0), CONTROL, WINDOW, None);
        let start = Instant::now();
        let mut find = |typed: &str, seconds| {
            for letter in typed.chars() {
                list.find(letter, start + Duration::from_secs(seconds));
            }
            names[list.highlighted.unwrap()]
        };
        assert_eq!(find("sim", 0), "SimSun");
        assert_eq!(find("m", 10), "Microsoft JhengHei");
        assert_eq!(find("M", 11), "Microsoft YaHei", "huruf yang sama");
        assert_eq!(find("m", 12), "Microsoft JhengHei", "mulai dari atas lagi");
        assert_eq!(find("microsoft y", 20), "Microsoft YaHei");
        assert_eq!(find("?", 30), "Microsoft YaHei", "tidak ada");
        assert!(list.is_typing(start + Duration::from_secs(31)));
        assert!(!list.is_typing(start + Duration::from_secs(32)));
    }
}
