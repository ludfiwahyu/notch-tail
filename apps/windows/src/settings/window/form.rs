//! Pembuat isi jendela pengaturan: kelompok berjudul yang berisi baris, dengan nama pengaturan di kiri
//! dan kontrolnya di kanan.

use notch_tail_core::components::switch::{self, KNOB, knob};
use notch_tail_core::notch::geometry::{Point, Rect};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::core::Result;

use crate::components::brush::Brush;
use crate::components::button::icons;
use crate::components::card::CORNER_RADIUS;
use crate::settings::Number;
use crate::settings::board::{Board, Part};
use crate::settings::page::{Control, Form, Row};
use crate::utils::drawing::{Canvas, Font, Paint, Text, Writer};
use crate::utils::palette::Palette;

/// Lebar popup.
pub const CONTROL_WIDTH: f64 = 200.0;
const COLOR_WIDTH: f64 = 44.0;
const SLIDER_WIDTH: f64 = 150.0;
const VALUE_WIDTH: f64 = 44.0;
const ROW_HEIGHT: f64 = 36.0;
pub const CONTROL_HEIGHT: f64 = 24.0;
/// Jarak isi baris dari tepi kartunya, ke samping dan ke atas.
const PADDING: (f64, f64) = (12.0, 8.0);
const TITLE_GAP: f64 = 6.0;
const GROUP_GAP: f64 = 20.0;
const CONTROL_RADIUS: f64 = 6.0;
const APP_ICON: f64 = 72.0;

pub const TEXT: Font = Font::Regular(13.0);
const TITLE: Font = Font::Bold(12.0);
const HINT: Font = Font::Regular(11.0);
/// Ukuran huruf di popup, yang bisa ditulis dengan font pilihannya sendiri.
pub const TEXT_SIZE: f64 = 13.0;

/// Lebar dan tinggi kontrolnya. `text` adalah tulisan di dalamnya.
fn size(control: &Control, text: Option<&Text>) -> (f64, f64) {
    match control {
        Control::Switch(..) | Control::Login(_) => (switch::SIZE.width, switch::SIZE.height),
        Control::Popup { .. } | Control::Shortcut(..) | Control::Chord(_) | Control::Permit(..) => {
            (CONTROL_WIDTH, CONTROL_HEIGHT)
        }
        Control::Slider(..) => (SLIDER_WIDTH + PADDING.1 + VALUE_WIDTH, CONTROL_HEIGHT),
        // Lebarnya mengikuti kartunya.
        Control::Board(_) => (0.0, Board::HEIGHT),
        Control::Color(..) => (COLOR_WIDTH, CONTROL_HEIGHT),
        Control::Link(_) | Control::Fact(_) => {
            text.map_or((0.0, 0.0), |text| (text.size.width, text.size.height))
        }
        Control::Hint => (0.0, 0.0),
        Control::Icon => (APP_ICON, APP_ICON),
    }
}

/// Nilai slider saat kursor berada di `x`.
pub fn slider_value(control: Rect, number: Number, x: f64) -> f64 {
    let (min, max, _) = number.range();
    let fraction = ((x - control.x - KNOB / 2.0) / (SLIDER_WIDTH - KNOB)).clamp(0.0, 1.0);
    min + fraction * (max - min)
}

/// Baris yang sudah punya tempat.
pub struct Placed {
    pub row: Row,
    pub control: Rect,
    title: (Text, Point),
    /// Tulisan di kontrolnya.
    value: Option<Text>,
}

