//! Pembuat isi jendela pengaturan: kelompok berjudul yang berisi baris, dengan nama pengaturan di kiri
//! dan kontrolnya di kanan.

use std::rc::Rc;

use notch_tail_core::notch::geometry::{Point, Rect};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::core::Result;

use super::palette::Palette;
use crate::components::button::icons;
use crate::settings::{Color, Preview, Range, Settings, Typeface};
use crate::utils::drawing::{Canvas, Font, Paint, Text, WHITE, Writer};

/// Lebar popup.
pub const CONTROL_WIDTH: f64 = 200.0;
const COLOR_WIDTH: f64 = 44.0;
const SLIDER_WIDTH: f64 = 150.0;
const VALUE_WIDTH: f64 = 44.0;
const SWITCH: (f64, f64) = (36.0, 20.0);
const ROW_HEIGHT: f64 = 36.0;
pub const CONTROL_HEIGHT: f64 = 24.0;
/// Jarak isi baris dari tepi kartunya, ke samping dan ke atas.
const PADDING: (f64, f64) = (12.0, 8.0);
const TITLE_GAP: f64 = 6.0;
const GROUP_GAP: f64 = 20.0;
pub const CORNER_RADIUS: f64 = 8.0;
const CONTROL_RADIUS: f64 = 6.0;
const APP_ICON: f64 = 72.0;

pub const TEXT: Font = Font::Regular(13.0);
const TITLE: Font = Font::Bold(12.0);
const HINT: Font = Font::Regular(11.0);
/// Ukuran huruf di popup, yang bisa ditulis dengan font pilihannya sendiri.
pub const TEXT_SIZE: f64 = 13.0;

/// Mengubah sebuah pengaturan.
pub type Set<T> = Rc<dyn Fn(&mut Settings, T)>;

/// Satu pilihan di popup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub title: String,
    /// Ditulis dengan huruf ini.
    pub typeface: Typeface,
    /// Judul kelompok yang dimulai pilihan ini.
    pub heading: Option<&'static str>,
}

impl Item {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub enum Control {
    Switch(bool, Set<bool>),
    /// Membuka aplikasi saat login, yang tidak disimpan di file pengaturan.
    Login(bool),
    Popup {
        items: Rc<[Item]>,
        selected: usize,
        set: Set<usize>,
    },
    Slider {
        value: f64,
        range: Range,
        describe: fn(f64) -> String,
        set: Set<f64>,
    },
    Color(Color, Set<Color>),
    /// Tulisan yang membuka sebuah alamat.
    Link(&'static str),
    /// Tulisan yang tidak bisa diubah.
    Fact(String),
    /// Nama barisnya adalah keterangan untuk baris di atasnya.
    Hint,
    /// Ikon aplikasi.
    Icon,
}

impl Control {
    fn size(&self, text: Option<&Text>) -> (f64, f64) {
        match self {
            Self::Switch(..) | Self::Login(_) => SWITCH,
            Self::Popup { .. } => (CONTROL_WIDTH, CONTROL_HEIGHT),
            Self::Slider { .. } => (SLIDER_WIDTH + PADDING.1 + VALUE_WIDTH, CONTROL_HEIGHT),
            Self::Color(..) => (COLOR_WIDTH, CONTROL_HEIGHT),
            Self::Link(_) | Self::Fact(_) => {
                text.map_or((0.0, 0.0), |text| (text.size.width, text.size.height))
            }
            Self::Hint => (0.0, 0.0),
            Self::Icon => (APP_ICON, APP_ICON),
        }
    }

    fn is_usable(&self) -> bool {
        !matches!(self, Self::Fact(_) | Self::Hint | Self::Icon)
    }
}

/// Nilai slider saat kursor berada di `x`, dibulatkan ke kelipatannya.
pub fn slider_value(control: Rect, (min, max, step): Range, x: f64) -> f64 {
    let fraction = ((x - control.x - KNOB / 2.0) / (SLIDER_WIDTH - KNOB)).clamp(0.0, 1.0);
    snapped(min + fraction * (max - min), (min, max, step))
}

/// Kelipatan terdekat yang masih di dalam batasnya.
pub fn snapped(value: f64, (min, max, step): Range) -> f64 {
    let steps = ((value - min) / step).round();
    // Kelipatan 0,1 tidak bisa ditulis tepat, jadi sisanya dibuang.
    let value = ((min + steps * step) * 1e6).round() / 1e6;
    value.clamp(min, max)
}

#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub control: Control,
    /// Mengubahnya ada pengaruhnya, dengan pengaturan lain seperti sekarang.
    pub applies: bool,
    /// Keadaan notch yang memperlihatkan hasilnya. `None` bila tidak terlihat di notch, atau terlihat
    /// di kedua keadaan.
    pub preview: Option<Preview>,
}

impl Row {
    pub fn when(&mut self, applies: bool) -> &mut Self {
        self.applies = applies;
        self
    }

