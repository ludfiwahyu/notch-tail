//! Menggambar baris lirik beserta pinyin dan artinya sebagai layer, dan menggulirnya saat berganti.
//!
//! Saat bergulir, semua baris bergeser bersama-sama seperti satu lembar kertas di balik jendela. Karena
//! itu tidak ada baris yang menimpa baris lain, baik yang diam maupun yang sedang bergerak.

use std::cell::{Cell, RefCell};
use std::mem;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext,
    NSStringDrawing, NSStrokeColorAttributeName, NSStrokeWidthAttributeName,
};
use objc2_core_graphics::{CGColor, CGContext, CGLineJoin};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{
    CAGradientLayer, CALayer, CAMediaTimingFunction, CATransaction, kCAFilterTrilinear,
    kCAMediaTimingFunctionLinear,
};

use crate::features::lyrics::layout::{
    CUT, EDGE, LINE_HEIGHT, MEANING_SCALE, NEXT_OPACITY, PAN_STEP, PINYIN_SCALE, Placed, ROLL,
    Style, distances, length, line_height, travel,
};
use crate::features::lyrics::{Content, Line, Shown};
use crate::notch::geometry::Point;
use crate::settings::{Color, Roll, Typeface, WithAlpha};
use crate::utils::animation::{Spring, animate, change, fade_after, scaling};
use crate::utils::drawing::{bitmap, font};

/// Ruang di sekeliling teks untuk bagian huruf yang keluar dari kotaknya.
const BLEED: f64 = 0.1;

pub struct LyricView {
    /// Memotong baris yang bergulir keluar. Titik asalnya di tengah atas tempat lirik, atau di kiri
    /// atasnya bila liriknya bergulir ke kiri.
    pub layer: Retained<CALayer>,
    /// Memudarkan tepi jendela itu.
    edges: Retained<CAGradientLayer>,
    /// Induk semua baris. Bergeser ke kiri selama baris yang panjang dinyanyikan.
    strip: Retained<CALayer>,
    style: RefCell<Option<Style>>,
    content: RefCell<Content>,
    blocks: RefCell<Vec<Block>>,
    /// Baris yang sedang bergulir keluar, dan kapan mulainya.
    leaving: RefCell<Vec<(Block, Instant)>>,
    frame: Cell<NSRect>,
    panned: Cell<f64>,
    widest: Cell<f64>,
    /// Isi berikutnya tampil tanpa bergulir.
    skips_roll: Cell<bool>,
}

impl LyricView {
    pub fn new(parent: &CALayer) -> Self {
        let (layer, strip, edges) = (CALayer::new(), CALayer::new(), CAGradientLayer::new());
        layer.setAnchorPoint(NSPoint::new(0.5, 1.0));
        layer.addSublayer(&strip);
        let (clear, solid) = (
            NSColor::clearColor().CGColor(),
            NSColor::blackColor().CGColor(),
        );
        let colors: [&CGColor; 4] = [&clear, &solid, &solid, &clear];
        // SAFETY: isinya memang CGColor, dan mask hanya dipakai oleh layer ini.
        unsafe {
            let colors = colors.map(|color| -> &AnyObject { color.as_ref() });
            edges.setColors(Some(&NSArray::from_slice(&colors)));
            layer.setMask(Some(&edges));
        }
        parent.addSublayer(&layer);
        Self {
            layer,
            edges,
            strip,
            style: RefCell::default(),
            content: RefCell::default(),
            blocks: RefCell::default(),
            leaving: RefCell::default(),
            frame: Cell::default(),
            panned: Cell::default(),
            widest: Cell::default(),
            skips_roll: Cell::default(),
        }
    }

