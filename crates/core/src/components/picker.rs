//! Pemilih warna: bidang jenuh dan terang, penggeser rona, warna siap pakai, dan kode warnanya.
//! Setiap perubahan langsung berlaku, dan Escape mengembalikan warna semula.

use super::Key;
use super::painter::Painter;
use super::switch::{KNOB, knob};
use crate::notch::geometry::{Point, Rect, Size};
use crate::settings::Color;
use crate::utils::drawing::{BLACK, Font, Limit, Paint, WHITE};
use crate::utils::palette::Palette;

const PADDING: f64 = 12.0;
const GAP: f64 = 12.0;
const WIDTH: f64 = 212.0;
const FIELD: f64 = 120.0;
const FIELD_RADIUS: f64 = 6.0;
const HUE: f64 = 12.0;
const SWATCH: f64 = 20.0;
const BOTTOM: f64 = 26.0;
const TEXT: Font = Font::Regular(13.0);

pub const SIZE: Size = Size::new(
    WIDTH + 2.0 * PADDING,
    FIELD + HUE + SWATCH + BOTTOM + 3.0 * GAP + 2.0 * PADDING,
);

/// Besar satu langkah panah keyboard.
const STEP: f64 = 0.02;
/// Panjang kode warna setelah tanda pagar.
const DIGITS: usize = 6;

const SWATCHES: [Color; 8] = [
    Color(255, 255, 255),
    Color(255, 224, 138),
    Color(255, 179, 186),
    Color(255, 145, 77),
    Color(152, 245, 183),
    Color(120, 220, 255),
    Color(165, 180, 255),
    Color(226, 170, 255),
];

/// Rona, jenuh, dan terang, masing-masing 0 sampai 1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shade {
    hue: f64,
    saturation: f64,
    value: f64,
}

impl Shade {
    /// `hue` dipakai untuk abu-abu, yang tidak punya rona sendiri.
    fn new(Color(red, green, blue): Color, hue: f64) -> Self {
        let [red, green, blue] = [red, green, blue].map(|value| f64::from(value) / 255.0);
        let value = red.max(green).max(blue);
        let range = value - red.min(green).min(blue);
        if range == 0.0 {
            return Self {
                hue,
                saturation: 0.0,
                value,
            };
        }
        let sixth = if value == red {
            ((green - blue) / range).rem_euclid(6.0)
        } else if value == green {
            (blue - red) / range + 2.0
        } else {
            (red - green) / range + 4.0
        };
        Self {
            hue: sixth / 6.0,
            saturation: range / value,
            value,
        }
    }

