//! Menggambar baris lirik beserta pinyin dan artinya, dan menggulirnya saat berganti.
//!
//! Saat bergulir, semua baris bergeser bersama-sama seperti satu lembar kertas di balik jendela. Karena
//! itu tidak ada baris yang menimpa baris lain, baik yang diam maupun yang sedang bergerak.

use std::mem;
use std::time::{Duration, Instant};

use notch_tail_core::notch::geometry::{Point, Rect};
use windows::core::Result;

use crate::features::lyrics::layout::{
    CUT, EDGE, LINE_HEIGHT, MEANING_SCALE, NEXT_OPACITY, PAN_STEP, PINYIN_SCALE, Placed, ROLL,
    Style, distances, length, travel,
};
use crate::features::lyrics::{Content, Line, Shown};
use crate::settings::{Color, Roll, Typeface};
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{Canvas, Paint, Text, Writer};
use crate::utils::outline::Outline;

pub struct LyricView {
    style: Option<Style>,
    content: Content,
    blocks: Vec<Block>,
    /// Baris yang sedang bergulir keluar.
    leaving: Vec<Block>,
    area: Animated<Rect>,
    /// Sejauh apa semua baris digeser ke kiri selama baris yang panjang dinyanyikan.
    panned: Animated<f64>,
    widest: f64,
    /// Isi berikutnya tampil tanpa bergulir.
    skips_roll: bool,
}

impl LyricView {
    pub fn new(now: Instant) -> Self {
        Self {
            style: None,
            content: Content::default(),
            blocks: Vec::new(),
            leaving: Vec::new(),
            area: Animated::new(Rect::default(), now),
            panned: Animated::new(0.0, now),
            widest: 0.0,
            skips_roll: false,
        }
    }

    /// Tempat liriknya.
    pub fn place(&mut self, area: Rect, curve: Curve, now: Instant) {
        self.area.go(area, curve, now);
    }

    /// Dipanggil tiap tick. Menyusun ulang semuanya bila `style` berubah, selain itu hanya
    /// memindahkan baris. `progress` adalah bagian baris sekarang yang sudah dinyanyikan.
    /// Mengembalikan `true` bila gambarnya berubah.
    pub fn show(
        &mut self,
        writer: &Writer,
        style: &Style,
        content: &Content,
        progress: f64,
        now: Instant,
    ) -> Result<bool> {
        self.leaving.retain(|block| block.is_moving(now));
        let restyled = self.style.as_ref() != Some(style);
        if restyled {
            self.style = Some(style.clone());
            self.leaving.clear();
            self.blocks.clear();
            self.widest = 0.0;
        }
        let changed = restyled || self.content != *content;
        if changed {
            self.content = content.clone();
            let skipped = mem::take(&mut self.skips_roll);
            self.arrange(writer, style, !restyled && !style.still && !skipped, now)?;
        }
        let window = self.area.target().width;
        let target = style.pan(spans(&self.blocks), window, progress);
        let linear = Curve::Linear {
            delay: Duration::ZERO,
            duration: PAN_STEP,
        };
        if self.panned.target() != target {
            self.panned.go(target, linear, now);
        }
        Ok(changed)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.area.is_moving(now)
            || self.panned.is_moving(now)
            || self.blocks.iter().any(|block| block.is_moving(now))
            || self.leaving.iter().any(|block| block.is_moving(now))
    }

    pub fn is_empty(&self) -> bool {
        self.content.lines.is_empty()
    }

    /// Lebar isi yang paling lebar sejak `forget_width`. Dipakai supaya tempatnya tidak berubah
    /// ukuran di setiap baris.
    pub fn widest(&self) -> f64 {
        self.widest
    }

    /// Dipanggil sebelum liriknya tampil lagi, karena isinya sudah lama tidak diperbarui.
    pub fn skip_roll(&mut self) {
        self.skips_roll = true;
    }

    /// Lagunya berganti.
    pub fn forget_width(&mut self) {
        self.widest = 0.0;
    }