    /// Tempat liriknya, dalam koordinat layer induk.
    pub fn place(&self, frame: NSRect, spring: Option<Spring>) {
        self.frame.set(frame);
        let NSRect { origin, size } = frame;
        let style = self.style.borrow();
        let Some(style) = &*style else {
            return;
        };
        let (left, right) = match style.roll {
            Roll::Up => (-size.width / 2.0, EDGE),
            Roll::Left => (0.0, EDGE + CUT),
        };
        let bounds = NSRect::new(
            NSPoint::new(left - EDGE, -size.height - EDGE),
            NSSize::new(size.width + 2.0 * EDGE, size.height + 2.0 * EDGE),
        );
        animate(&self.layer, &["position", "bounds"], spring, || {
            self.layer.setPosition(NSPoint::new(
                style.align(origin.x + size.width / 2.0),
                style.align(origin.y + size.height) + EDGE,
            ));
            self.layer.setBounds(bounds);
        });
        let (start, end, fades) = match style.roll {
            Roll::Up => {
                let edge = EDGE / bounds.size.height;
                (NSPoint::new(0.5, 1.0), NSPoint::new(0.5, 0.0), (edge, edge))
            }
            Roll::Left => {
                let width = bounds.size.width;
                let fades = (EDGE / width, right / width);
                (NSPoint::new(0.0, 0.5), NSPoint::new(1.0, 0.5), fades)
            }
        };
        change(None, || {
            self.edges.setFrame(bounds);
            self.edges.setStartPoint(start);
            self.edges.setEndPoint(end);
            let stops = [0.0, fades.0, 1.0 - fades.1, 1.0].map(NSNumber::new_f64);
            let stops = NSArray::from_retained_slice(&stops);
            self.edges.setLocations(Some(&stops));
        });
    }

    /// Dipanggil tiap tick. Menggambar ulang semuanya bila `style` berubah, selain itu hanya
    /// memindahkan baris. `progress` adalah bagian baris sekarang yang sudah dinyanyikan.
    pub fn show(&self, style: &Style, content: &Content, progress: f64) {
        self.leaving
            .borrow_mut()
            .retain(|(_, since)| since.elapsed() < ROLL);
        let restyled = self.style.borrow().as_ref() != Some(style);
        if restyled {
            self.style.replace(Some(style.clone()));
            self.leaving.take();
            self.blocks.take();
            self.widest.take();
            self.place(self.frame.get(), None);
        }
        if restyled || *self.content.borrow() != *content {
            self.content.replace(content.clone());
            let skipped = self.skips_roll.take();
            self.arrange(style, !restyled && !style.still && !skipped);
        }
        self.pan(style, progress);
    }

    pub fn is_empty(&self) -> bool {
        self.content.borrow().lines.is_empty()
    }

    /// Lebar isi yang paling lebar sejak `forget_width`. Dipakai supaya tempatnya tidak berubah
    /// ukuran di setiap baris.
    pub fn widest(&self) -> f64 {
        self.widest.get()
    }

    /// Dipanggil sebelum liriknya tampil lagi, karena isinya sudah lama tidak diperbarui.
    pub fn skip_roll(&self) {
        self.skips_roll.set(true);
    }

    /// Lagunya berganti.
    pub fn forget_width(&self) {
        self.widest.take();
    }