    fn color(self) -> Color {
        let Self {
            hue,
            saturation,
            value,
        } = self;
        let channel = |offset: f64| {
            let sixth = (offset + hue * 6.0).rem_euclid(6.0);
            let lack = sixth.min(4.0 - sixth).clamp(0.0, 1.0);
            ((value - value * saturation * lack) * 255.0).round() as u8
        };
        Color(channel(5.0), channel(3.0), channel(1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Field,
    Hue,
    Swatch(usize),
}

/// Akibat sebuah klik atau tombol keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Warnanya berubah menjadi ini.
    pub color: Option<Color>,
    pub closes: bool,
}

/// Titik asalnya di kiri atas pemilihnya.
pub struct Picker {
    /// Warna sebelum pemilihnya dibuka.
    before: Color,
    color: Color,
    /// Tetap ada saat warnanya menjadi abu-abu atau hitam.
    shade: Shade,
    held: Option<Part>,
    focus: Part,
    shows_focus: bool,
    /// Kode warna yang sedang diketik, tanpa tanda pagar.
    typed: Option<String>,
}

impl Picker {
    pub fn new(color: Color) -> Self {
        Self {
            before: color,
            color,
            shade: Shade::new(color, 0.0),
            held: None,
            focus: Part::Field,
            shows_focus: false,
            typed: None,
        }
    }

    // Letak setiap bagian.

    fn field() -> Rect {
        Rect::new(PADDING, PADDING, WIDTH, FIELD)
    }

    fn hue() -> Rect {
        Rect::new(PADDING, PADDING + FIELD + GAP, WIDTH, HUE)
    }

    fn swatch(index: usize) -> Rect {
        let between = (WIDTH - SWATCH) / (SWATCHES.len() - 1) as f64;
        let y = PADDING + FIELD + HUE + 2.0 * GAP;
        Rect::new(PADDING + index as f64 * between, y, SWATCH, SWATCH)
    }

    /// Contoh warna dan kodenya, di baris paling bawah.
    fn bottom() -> (Rect, Rect) {
        let y = SIZE.height - PADDING - BOTTOM;
        let code = PADDING + BOTTOM + GAP;
        (
            Rect::new(PADDING, y, BOTTOM, BOTTOM),
            Rect::new(code, y, SIZE.width - PADDING - code, BOTTOM),
        )
    }

    fn part_at(point: Point) -> Option<Part> {
        // Penggeser rona lebih tipis dari kenopnya.
        let hue = Self::hue();
        let hue = Rect {
            y: hue.y - GAP / 2.0,
            height: HUE + GAP,
            ..hue
        };
        if Self::field().contains(point) {
            return Some(Part::Field);
        }
        if hue.contains(point) {
            return Some(Part::Hue);
        }
        let mut swatches = 0..SWATCHES.len();
        swatches
            .find(|index| Self::swatch(*index).contains(point))
            .map(Part::Swatch)
    }

    // Mouse.

    pub fn press(&mut self, point: Point) -> Outcome {
        self.shows_focus = false;
        self.typed = None;
        self.held = Self::part_at(point);
        if let Some(part) = self.held {
            self.focus = part;
        }
        self.moved(point)
    }

    /// Bagian yang sedang ditekan mengikuti kursor, juga di luar tepinya.
    pub fn moved(&mut self, point: Point) -> Outcome {
        let along = |start: f64, length: f64, at: f64| ((at - start) / length).clamp(0.0, 1.0);
        match self.held {
            Some(Part::Field) => {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = Self::field();
                let saturation = along(x, width, point.x);
                let value = 1.0 - along(y, height, point.y);
                self.mix(Shade {
                    saturation,
                    value,
                    ..self.shade
                })
            }
            Some(Part::Hue) => {
                let Rect { x, width, .. } = Self::hue();
                let hue = along(x + KNOB / 2.0, width - KNOB, point.x);
                self.mix(Shade { hue, ..self.shade })
            }
            Some(Part::Swatch(index)) => self.choose(SWATCHES[index]),
            None => Outcome::default(),
        }
    }

    pub fn release(&mut self) {
        self.held = None;
    }

    // Keyboard.

    pub fn key(&mut self, key: Key) -> Outcome {
        let closes = Outcome {
            color: None,
            closes: true,
        };
        match key {
            Key::Escape => Outcome {
                closes: true,
                ..self.choose(self.before)
            },
            Key::Enter => closes,
            Key::Space => Outcome::default(),
            Key::Next | Key::Previous => {
                let swatch = SWATCHES.iter().position(|color| *color == self.color);
                let stops = [Part::Field, Part::Hue, Part::Swatch(swatch.unwrap_or(0))];
                let now = match self.focus {
                    Part::Field => 0,
                    Part::Hue => 1,
                    Part::Swatch(_) => 2,
                };
                let step = if key == Key::Next { 1 } else { stops.len() - 1 };
                self.focus = stops[(now + step) % stops.len()];
                self.shows_focus = true;
                Outcome::default()
            }
            Key::Left => self.nudge(-STEP, 0.0),
            Key::Right => self.nudge(STEP, 0.0),
            Key::Up => self.nudge(0.0, STEP),
            Key::Down => self.nudge(0.0, -STEP),
            Key::Home => self.nudge(-1.0, 0.0),
            Key::End => self.nudge(1.0, 0.0),
        }
    }

    fn nudge(&mut self, across: f64, up: f64) -> Outcome {
        self.shows_focus = true;
        self.typed = None;
        let Shade {
            hue,
            saturation,
            value,
        } = self.shade;
        match self.focus {
            Part::Field => self.mix(Shade {
                hue,
                saturation: (saturation + across).clamp(0.0, 1.0),
                value: (value + up).clamp(0.0, 1.0),
            }),
            Part::Hue => {
                let hue = (hue + across + up).clamp(0.0, 1.0);
                self.mix(Shade { hue, ..self.shade })
            }
            Part::Swatch(index) => {
                let last = SWATCHES.len() - 1;
                let index = match across + up {
                    change if change <= -1.0 => 0,
                    change if change >= 1.0 => last,
                    change if change < 0.0 => index.saturating_sub(1),
                    _ => (index + 1).min(last),
                };
                self.focus = Part::Swatch(index);
                self.choose(SWATCHES[index])
            }
        }
    }

    /// Huruf yang diketik, atau isi clipboard yang ditempel.
    pub fn write(&mut self, text: &str) -> Outcome {
        for letter in text.trim().chars() {
            let typed = self.typed.get_or_insert_default();
            match letter {
                '#' => typed.clear(),
                '0'..='9' | 'a'..='f' | 'A'..='F' => {
                    if typed.len() == DIGITS {
                        typed.clear();
                    }
                    typed.push(letter.to_ascii_uppercase());
                }
                // Backspace.
                '\u{8}' => {
                    typed.pop();
                }
                _ => {}
            }
        }
        let typed = self.typed.as_ref().filter(|typed| typed.len() == DIGITS);
        let color = typed.and_then(|typed| Color::try_from(format!("#{typed}")).ok());
        color.map_or_else(Outcome::default, |color| {
            let typed = self.typed.take();
            let outcome = self.choose(color);
            self.typed = typed;
            outcome
        })
    }

    // Akibatnya.

    fn mix(&mut self, shade: Shade) -> Outcome {
        self.shade = shade;
        self.change(shade.color())
    }

    fn choose(&mut self, color: Color) -> Outcome {
        self.shade = Shade::new(color, self.shade.hue);
        self.typed = None;
        self.change(color)
    }

    fn change(&mut self, color: Color) -> Outcome {
        let changed = std::mem::replace(&mut self.color, color) != color;
        Outcome {
            color: changed.then_some(color),
            closes: false,
        }
    }

    // Gambarnya.

    /// `origin` adalah letak sudut kiri atas pemilihnya.
    pub fn draw(&self, painter: &impl Painter, palette: &Palette, origin: Point) {
        let at = |area: Rect| Rect {
            x: area.x + origin.x,
            y: area.y + origin.y,
            ..area
        };
        let corner = |area: Rect| Point::new(area.x, area.y);
        let right = |area: Rect| Point::new(area.x + area.width, area.y);
        let below = |area: Rect| Point::new(area.x, area.y + area.height);

        let field = at(Self::field());
        let pure = |hue| {
            let shade = Shade {
                hue,
                saturation: 1.0,
                value: 1.0,
            };
            Paint::from(shade.color())
        };
        painter.rounded(field, FIELD_RADIUS, pure(self.shade.hue));
        let across = (corner(field), right(field));
        painter.gradient(field, FIELD_RADIUS, across, &[WHITE, WHITE.faded(0.0)]);
        let down = (corner(field), below(field));
        painter.gradient(field, FIELD_RADIUS, down, &[BLACK.faded(0.0), BLACK]);
        let (x, y) = (
            field.x + self.shade.saturation * field.width,
            field.y + (1.0 - self.shade.value) * field.height,
        );
        let radius = KNOB / 2.0;
        for (inset, paint) in [
            (0.0, BLACK.faded(0.35)),
            (1.0, WHITE),
            (3.0, self.color.into()),
        ] {
            let radius = radius - inset;
            let ring = Rect::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius);
            painter.rounded(ring, radius, paint);
        }

        let hue = at(Self::hue());
        let rainbow: [Paint; 7] = std::array::from_fn(|index| pure(index as f64 / 6.0));
        painter.gradient(hue, HUE / 2.0, (corner(hue), right(hue)), &rainbow);
        let x = hue.x + self.shade.hue * (hue.width - KNOB);
        knob(painter, Point::new(x, hue.y + (HUE - KNOB) / 2.0));

        for (index, color) in SWATCHES.into_iter().enumerate() {
            let swatch = at(Self::swatch(index));
            painter.rounded(swatch, SWATCH / 2.0, color.into());
            painter.bordered(swatch, SWATCH / 2.0, 1.0, palette.disabled);
            if color == self.color {
                ring(painter, swatch, SWATCH / 2.0, palette.accent);
            }
        }

        let (sample, code) = Self::bottom();
        let (sample, code) = (at(sample), at(code));
        painter.rounded(sample, FIELD_RADIUS, self.color.into());
        painter.bordered(sample, FIELD_RADIUS, 1.0, palette.disabled);
        painter.rounded(code, FIELD_RADIUS, palette.control);
        self.draw_code(painter, palette, code);

        if self.shows_focus {
            let (area, radius) = match self.focus {
                Part::Field => (field, FIELD_RADIUS),
                Part::Hue => (hue, HUE / 2.0),
                Part::Swatch(index) => (at(Self::swatch(index)), SWATCH / 2.0),
            };
            ring(painter, area, radius, palette.label);
        }
    }

    fn draw_code(&self, painter: &impl Painter, palette: &Palette, area: Rect) {
        let text = match &self.typed {
            Some(typed) => format!("#{typed}"),
            None => self.color.into(),
        };
        let size = painter.measure(&text, TEXT, Limit::Nothing);
        let at = Point::new(area.x + 10.0, area.y + (area.height - size.height) / 2.0);
        painter.write(&text, TEXT, Limit::Nothing, at, palette.label);
        if self.typed.is_some() {
            painter.bordered(area, FIELD_RADIUS, 1.5, palette.accent);
            let caret = Rect::new(at.x + size.width + 1.0, at.y, 1.5, size.height);
            painter.rounded(caret, 0.0, palette.accent);
        }
    }
}

/// Garis di sekeliling `area`, dengan sedikit jarak.
fn ring(painter: &impl Painter, area: Rect, radius: f64, paint: Paint) {
    let outside = Rect::new(
        area.x - 3.0,
        area.y - 3.0,
        area.width + 6.0,
        area.height + 6.0,
    );
    painter.bordered(outside, radius + 3.0, 1.5, paint);
}

#[cfg(test)]
mod tests {
    use super::*;