/// Keadaan kontrol yang mengikuti mouse dan keyboard.
#[derive(Clone, Copy, Default)]
pub struct Touch {
    /// Kontrol di bawah kursor.
    pub hovered: Option<usize>,
    /// Kontrol yang dipilih dengan keyboard.
    pub focused: Option<usize>,
    /// Saklar yang sedang bergerak, dan letak kenopnya dari 0 sampai 1.
    pub sliding: Option<(usize, f64)>,
    /// Pintasan yang menunggu kombinasi tombol, dan tulisannya selama itu.
    pub recording: Option<(usize, &'static str)>,
    /// Bagian kisi di bawah kursor, atau yang sedang diseret.
    pub part: Option<Part>,
}

/// Form yang sudah disusun di dalam lebar jendelanya. Titik asalnya di kiri atas jendela.
#[derive(Default)]
pub struct Page {
    pub rows: Vec<Placed>,
    titles: Vec<(Text, Point)>,
    cards: Vec<Rect>,
    lines: Vec<Rect>,
    pub height: f64,
}

impl Page {
    /// Di antara `left` dan `left + width`.
    pub fn new(writer: &Writer, form: Form, left: f64, width: f64) -> Result<Self> {
        let (side, above) = PADDING;
        let mut page = Self::default();
        let mut y = 0.0;
        for (title, rows) in form.groups {
            if !title.is_empty() {
                let title = writer.cut(title, TITLE, width)?;
                let height = title.size.height;
                page.titles.push((title, Point::new(left, y)));
                y += height + TITLE_GAP;
            }
            let top = y;
            for (index, row) in rows.into_iter().enumerate() {
                let hint = matches!(row.control, Control::Hint);
                if index > 0 && !hint {
                    page.lines
                        .push(Rect::new(left + side, y, width - 2.0 * side, 1.0));
                }
                let value = match &row.control {
                    Control::Link(text) => Some(writer.line(short(text), TEXT)?),
                    Control::Fact(text) => Some(writer.line(text, TEXT)?),
                    Control::Slider(number, value) => {
                        Some(writer.line(&number.describe(*value), TEXT)?)
                    }
                    Control::Shortcut(_, text) | Control::Chord(text) => {
                        Some(writer.cut(text, TEXT, CONTROL_WIDTH - 20.0)?)
                    }
                    Control::Permit(_, text) => {
                        Some(writer.cut(text, TEXT, CONTROL_WIDTH - 20.0)?)
                    }
                    _ => None,
                };
                let (wide, high) = size(&row.control, value.as_ref());
                let room = width - 2.0 * side - if wide > 0.0 { wide + side } else { 0.0 };
                let font = if hint { HINT } else { TEXT };
                let title = writer.wrapped(&row.title, font, room)?;
                let board = matches!(row.control, Control::Board(_));
                let height = match row.control {
                    Control::Board(_) => title.size.height + high + 3.0 * above,
                    Control::Hint => title.size.height + above,
                    Control::Icon => high + 4.0 * above,
                    _ => ROW_HEIGHT.max(title.size.height + 2.0 * above),
                };
                let title_y = if hint {
                    y
                } else if board {
                    y + above
                } else {
                    y + (height - title.size.height) / 2.0
                };
                let x = if matches!(row.control, Control::Icon) {
                    left + (width - wide) / 2.0
                } else {
                    left + width - side - wide
                };
                let control = if board {
                    // Di bawah namanya, tepat di batas poin supaya garis kisinya tajam.
                    let top = (y + height - above - high).round();
                    Rect::new(left + above, top, width - 2.0 * above, high)
                } else {
                    Rect::new(x, y + (height - high) / 2.0, wide, high)
                };
                page.rows.push(Placed {
                    row,
                    control,
                    title: (title, Point::new(left + side, title_y)),
                    value,
                });
                y += height;
            }
            page.cards.push(Rect::new(left, top, width, y - top));
            y += GROUP_GAP;
        }
        page.height = (y - GROUP_GAP).max(0.0);
        Ok(page)
    }

    /// Kontrol yang bisa dipakai di titik itu.
    pub fn control_at(&self, point: Point) -> Option<usize> {
        let hit = |placed: &Placed| placed.row.is_usable() && placed.control.contains(point);
        self.rows.iter().position(hit)
    }

    pub fn draw(&self, tools: &Tools, touch: Touch) -> Result<()> {
        let &Tools {
            canvas, palette, ..
        } = tools;
        for card in &self.cards {
            canvas.rounded(*card, CORNER_RADIUS, palette.card);
            canvas.bordered(*card, CORNER_RADIUS, 1.0, palette.line);
        }
        for line in &self.lines {
            canvas.rounded(*line, 0.0, palette.line);
        }
        for (title, at) in &self.titles {
            canvas.write(title, *at, palette.secondary);
        }
        for (index, placed) in self.rows.iter().enumerate() {
            let row = &placed.row;
            let (title, at) = &placed.title;
            let paint = match row.control {
                Control::Hint => palette.secondary,
                _ if row.applies => palette.label,
                _ => palette.disabled,
            };
            canvas.write(title, *at, paint);
            let strength = if row.applies { 1.0 } else { 0.4 };
            canvas.faded(strength, |_| placed.draw(tools, index, touch))?;
            if touch.focused == Some(index) {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = placed.control;
                let ring = Rect::new(x - 4.0, y - 4.0, width + 8.0, height + 8.0);
                canvas.bordered(ring, CORNER_RADIUS, 2.0, palette.accent);
            }
        }
        Ok(())
    }
}

/// Tebal garis slider.
const TRACK: f64 = 4.0;

impl Placed {
    /// Tempat nama pengaturannya.
    #[cfg(test)]
    pub fn title_area(&self) -> Rect {
        let (text, at) = &self.title;
        Rect::new(at.x, at.y, text.size.width, text.size.height)
    }