    /// Memindahkan setiap baris ke slotnya di `content`, dan membuat gambar untuk baris baru.
    fn arrange(&self, style: &Style, animated: bool) {
        let content = self.content.borrow();
        let mut blocks = self.blocks.borrow_mut();
        let stack = style.stack(content.pinyin, content.meaning);
        let pen = Pen(style);

        let mut old = mem::take(&mut *blocks);
        let before: Vec<Placed> = old.iter().map(|block| (block.index, block.spot)).collect();
        let before_length = length(style, stack, spans(&old));
        let mut added = Vec::new();
        change(None, || {
            for shown in &content.lines {
                let same = |block: &Block| shown.is_written(block.index, &block.line);
                let mut block = match old.iter().position(same) {
                    Some(position) => old.remove(position),
                    None => {
                        added.push(shown.index);
                        Block::new(shown, &pen)
                    }
                };
                block.set_meaning(shown.line.meaning.as_deref(), &pen);
                blocks.push(block);
            }
        });
        let slots = content.lines.iter().map(|shown| shown.slot);
        let widths = slots.zip(blocks.iter().map(Block::width));
        let spots = style.spots(stack, widths);
        let after: Vec<Placed> = blocks.iter().map(|block| block.index).zip(spots).collect();
        for (block, (shown, (_, spot))) in blocks.iter_mut().zip(content.lines.iter().zip(&after)) {
            block.promoted = shown.slot < block.slot;
            block.slot = shown.slot;
            block.spot = *spot;
        }
        let after_length = length(style, stack, spans(&blocks));
        self.widest.set(self.widest.get().max(after_length.0));

        let distance = travel(
            &before,
            &after,
            distances(style, before_length, after_length),
        );
        let opacity = |block: &Block| if block.slot == 0 { 1.0 } else { NEXT_OPACITY };
        change(None, || {
            for block in blocks.iter().filter(|block| added.contains(&block.index)) {
                // Masuk dari tempat yang membuatnya sampai bersama baris yang lain.
                let from = Point::new(block.spot.x - distance.x, block.spot.y - distance.y);
                let from = if animated { from } else { block.spot };
                // Yang ditulis ulang di tempatnya, misalnya tanpa pinyin, tidak berkedip.
                let was_there = before.iter().any(|(index, _)| *index == block.index);
                let opacity = if was_there { opacity(block) } else { 0.0 };
                block.place(from, stack.scale(block.slot), opacity);
                self.strip.addSublayer(&block.layer);
            }
        });
        if animated {
            // Layer yang baru ditambahkan hanya bisa dianimasikan setelah sampai di layar.
            CATransaction::flush();
        }
        self.panned.take();
        change(animated.then_some(ROLL), || {
            self.strip.setPosition(NSPoint::ZERO);
            for block in blocks.iter() {
                block.place(block.spot, stack.scale(block.slot), opacity(block));
            }
            for block in &old {
                let Point { x, y } = block.spot;
                block
                    .layer
                    .setPosition(above_zero(Point::new(x + distance.x, y + distance.y)));
                block.layer.setOpacity(0.0);
            }
        });
        for block in blocks.iter_mut() {
            let visible = style.roll == Roll::Left || block.slot == 0;
            let is_new = added.contains(&block.index);
            block.show_meaning(visible, animated && !is_new);
        }
        // Yang diganti di tempat tidak bergulir, jadi langsung hilang supaya tidak menumpuk.
        if animated && distance != Point::ZERO {
            let now = Instant::now();
            let mut leaving = self.leaving.borrow_mut();
            leaving.extend(old.into_iter().map(|block| (block, now)));
        }
    }

    fn pan(&self, style: &Style, progress: f64) {
        let window = self.frame.get().size.width;
        let target = style.pan(spans(&self.blocks.borrow()), window, progress);
        if self.panned.replace(target) == target {
            return;
        }
        change(Some(PAN_STEP), || {
            // SAFETY: konstanta Core Animation.
            let linear = unsafe { kCAMediaTimingFunctionLinear };
            let linear = CAMediaTimingFunction::functionWithName(linear);
            CATransaction::setAnimationTimingFunction(Some(&linear));
            self.strip.setPosition(NSPoint::new(-target, 0.0));
        });
    }
}

/// Slot, lebar, dan letak setiap baris.
fn spans(blocks: &[Block]) -> impl Iterator<Item = (usize, f64, Point)> {
    blocks
        .iter()
        .map(|block| (block.slot, block.width(), block.spot))
}

/// Di layer, y bertambah ke atas.
fn above_zero(Point { x, y }: Point) -> NSPoint {
    NSPoint::new(x, -y)
}

/// Gambar satu baris lirik: teks dan pinyin, lalu artinya di bawahnya. Titik asal layer berada di
/// tengah atas baris, atau di kiri atasnya bila liriknya bergulir ke kiri. Layer dilepas dari layar
/// saat Block tidak dipakai lagi.
struct Block {
    index: usize,
    slot: usize,
    spot: Point,
    /// Baru saja naik dari slot di bawahnya.
    promoted: bool,
    line: Line,
    layer: Retained<CALayer>,
    /// Lebar teks dan pinyin, dan lebar artinya.
    widths: (f64, f64),
    meaning: Option<Retained<CALayer>>,
    meaning_visible: bool,
}