    const YELLOW: Color = Color(255, 224, 138);

    fn middle(area: Rect) -> Point {
        Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0)
    }

    #[test]
    fn colors_survive_being_split_into_hue_and_back() {
        let levels = [0, 1, 37, 128, 200, 254, 255];
        for red in levels {
            for green in levels {
                for blue in levels {
                    let color = Color(red, green, blue);
                    assert_eq!(Shade::new(color, 0.3).color(), color);
                }
            }
        }
        assert_eq!(Shade::new(Color(0, 0, 255), 0.0).hue, 4.0 / 6.0);
    }

    #[test]
    fn dragging_reaches_every_corner_of_the_field() {
        let mut picker = Picker::new(Color(255, 0, 0));
        let start = picker.press(middle(Picker::field()));
        assert_eq!(start.color, Some(Color(128, 64, 64)));
        for (x, y, color) in [
            (-50.0, -50.0, Color(255, 255, 255)),
            (900.0, -50.0, Color(255, 0, 0)),
            (900.0, 900.0, Color(0, 0, 0)),
        ] {
            assert_eq!(picker.moved(Point::new(x, y)).color, Some(color));
        }
        picker.release();
        assert_eq!(picker.moved(Point::new(50.0, 50.0)), Outcome::default());
    }

    #[test]
    fn a_gray_color_remembers_its_hue() {
        let mut picker = Picker::new(Color(0, 0, 255));
        picker.press(middle(Picker::field()));
        picker.moved(Point::new(-50.0, -50.0));
        assert_eq!(picker.color, Color(255, 255, 255));
        let back = picker.moved(Point::new(900.0, -50.0));
        assert_eq!(back.color, Some(Color(0, 0, 255)));
    }