    /// Memindahkan setiap baris ke slotnya di `content`, dan menyusun teks untuk baris baru.
    fn arrange(
        &mut self,
        writer: &Writer,
        style: &Style,
        animated: bool,
        now: Instant,
    ) -> Result<()> {
        let stack = style.stack(self.content.pinyin, self.content.meaning);
        let pen = Pen { writer, style };

        let mut old = mem::take(&mut self.blocks);
        let before: Vec<Placed> = old
            .iter()
            .map(|block| (block.index, block.spot.target()))
            .collect();
        let before_length = length(style, stack, spans(&old));
        let mut added = Vec::new();
        for shown in &self.content.lines {
            let same = |block: &Block| shown.is_written(block.index, &block.line);
            let mut block = if let Some(position) = old.iter().position(same) {
                old.remove(position)
            } else {
                added.push(shown.index);
                Block::new(shown, &pen, now)?
            };
            block.set_meaning(shown.line.meaning.as_deref(), &pen, now)?;
            self.blocks.push(block);
        }
        let slots = self.content.lines.iter().map(|shown| shown.slot);
        let spots = style.spots(stack, slots.zip(self.blocks.iter().map(Block::width)));
        let after: Vec<Placed> = self
            .blocks
            .iter()
            .map(|block| block.index)
            .zip(spots)
            .collect();
        let widths = self.content.lines.iter().zip(&self.blocks).zip(&after);
        let widths = widths.map(|((shown, block), (_, spot))| (shown.slot, block.width(), *spot));
        let after_length = length(style, stack, widths);
        self.widest = self.widest.max(after_length.0);
        let distance = travel(
            &before,
            &after,
            distances(style, before_length, after_length),
        );

        let curve = Curve::Ease(ROLL).when(animated);
        self.panned.go(0.0, curve, now);
        for ((block, shown), (_, spot)) in self
            .blocks
            .iter_mut()
            .zip(&self.content.lines)
            .zip(after.iter().copied())
        {
            let promoted = shown.slot < block.slot;
            block.slot = shown.slot;
            let scale = stack.scale(block.slot);
            let opacity = if block.slot == 0 {
                1.0
            } else {
                f64::from(NEXT_OPACITY)
            };
            let is_new = added.contains(&block.index);
            if is_new {
                // Masuk dari tempat yang membuatnya sampai bersama baris yang lain.
                let from = Point::new(spot.x - distance.x, spot.y - distance.y);
                block.spot = Animated::new(if animated { from } else { spot }, now);
                block.scale = Animated::new(scale, now);
                // Yang ditulis ulang di tempatnya, misalnya tanpa pinyin, tidak berkedip.
                if before.iter().any(|(index, _)| *index == block.index) {
                    block.opacity = Animated::new(opacity, now);
                }
            }
            block.spot.go(spot, curve, now);
            block.scale.go(scale, curve, now);
            block.opacity.go(opacity, curve, now);
            // Di bawah baris yang baru naik masih ada baris berikutnya, jadi artinya menunggu
            // sampai guliran selesai.
            let visible = style.roll == Roll::Left || block.slot == 0;
            let delay = if promoted { ROLL } else { Duration::ZERO };
            let fade = Curve::fade_after(delay, visible).when(animated && !is_new);
            let opacity = if visible { 1.0 } else { 0.0 };
            block.meaning_opacity.go(opacity, fade, now);
        }
        // Yang diganti di tempat tidak bergulir, jadi langsung hilang supaya tidak menumpuk.
        if animated && distance != Point::ZERO {
            for mut block in old {
                let Point { x, y } = block.spot.target();
                block
                    .spot
                    .go(Point::new(x + distance.x, y + distance.y), curve, now);
                block.opacity.go(0.0, curve, now);
                self.leaving.push(block);
            }
        }
        Ok(())
    }