impl Block {
    fn new(shown: &Shown, pen: &Pen) -> Self {
        let layer = CALayer::new();
        let line = &shown.line;
        let mut rows = vec![pen.row(&line.text, &pen.0.words, 1.0, pen.0.text_color)];
        if let Some(pinyin) = &line.pinyin {
            rows.push(pen.row(pinyin, &pen.0.small, PINYIN_SCALE, pen.0.pinyin_color));
        }
        layer.addSublayer(&pen.image(&rows, 0.0));
        Self {
            index: shown.index,
            slot: shown.slot,
            spot: Point::ZERO,
            promoted: false,
            line: Line {
                meaning: None,
                ..line.clone()
            },
            layer,
            widths: (widest(&rows), 0.0),
            meaning: None,
            meaning_visible: false,
        }
    }

    fn width(&self) -> f64 {
        self.widths.0.max(self.widths.1)
    }

    /// Arti bisa datang belakangan, karena diterjemahkan sambil lagu berjalan.
    fn set_meaning(&mut self, meaning: Option<&str>, pen: &Pen) {
        if self.line.meaning.as_deref() == meaning {
            return;
        }
        if let Some(old) = self.meaning.take() {
            old.removeFromSuperlayer();
        }
        self.line.meaning = meaning.map(str::to_string);
        self.meaning_visible = false;
        self.widths.1 = 0.0;
        if let Some(meaning) = meaning {
            let row = pen.row(meaning, &pen.0.small, MEANING_SCALE, pen.0.meaning_color);
            self.widths.1 = row.width();
            let above = line_height(self.line.pinyin.is_some());
            let image = pen.image(&[row], above * pen.0.font_size);
            image.setOpacity(0.0);
            self.layer.addSublayer(&image);
            self.meaning = Some(image);
        }
    }

    fn place(&self, position: Point, scale: f64, opacity: f32) {
        self.layer.setPosition(above_zero(position));
        self.layer.setAffineTransform(scaling(scale));
        self.layer.setOpacity(opacity);
    }

    /// Di bawah baris yang baru naik masih ada baris berikutnya, jadi artinya menunggu sampai
    /// guliran selesai.
    fn show_meaning(&mut self, visible: bool, animated: bool) {
        let Some(meaning) = &self.meaning else {
            return;
        };
        if self.meaning_visible == visible {
            return;
        }
        self.meaning_visible = visible;
        let delay = if visible && self.promoted {
            ROLL
        } else {
            Duration::ZERO
        };
        fade_after(meaning, delay, visible, animated, || {
            meaning.setOpacity(if visible { 1.0 } else { 0.0 });
        });
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        // Tanpa `change`, melepas layer memicu animasi pudar bawaan.
        change(None, || self.layer.removeFromSuperlayer());
    }
}

/// Teks satu baris yang font-nya sudah dikecilkan bila terlalu lebar.
struct Row {
    text: Retained<NSString>,
    font: Retained<NSFont>,
    color: Color,
    size: NSSize,
    /// Tebal garis di sekeliling hurufnya.
    edge: f64,
    /// Tinggi yang disediakan. Teks yang dikecilkan berada di tengahnya.
    height: f64,
}

fn widest(rows: &[Row]) -> f64 {
    rows.iter().map(Row::width).fold(0.0, f64::max)
}

/// Menggambar teks menurut sebuah gaya.
struct Pen<'a>(&'a Style);