    #[test]
    fn ready_made_colors_are_one_click_away() {
        let mut picker = Picker::new(Color(0, 0, 0));
        for (index, color) in SWATCHES.into_iter().enumerate() {
            assert_eq!(
                picker.press(middle(Picker::swatch(index))).color,
                Some(color)
            );
            picker.release();
        }
    }

    #[test]
    fn a_code_can_be_typed_or_pasted() {
        let mut picker = Picker::new(YELLOW);
        for letter in ["1", "2", "3", "x", "a", "b"] {
            assert_eq!(picker.write(letter), Outcome::default());
        }
        assert_eq!(picker.write("\u{8}"), Outcome::default());
        assert_eq!(picker.write("c"), Outcome::default());
        assert_eq!(picker.write("d").color, Some(Color(0x12, 0x3a, 0xcd)));
        assert_eq!(picker.write(" #ffE08a\r\n").color, Some(YELLOW));
        assert_eq!(picker.write("#"), Outcome::default(), "mulai lagi");
        assert_eq!(picker.typed.as_deref(), Some(""));
    }

    #[test]
    fn escape_brings_the_first_color_back() {
        let mut picker = Picker::new(YELLOW);
        picker.key(Key::Right);
        assert_ne!(picker.color, YELLOW);
        let outcome = picker.key(Key::Escape);
        assert_eq!((outcome.color, outcome.closes), (Some(YELLOW), true));
        let unchanged = Picker::new(YELLOW).key(Key::Escape);
        assert_eq!((unchanged.color, unchanged.closes), (None, true));
    }

    #[test]
    fn every_part_can_be_used_with_the_keyboard() {
        let mut picker = Picker::new(Color(255, 0, 0));
        assert!(picker.key(Key::Down).color.is_some(), "lebih gelap");
        picker.key(Key::Next);
        assert!(picker.key(Key::Right).color.is_some(), "rona lain");
        picker.key(Key::Next);
        assert_eq!(picker.key(Key::End).color, Some(SWATCHES[7]));
        assert_eq!(picker.key(Key::Left).color, Some(SWATCHES[6]));
        assert_eq!(picker.key(Key::Home).color, Some(SWATCHES[0]));
        picker.key(Key::Previous);
        assert_eq!(picker.focus, Part::Hue);
        assert!(picker.key(Key::Enter).closes);
    }
}