    pub fn shown(&mut self, preview: Preview) -> &mut Self {
        self.preview = Some(preview);
        self
    }

    pub fn is_usable(&self) -> bool {
        self.applies && self.control.is_usable()
    }
}

/// Semua kelompok, dari atas ke bawah.
#[derive(Default)]
pub struct Form {
    pub groups: Vec<(&'static str, Vec<Row>)>,
}

impl Form {
    /// Baris-baris berikutnya masuk ke kelompok ini.
    pub fn group(&mut self, title: &'static str) {
        self.groups.push((title, Vec::new()));
    }

    pub fn add(&mut self, title: impl Into<String>, control: Control) -> &mut Row {
        if self.groups.is_empty() {
            self.group("");
        }
        let (_, rows) = self.groups.last_mut().expect("baru saja dibuat");
        rows.push(Row {
            title: title.into(),
            control,
            applies: true,
            preview: None,
        });
        rows.last_mut().expect("baru saja ditambahkan")
    }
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
                    Control::Slider {
                        value, describe, ..
                    } => Some(writer.line(&describe(*value), TEXT)?),
                    _ => None,
                };
                let (wide, high) = row.control.size(value.as_ref());
                let room = width - 2.0 * side - if wide > 0.0 { wide + side } else { 0.0 };
                let font = if hint { HINT } else { TEXT };
                let title = writer.wrapped(&row.title, font, room)?;
                let height = match row.control {
                    Control::Hint => title.size.height + above,
                    Control::Icon => high + 4.0 * above,
                    _ => ROW_HEIGHT.max(title.size.height + 2.0 * above),
                };
                let title_y = if hint {
                    y
                } else {
                    y + (height - title.size.height) / 2.0
                };
                let x = if matches!(row.control, Control::Icon) {
                    left + (width - wide) / 2.0
                } else {
                    left + width - side - wide
                };
                page.rows.push(Placed {
                    row,
                    control: Rect::new(x, y + (height - high) / 2.0, wide, high),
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

/// Garis tengah kenop slider dan saklar.
const KNOB: f64 = 16.0;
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
                let rest = if *on { 1.0 } else { 0.0 };
                let sliding = touch.sliding.filter(|(moving, _)| *moving == index);
                let position = sliding.map_or(rest, |(_, position)| position);
                let radius = area.height / 2.0;
                canvas.rounded(area, radius, palette.control);
                canvas.rounded(area, radius, palette.accent.faded(position));
                let gap = (area.height - KNOB) / 2.0;
                let x = area.x + gap + position * (area.width - KNOB - 2.0 * gap);
                knob(canvas, Point::new(x, area.y + gap));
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
            Control::Slider { value, range, .. } => {
                let (min, max, _) = *range;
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
                knob(canvas, Point::new(area.x + x, middle - KNOB / 2.0));
                if let Some(text) = &self.value {
                    let x = area.x + area.width - text.size.width;
                    let y = middle - text.size.height / 2.0;
                    canvas.write(text, Point::new(x, y), palette.secondary);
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

/// Kenop putih, dengan tepi gelap supaya terlihat di latar terang.
fn knob(canvas: &Canvas, Point { x, y }: Point) {
    let radius = KNOB / 2.0;
    let edge = Rect::new(x - 0.5, y, KNOB + 1.0, KNOB + 1.0);
    canvas.rounded(edge, radius + 0.5, Paint::gray(0.0, 0.18));
    canvas.rounded(Rect::new(x, y, KNOB, KNOB), radius, WHITE);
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
    /// Ikon setinggi `size` di tengah `area`.
    pub fn icon(&self, icon: char, size: f64, area: Rect, paint: Paint) -> Result<()> {
        let icon = self
            .writer
            .line(icon.encode_utf8(&mut [0; 4]), Font::Icon(size))?;
        self.canvas.write_centered(&icon, area, paint);
        Ok(())
    }
}

/// Alamat tanpa `https://`.
fn short(address: &str) -> &str {
    address.trim_start_matches("https://")
}