impl Pen<'_> {
    fn row(&self, text: &str, typeface: &Typeface, scale: f64, color: Color) -> Row {
        let text = NSString::from_str(text);
        let font_size = self.0.font_size * scale;
        let measure = |font_size: f64| {
            let font = font(typeface, font_size);
            // SAFETY: konstanta AppKit, dan nilai NSFontAttributeName memang NSFont.
            let size = unsafe {
                text.sizeWithAttributes(Some(&attributes(&[(NSFontAttributeName, &font)])))
            };
            (font, size)
        };
        let (mut font, mut size) = measure(font_size);
        // Huruf kecil relatif lebih lebar, jadi sekali mengecilkan belum tentu cukup.
        let mut fitted = font_size;
        let wide = |size: NSSize, font_size: f64| size.width + 2.0 * self.0.outline * font_size;
        while self.0.shrinks() && wide(size, fitted) > self.0.max_width {
            fitted *= 0.99 * self.0.max_width / wide(size, fitted);
            (font, size) = measure(fitted);
        }
        Row {
            text,
            font,
            color,
            size,
            edge: self.0.outline * fitted,
            height: font_size * LINE_HEIGHT,
        }
    }

    /// Layer berisi gambar `rows` yang tersusun ke bawah, mulai `top` di bawah titik asal baris.
    fn image(&self, rows: &[Row], top: f64) -> Retained<CALayer> {
        let pixels = self.0.pixels;
        let centered = self.0.roll == Roll::Up;
        let bleed = self.0.align(self.0.font_size * (BLEED + self.0.outline));
        let width = widest(rows) + 2.0 * bleed;
        let height = rows.iter().map(|row| row.height).sum::<f64>() + 2.0 * bleed;
        // Lebar genap, supaya tepi gambar yang ditengahkan tepat di batas piksel.
        let pixels_wide = (width * pixels / 2.0).ceil() * 2.0;
        let pixels_high = (height * pixels).ceil();
        let size = NSSize::new(pixels_wide / pixels, pixels_high / pixels);

        let layer = CALayer::new();
        layer.setBounds(NSRect::new(NSPoint::ZERO, size));
        let (anchor, x) = if centered { (0.5, 0.0) } else { (0.0, -bleed) };
        layer.setAnchorPoint(NSPoint::new(anchor, 1.0));
        layer.setPosition(NSPoint::new(x, bleed - self.0.align(top)));
        let mut y = size.height - bleed;
        let spots = rows.iter().map(|row| {
            y -= row.height;
            let x = if centered {
                (size.width - row.size.width) / 2.0
            } else {
                bleed + row.edge
            };
            NSPoint::new(x, y + (row.height - row.size.height) / 2.0)
        });
        let spots: Vec<NSPoint> = spots.collect();
        let image = bitmap(size, pixels, || {
            if self.0.outline > 0.0 {
                let context = NSGraphicsContext::currentContext();
                let context = context.map(|context| context.CGContext());
                CGContext::set_line_join(context.as_deref(), CGLineJoin::Round);
                // Semua garis lebih dulu, supaya tidak menutupi huruf di baris lain.
                for (row, spot) in rows.iter().zip(&spots) {
                    row.trace(*spot, self.0);
                }
            }
            for (row, spot) in rows.iter().zip(&spots) {
                row.draw(*spot);
            }
        });
        // SAFETY: konstanta Core Animation, dan `contents` memang CGImage.
        unsafe {
            layer.setMinificationFilter(kCAFilterTrilinear);
            layer.setContents(image.as_deref().map(AsRef::as_ref));
        }
        layer
    }
}

impl Row {
    fn width(&self) -> f64 {
        self.size.width + 2.0 * self.edge
    }

    /// Garis di sekeliling hurufnya. Separuhnya masuk ke dalam huruf, jadi hurufnya ditulis di atasnya.
    fn trace(&self, origin: NSPoint, style: &Style) {
        let color = style.outline_color.with_alpha(1.0);
        // Satuannya persen dari ukuran font.
        let width = NSNumber::new_f64(2.0 * style.outline * 100.0);
        // SAFETY: tipe setiap nilai sesuai dengan key atributnya.
        unsafe {
            let attributes = attributes(&[
                (NSFontAttributeName, &self.font),
                (NSStrokeColorAttributeName, &color),
                (NSStrokeWidthAttributeName, &width),
            ]);
            self.text
                .drawAtPoint_withAttributes(origin, Some(&attributes));
        }
    }

    fn draw(&self, origin: NSPoint) {
        let color = self.color.with_alpha(1.0);
        // SAFETY: tipe setiap nilai sesuai dengan key atributnya.
        unsafe {
            let attributes = attributes(&[
                (NSFontAttributeName, &self.font),
                (NSForegroundColorAttributeName, &color),
            ]);
            self.text
                .drawAtPoint_withAttributes(origin, Some(&attributes));
        }
    }
}

fn attributes(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}