    /// `opacity` berlaku untuk semua barisnya.
    pub fn draw(&self, canvas: &Canvas, opacity: f64, now: Instant) -> Result<()> {
        let Some(style) = &self.style else {
            return Ok(());
        };
        if opacity <= 0.0 || (self.blocks.is_empty() && self.leaving.is_empty()) {
            return Ok(());
        }
        let area = self.area.at(now);
        let (top, bottom) = (area.y - EDGE, area.y + area.height + EDGE);
        let (line, fades, x) = match style.roll {
            Roll::Up => {
                let edge = EDGE / (bottom - top);
                let line = (Point::new(0.0, top), Point::new(0.0, bottom));
                (line, (edge, edge), area.x + area.width / 2.0)
            }
            Roll::Left => {
                let (left, right) = (area.x - EDGE, area.x + area.width + EDGE);
                let width = right - left;
                let line = (Point::new(left, 0.0), Point::new(right, 0.0));
                (line, (EDGE / width, (EDGE + CUT) / width), area.x)
            }
        };
        let origin = Point::new(style.align(x) - self.panned.at(now), style.align(area.y));
        let sliding = self.panned.is_moving(now) || self.area.is_moving(now);
        canvas.feathered(line, fades, |canvas| {
            for block in self.leaving.iter().chain(&self.blocks) {
                block.draw(canvas, origin, style, (opacity, sliding), now)?;
            }
            Ok(())
        })
    }
}

/// Slot, lebar, dan letak setiap baris.
fn spans(blocks: &[Block]) -> impl Iterator<Item = (usize, f64, Point)> {
    blocks
        .iter()
        .map(|block| (block.slot, block.width(), block.spot.target()))
}

/// Satu baris lirik: teks dan pinyin, lalu artinya di bawahnya. Titik asalnya di tengah atas baris,
/// atau di kiri atasnya bila liriknya bergulir ke kiri.
struct Block {
    index: usize,
    slot: usize,
    line: Line,
    rows: Vec<Row>,
    meaning: Option<Row>,
    spot: Animated<Point>,
    scale: Animated<f64>,
    opacity: Animated<f64>,
    meaning_opacity: Animated<f64>,
}

impl Block {
    fn new(shown: &Shown, pen: &Pen, now: Instant) -> Result<Self> {
        let line = &shown.line;
        let style = pen.style;
        let mut rows = vec![pen.row(&line.text, &style.words, 1.0, style.text_color)?];
        if let Some(pinyin) = &line.pinyin {
            rows.push(pen.row(pinyin, &style.small, PINYIN_SCALE, style.pinyin_color)?);
        }
        Ok(Self {
            index: shown.index,
            slot: shown.slot,
            line: Line {
                meaning: None,
                ..line.clone()
            },
            rows,
            meaning: None,
            spot: Animated::new(Point::ZERO, now),
            scale: Animated::new(1.0, now),
            opacity: Animated::new(0.0, now),
            meaning_opacity: Animated::new(0.0, now),
        })
    }

    fn width(&self) -> f64 {
        let rows = self.rows.iter().chain(&self.meaning);
        rows.map(Row::width).fold(0.0, f64::max)
    }

    /// Arti bisa datang belakangan, karena diterjemahkan sambil lagu berjalan.
    fn set_meaning(&mut self, meaning: Option<&str>, pen: &Pen, now: Instant) -> Result<()> {
        if self.line.meaning.as_deref() == meaning {
            return Ok(());
        }
        self.line.meaning = meaning.map(str::to_string);
        self.meaning_opacity = Animated::new(0.0, now);
        self.meaning = meaning
            .map(|meaning| {
                let style = pen.style;
                pen.row(meaning, &style.small, MEANING_SCALE, style.meaning_color)
            })
            .transpose()?;
        Ok(())
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.spot.is_moving(now)
            || self.scale.is_moving(now)
            || self.opacity.is_moving(now)
            || (self.meaning.is_some() && self.meaning_opacity.is_moving(now))
    }