    fn draw(&self, tools: &Tools, index: usize, touch: Touch) -> Result<()> {
        let &Tools {
            canvas,
            writer,
            palette,
            app_icon,
        } = tools;
        let area = self.control;
        let hovered = touch.hovered == Some(index);
        match &self.row.control {
            Control::Switch(on, _) | Control::Login(on) => {
                let sliding = touch.sliding.filter(|(moving, _)| *moving == index);
                let position = sliding.map_or(switch::rest(*on), |(_, position)| position);
                switch::draw(&tools.brush(), palette, area, position);
            }
            Control::Popup {
                items, selected, ..
            } => {
                canvas.rounded(area, CONTROL_RADIUS, palette.control);
                if hovered {
                    canvas.rounded(area, CONTROL_RADIUS, palette.hovered);
                }
                if let Some(item) = items.get(*selected) {
                    let room = area.width - 34.0;
                    let text = writer.typed_cut(&item.title, &item.typeface, TEXT_SIZE, room)?;
                    let y = area.y + (area.height - text.size.height) / 2.0;
                    canvas.write(&text, Point::new(area.x + 10.0, y), palette.label);
                }
                let arrow = Rect::new(area.x + area.width - 24.0, area.y, 20.0, area.height);
                tools.icon(icons::DOWN, 9.0, arrow, palette.secondary)?;
            }
            Control::Shortcut(..) | Control::Chord(_) | Control::Permit(..) => {
                canvas.rounded(area, CONTROL_RADIUS, palette.control);
                if hovered {
                    canvas.rounded(area, CONTROL_RADIUS, palette.hovered);
                }
                let recording = touch.recording.filter(|(row, _)| *row == index);
                if let Some((_, text)) = recording {
                    canvas.bordered(area, CONTROL_RADIUS, 2.0, palette.accent);
                    let text = tools.writer.line(text, TEXT)?;
                    canvas.write_centered(&text, area, palette.secondary);
                } else if let Some(text) = &self.value {
                    canvas.write_centered(text, area, palette.label);
                }
            }
            Control::Slider(number, value) => {
                let (min, max, _) = number.range();
                let fraction = ((value - min) / (max - min)).clamp(0.0, 1.0);
                let middle = area.y + area.height / 2.0;
                let track = Rect::new(area.x, middle - TRACK / 2.0, SLIDER_WIDTH, TRACK);
                canvas.rounded(track, TRACK / 2.0, palette.control);
                let x = fraction * (SLIDER_WIDTH - KNOB);
                let filled = Rect {
                    width: x + KNOB / 2.0,
                    ..track
                };
                canvas.rounded(filled, TRACK / 2.0, palette.accent);
                let at = Point::new(area.x + x, middle - KNOB / 2.0);
                knob(&tools.brush(), at);
                if let Some(text) = &self.value {
                    let x = area.x + area.width - text.size.width;
                    let y = middle - text.size.height / 2.0;
                    canvas.write(text, Point::new(x, y), palette.secondary);
                }
            }
            Control::Board(sizes) => {
                let active = touch.part.filter(|_| self.row.applies);
                for shape in Board::new(*sizes, area).shapes(palette.accent, active) {
                    let (area, radius, paint) = (shape.area, shape.radius, shape.paint);
                    match shape.border {
                        Some(width) => canvas.bordered(area, radius, width, paint),
                        None => canvas.rounded(area, radius, paint),
                    }
                }
            }
            Control::Color(color, _) => {
                canvas.rounded(area, CONTROL_RADIUS, (*color).into());
                let edge = if hovered {
                    palette.secondary
                } else {
                    palette.disabled
                };
                canvas.bordered(area, CONTROL_RADIUS, 1.0, edge);
            }
            Control::Link(_) => {
                if let Some(text) = &self.value {
                    canvas.write(text, Point::new(area.x, area.y), palette.accent);
                    if hovered {
                        let y = area.y + area.height - 2.0;
                        canvas.rounded(Rect::new(area.x, y, area.width, 1.0), 0.0, palette.accent);
                    }
                }
            }
            Control::Fact(_) => {
                if let Some(text) = &self.value {
                    canvas.write(text, Point::new(area.x, area.y), palette.secondary);
                }
            }
            Control::Icon => {
                if let Some(picture) = app_icon {
                    canvas.picture(picture, area, 0.0, 1.0)?;
                }
            }
            Control::Hint => {}
        }
        Ok(())
    }
}

/// Yang dipakai untuk menggambar seluruh jendela.
#[derive(Clone, Copy)]
pub struct Tools<'a> {
    pub canvas: &'a Canvas,
    pub writer: &'a Writer,
    pub palette: &'a Palette,
    pub app_icon: Option<&'a ID2D1Bitmap1>,
}

impl Tools<'_> {
    pub fn brush(&self) -> Brush<'_> {
        Brush {
            canvas: self.canvas,
            writer: self.writer,
        }
    }

    /// Ikon setinggi `size` di tengah `area`.
    pub fn icon(&self, icon: char, size: f64, area: Rect, paint: Paint) -> Result<()> {
        let icon = self.writer.icon(icon, size)?;
        self.canvas.write_centered(&icon, area, paint);
        Ok(())
    }
}

/// Alamat tanpa `https://`.
fn short(address: &str) -> &str {
    address.trim_start_matches("https://")
}