    /// `sliding` bila `origin` sedang bergerak.
    fn draw(
        &self,
        canvas: &Canvas,
        origin: Point,
        style: &Style,
        (opacity, sliding): (f64, bool),
        now: Instant,
    ) -> Result<()> {
        let opacity = opacity * self.opacity.at(now);
        let spot = self.spot.at(now);
        let at = Point::new(origin.x + spot.x, origin.y + spot.y);
        let moving = sliding || self.spot.is_moving(now) || self.scale.is_moving(now);
        let rows = self.rows.iter().map(|row| (row, 1.0));
        let meaning = self.meaning.iter();
        let meaning = meaning.map(|row| (row, self.meaning_opacity.at(now)));
        let (mut placed, mut y) = (Vec::new(), 0.0);
        for (row, opacity) in rows.chain(meaning) {
            let size = row.text.size;
            let x = match style.roll {
                Roll::Up => -size.width / 2.0,
                Roll::Left => row.edge,
            };
            // Teks yang dikecilkan berada di tengah tinggi yang disediakan.
            let at = Point::new(x, y + (row.height - size.height) / 2.0);
            placed.push((row, at, opacity));
            y += row.height;
        }
        let write = |canvas: &Canvas, opacity: f64| {
            for (row, at, own) in &placed {
                let paint = row.paint.faded(opacity * own);
                if moving {
                    canvas.write_moving(&row.text, *at, paint);
                } else {
                    canvas.write(&row.text, *at, paint);
                }
            }
        };
        canvas.scaled(at, self.scale.at(now), |canvas| {
            if style.outline <= 0.0 {
                write(canvas, opacity);
                return Ok(());
            }
            // Huruf dan garisnya memudar sebagai satu gambar, supaya garisnya tidak terlihat di balik
            // huruf. Semua garis lebih dulu, supaya tidak menutupi huruf di baris lain.
            canvas.faded(opacity, |canvas| {
                let paint = Paint::from(style.outline_color);
                for (row, at, own) in &placed {
                    if let Some(outline) = &row.outline {
                        canvas.trace(outline, *at, paint.faded(*own), moving);
                    }
                }
                write(canvas, 1.0);
                Ok(())
            })
        })
    }
}

/// Teks satu baris yang font-nya sudah dikecilkan bila terlalu lebar.
struct Row {
    text: Text,
    paint: Paint,
    outline: Option<Outline>,
    /// Tebal garis di sekeliling hurufnya.
    edge: f64,
    /// Tinggi yang disediakan.
    height: f64,
}

impl Row {
    fn width(&self) -> f64 {
        self.text.size.width + 2.0 * self.edge
    }
}

/// Menyusun teks menurut sebuah gaya.
struct Pen<'a> {
    writer: &'a Writer,
    style: &'a Style,
}

impl Pen<'_> {
    fn row(&self, text: &str, typeface: &Typeface, scale: f64, color: Color) -> Result<Row> {
        let style = self.style;
        let font_size = style.font_size * scale;
        let write = |font_size: f64| -> Result<Row> {
            Ok(Row {
                text: self.writer.typed(text, typeface, font_size)?,
                paint: color.into(),
                outline: None,
                edge: style.outline * font_size,
                height: scale * style.font_size * LINE_HEIGHT,
            })
        };
        let (mut fitted, widest) = (font_size, style.max_width);
        let mut row = write(fitted)?;
        // Huruf kecil relatif lebih lebar, jadi sekali mengecilkan belum tentu cukup.
        while style.shrinks() && row.width() > widest {
            fitted *= 0.99 * widest / row.width();
            row = write(fitted)?;
        }
        if row.edge > 0.0 {
            row.outline = Outline::new(&row.text, row.edge)?;
        }
        Ok(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Weight};

    fn line(index: usize, slot: usize, text: &str) -> Shown {
        Shown {
            index,
            slot,
            line: Line {
                text: text.to_string(),
                pinyin: Some("pīnyīn".to_string()),
                meaning: None,
            },
        }
    }

    fn content(lines: &[Shown]) -> Content {
        Content {
            lines: lines.to_vec(),
            pinyin: true,
            meaning: false,
        }
    }

    fn style(settings: &Settings, width: f64) -> Style {
        Style::new(settings, 20.0, width, 1, false, 1.0)
    }

    #[test]
    fn the_next_line_rolls_up_and_the_old_one_leaves() {
        let (writer, style) = (Writer::new().unwrap(), style(&Settings::default(), 500.0));
        let start = Instant::now();
        let mut view = LyricView::new(start);
        let first = content(&[line(0, 0, "故事的小黄花"), line(1, 1, "从出生那年就飘着")]);
        let second = content(&[line(1, 0, "从出生那年就飘着"), line(2, 1, "童年的荡秋千")]);
        assert!(view.show(&writer, &style, &first, 0.0, start).unwrap());
        assert!(!view.show(&writer, &style, &first, 0.5, start).unwrap());
        assert!(!view.is_moving(start), "isi pertama langsung tampil");

        assert!(view.show(&writer, &style, &second, 0.0, start).unwrap());
        assert!(view.is_moving(start));
        assert_eq!(view.leaving.len(), 1);
        let end = start + ROLL;
        assert!(!view.is_moving(end));
        assert_eq!(view.blocks[0].spot.at(end), Point::ZERO);
        assert_eq!(view.blocks[0].opacity.at(end), 1.0);
        assert!(view.blocks[1].spot.at(end).y > 0.0);
        view.show(&writer, &style, &second, 0.0, end).unwrap();
        assert!(view.leaving.is_empty(), "sudah dilepas");
    }

    #[test]
    fn hidden_pinyin_leaves_the_lines_at_once() {
        let (writer, now) = (Writer::new().unwrap(), Instant::now());
        let style = style(&Settings::default(), 500.0);
        let mut view = LyricView::new(now);
        let with = content(&[line(0, 0, "故事的小黄花"), line(1, 1, "从出生那年就飘着")]);
        let mut without = with.clone();
        without.pinyin = false;
        for shown in &mut without.lines {
            shown.line.pinyin = None;
        }
        for (content, rows) in [(&with, 2), (&without, 1), (&with, 2)] {
            assert!(view.show(&writer, &style, content, 0.0, now).unwrap());
            let written: Vec<_> = view.blocks.iter().map(|block| block.rows.len()).collect();
            assert_eq!(written, [rows, rows]);
            assert!(view.leaving.is_empty() && !view.is_moving(now));
        }
    }

    #[test]
    fn another_font_or_weight_rewrites_the_lines_at_once() {
        let (writer, now) = (Writer::new().unwrap(), Instant::now());
        let mut view = LyricView::new(now);
        let words = content(&[line(0, 0, "mimimi")]);
        let mut settings = Settings::default();
        let mut width = |settings: &Settings| {
            let style = style(settings, 500.0);
            assert!(view.show(&writer, &style, &words, 0.0, now).unwrap());
            assert!(!view.is_moving(now));
            let rows = &view.blocks[0].rows;
            (rows[0].text.size.width, rows[1].text.size.width)
        };
        let usual = width(&settings);
        settings.weight = Weight::Bold;
        let bold = width(&settings);
        assert!(bold.0 > usual.0 && bold.1 > usual.1);
        settings.font = Some("Consolas".to_string());
        let other = width(&settings);
        assert_ne!(other.0, bold.0);
        assert_eq!(other.1, bold.1, "pinyin tetap memakai font Windows");
    }

    #[test]
    fn long_lines_shrink_until_they_fit() {
        let (writer, now) = (Writer::new().unwrap(), Instant::now());
        let long = content(&[line(0, 0, "这一行歌词实在是太长了所以一定放不下")]);
        for outline_width in [0.0, 15.0] {
            let settings = Settings {
                outline_width,
                ..Settings::default()
            };
            let mut view = LyricView::new(now);
            view.show(&writer, &style(&settings, 120.0), &long, 0.0, now)
                .unwrap();
            assert!(view.widest() <= 120.0 && view.widest() > 90.0);
            let row = &view.blocks[0].rows[0];
            assert_eq!(row.outline.is_some(), outline_width > 0.0);
            assert_eq!(row.width() > row.text.size.width, outline_width > 0.0);
        }
    }
}
