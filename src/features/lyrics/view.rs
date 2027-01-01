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
    NSColor, NSFont, NSFontAttributeName, NSFontWeightSemibold, NSForegroundColorAttributeName,
    NSStringDrawing,
};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{
    CAGradientLayer, CALayer, CAMediaTimingFunction, CATransaction, kCAFilterTrilinear,
    kCAMediaTimingFunctionLinear,
};

use crate::settings::{Color, Roll, Settings};
use crate::utils::animation::{Spring, animate, change, fade_after, scaling};
use crate::utils::drawing::bitmap;

// Ukuran berikut relatif terhadap ukuran font baris yang sedang dinyanyikan.
const LINE_HEIGHT: f64 = 1.18;
const PINYIN_SCALE: f64 = 0.65;
const MEANING_SCALE: f64 = 0.65;
/// Ukuran baris berikutnya bila dikecilkan.
const NEXT_SCALE: f64 = 0.65;
/// Jarak antar baris: ke bawah, dan ke samping.
const NEXT_GAP: f64 = 0.2;
const SIDE_GAP: f64 = 1.5;
/// Ruang di sekeliling teks untuk bagian huruf yang keluar dari kotaknya.
const BLEED: f64 = 0.1;

/// Kepekatan baris berikutnya.
pub const NEXT_OPACITY: f32 = 0.55;

const ROLL: Duration = Duration::from_millis(300);
/// Guliran dimulai lebih awal, supaya baris berganti tepat di timestamp.
pub const ROLL_LEAD_MS: i64 = 150;

/// Tepi jendela yang memudar, di luar tempat liriknya.
const EDGE: f64 = 8.0;
/// Di tepi kanan, sebagian lagi di dalamnya, karena di sana baris berikutnya bisa terpotong.
const CUT: f64 = 16.0;

/// Baris yang tidak muat digeser selama bagian ini dari lamanya dinyanyikan.
const PAN: (f64, f64) = (0.25, 0.85);
/// Setelah digeser, baris berikutnya terlihat paling banyak selebar ini, relatif terhadap jendela.
const REVEAL: f64 = 0.25;
/// Sedikit lebih lama daripada jarak antar tick, supaya geserannya tidak tersendat.
const PAN_STEP: Duration = Duration::from_millis(100);

/// Satu baris lirik yang siap ditampilkan.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub pinyin: Option<String>,
    pub meaning: Option<String>,
}

/// Baris lirik dan tempatnya di notch.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Urutan baris di dalam lagu.
    pub index: usize,
    /// 0 untuk baris yang sedang dinyanyikan, 1 dan seterusnya untuk baris berikutnya.
    pub slot: usize,
    pub line: Line,
}

/// Lirik yang tampil. `pinyin` dan `meaning` menyediakan tempat selama satu lagu, supaya baris
/// tidak bergeser saat salah satunya tidak punya pinyin atau artinya belum selesai diterjemahkan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub lines: Vec<Shown>,
    pub pinyin: bool,
    pub meaning: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub font_size: f64,
    /// Lebar tempat liriknya, paling banyak.
    pub max_width: f64,
    /// Baris berikutnya yang disediakan tempatnya di bawah baris yang sedang dinyanyikan.
    pub next_lines: usize,
    pub roll: Roll,
    /// Baris berikutnya lebih kecil daripada baris yang sedang dinyanyikan.
    pub smaller_next: bool,
    /// Tanpa gerakan, untuk pengguna yang memilih Reduce Motion.
    pub still: bool,
    pub text_color: Color,
    pub pinyin_color: Color,
    pub meaning_color: Color,
    /// Piksel per poin di layar tempat liriknya berada.
    pub pixels: f64,
}

impl Style {
    pub fn new(
        settings: &Settings,
        font_size: f64,
        max_width: f64,
        next_lines: usize,
        still: bool,
        pixels: f64,
    ) -> Self {
        Self {
            font_size,
            max_width,
            next_lines,
            roll: settings.roll,
            smaller_next: settings.smaller_next,
            still,
            text_color: settings.text_color,
            pinyin_color: settings.pinyin_color,
            meaning_color: settings.meaning_color,
            pixels,
        }
    }

    /// Gaya untuk baris berikutnya yang tampil sendirian, terpisah dari baris yang sedang
    /// dinyanyikan.
    pub fn for_next(&self) -> Self {
        let scale = if self.smaller_next { NEXT_SCALE } else { 1.0 };
        Self {
            font_size: self.font_size * scale,
            ..self.clone()
        }
    }

    /// Tinggi yang dibutuhkan untuk lagu dengan atau tanpa pinyin dan arti.
    pub fn height(&self, pinyin: bool, meaning: bool) -> f64 {
        let below = match self.roll {
            Roll::Up => self.next_lines,
            Roll::Left => 0,
        };
        (self.layout(pinyin, meaning).height(below) * self.font_size).ceil()
    }

    fn layout(&self, pinyin: bool, meaning: bool) -> Layout {
        Layout {
            pinyin,
            meaning,
            next_scale: if self.smaller_next { NEXT_SCALE } else { 1.0 },
        }
    }

    /// Baris yang terlalu lebar dikecilkan sampai muat. Kalau tidak, baris itu digeser.
    fn shrinks(&self) -> bool {
        self.still || self.roll == Roll::Up
    }

    /// Dibulatkan ke piksel terdekat, supaya teks tajam.
    fn align(&self, length: f64) -> f64 {
        (length * self.pixels).round() / self.pixels
    }

    /// Letak setiap baris di jendela. `lines` berisi slot dan lebarnya, berurutan.
    fn spots(&self, layout: Layout, lines: impl Iterator<Item = (usize, f64)>) -> Vec<NSPoint> {
        let mut x = 0.0;
        let spot = |(slot, width): (usize, f64)| match self.roll {
            Roll::Up => NSPoint::new(0.0, self.align(-layout.top(slot) * self.font_size)),
            Roll::Left => {
                let scale = layout.scale(slot);
                // Baris yang lebih kecil berada di tengah baris yang sedang dinyanyikan.
                let lower = (1.0 - scale) * LINE_HEIGHT / 2.0 * self.font_size;
                let spot = NSPoint::new(self.align(x), self.align(-lower));
                x += width * scale + self.side_gap();
                spot
            }
        };
        lines.map(spot).collect()
    }

    fn side_gap(&self) -> f64 {
        SIDE_GAP * self.font_size
    }
}

/// Susunan baris dari atas ke bawah, dalam satuan ukuran font.
#[derive(Clone, Copy)]
struct Layout {
    pinyin: bool,
    meaning: bool,
    /// Ukuran baris berikutnya dibanding baris yang sedang dinyanyikan.
    next_scale: f64,
}

impl Layout {
    /// Tinggi baris yang sedang dinyanyikan bersama `next_lines` baris berikutnya.
    fn height(self, next_lines: usize) -> f64 {
        let meaning = if self.meaning { MEANING_SCALE } else { 0.0 };
        line_height(self.pinyin)
            + LINE_HEIGHT * meaning
            + next_lines as f64 * (NEXT_GAP + self.next_height())
    }

    /// Jarak dari atas susunan ke atas sebuah slot.
    fn top(self, slot: usize) -> f64 {
        match slot {
            0 => 0.0,
            slot => self.height(slot) - self.next_height(),
        }
    }

    fn next_height(self) -> f64 {
        self.next_scale * line_height(self.pinyin)
    }

    fn scale(self, slot: usize) -> f64 {
        if slot == 0 { 1.0 } else { self.next_scale }
    }
}

/// Tinggi teks satu baris beserta pinyin-nya.
fn line_height(pinyin: bool) -> f64 {
    LINE_HEIGHT * if pinyin { 1.0 + PINYIN_SCALE } else { 1.0 }
}

/// Urutan baris di dalam lagu, dan letaknya di jendela.
type Placed = (usize, NSPoint);

/// Sejauh apa semua baris bergeser bersama-sama saat isi `old` berganti menjadi `new`: sejauh baris
/// yang ada di keduanya, atau sejauh `(maju, mundur)` menurut arah lagunya bila tidak ada.
fn travel(old: &[Placed], new: &[Placed], (forward, backward): (NSPoint, NSPoint)) -> NSPoint {
    let kept = new.iter().find_map(|(index, to)| {
        let (_, from) = old.iter().find(|(old, _)| old == index)?;
        Some(NSPoint::new(to.x - from.x, to.y - from.y))
    });
    let first = |lines: &[Placed]| lines.first().map(|(index, _)| *index);
    kept.unwrap_or(match (first(old), first(new)) {
        (Some(old), Some(new)) if new < old => backward,
        _ => forward,
    })
}

/// Sejauh apa baris selebar `line` digeser, supaya ujungnya dan awal baris berikutnya terlihat
/// sebelum selesai dinyanyikan.
fn pan(line: f64, next: Option<f64>, gap: f64, window: f64, progress: f64) -> f64 {
    let next = next.map_or(0.0, |next| gap + next.min(REVEAL * window));
    let hidden = (line + next - window).clamp(0.0, line + gap);
    let (start, end) = PAN;
    hidden * ((progress - start) / (end - start)).clamp(0.0, 1.0)
}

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
        let layout = style.layout(content.pinyin, content.meaning);
        let pen = Pen(style);

        let mut old = mem::take(&mut *blocks);
        let before: Vec<Placed> = old.iter().map(|block| (block.index, block.spot)).collect();
        let before_length = length(style, layout, &old);
        let mut added = Vec::new();
        change(None, || {
            for shown in &content.lines {
                let same = |block: &Block| {
                    block.index == shown.index && block.line.text == shown.line.text
                };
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
        let spots = style.spots(layout, widths);
        let after: Vec<Placed> = blocks.iter().map(|block| block.index).zip(spots).collect();
        for (block, (shown, (_, spot))) in blocks.iter_mut().zip(content.lines.iter().zip(&after)) {
            block.promoted = shown.slot < block.slot;
            block.slot = shown.slot;
            block.spot = *spot;
        }
        let after_length = length(style, layout, &blocks);
        self.widest.set(self.widest.get().max(after_length.0));

        let distance = travel(
            &before,
            &after,
            distances(style, before_length, after_length),
        );
        change(None, || {
            for block in blocks.iter().filter(|block| added.contains(&block.index)) {
                // Masuk dari tempat yang membuatnya sampai bersama baris yang lain.
                let from = NSPoint::new(block.spot.x - distance.x, block.spot.y - distance.y);
                let from = if animated { from } else { block.spot };
                block.place(from, layout.scale(block.slot), 0.0);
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
                let opacity = if block.slot == 0 { 1.0 } else { NEXT_OPACITY };
                block.place(block.spot, layout.scale(block.slot), opacity);
            }
            for block in &old {
                let NSPoint { x, y } = block.spot;
                block
                    .layer
                    .setPosition(NSPoint::new(x + distance.x, y + distance.y));
                block.layer.setOpacity(0.0);
            }
        });
        for block in blocks.iter_mut() {
            let visible = style.roll == Roll::Left || block.slot == 0;
            let is_new = added.contains(&block.index);
            block.show_meaning(visible, animated && !is_new);
        }
        // Yang diganti di tempat tidak bergulir, jadi langsung hilang supaya tidak menumpuk.
        if animated && distance != NSPoint::ZERO {
            let now = Instant::now();
            let mut leaving = self.leaving.borrow_mut();
            leaving.extend(old.into_iter().map(|block| (block, now)));
        }
    }

    fn pan(&self, style: &Style, progress: f64) {
        let target = {
            let blocks = self.blocks.borrow();
            let scale = if style.smaller_next { NEXT_SCALE } else { 1.0 };
            match &**blocks {
                [first, rest @ ..] if first.slot == 0 && !style.shrinks() => {
                    let next = rest.first().map(|next| next.width() * scale);
                    let window = self.frame.get().size.width;
                    pan(first.width(), next, style.side_gap(), window, progress)
                }
                _ => 0.0,
            }
        };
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

/// Lebar dan tinggi semua baris yang tampil.
fn length(style: &Style, layout: Layout, blocks: &[Block]) -> (f64, f64) {
    let ends = blocks.iter().map(|block| {
        let width = block.width() * layout.scale(block.slot);
        match style.roll {
            Roll::Up => width,
            Roll::Left => block.spot.x + width,
        }
    });
    let height = style.height(layout.pinyin, layout.meaning);
    (ends.fold(0.0, f64::max), height)
}

/// Geseran saat tidak ada baris yang tetap tampil, ke baris sesudahnya dan ke baris sebelumnya: baris
/// yang baru menyambung tepat setelah atau sebelum yang lama.
fn distances(style: &Style, old: (f64, f64), new: (f64, f64)) -> (NSPoint, NSPoint) {
    match style.roll {
        Roll::Up => {
            let y = style.align(new.1 + NEXT_GAP * style.font_size);
            (NSPoint::new(0.0, y), NSPoint::new(0.0, -y))
        }
        Roll::Left => {
            let far = |width: f64| style.align(width + style.side_gap());
            (
                NSPoint::new(-far(old.0), 0.0),
                NSPoint::new(far(new.0), 0.0),
            )
        }
    }
}

/// Gambar satu baris lirik: teks dan pinyin, lalu artinya di bawahnya. Titik asal layer berada di
/// tengah atas baris, atau di kiri atasnya bila liriknya bergulir ke kiri. Layer dilepas dari layar
/// saat Block tidak dipakai lagi.
struct Block {
    index: usize,
    slot: usize,
    spot: NSPoint,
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
        let mut rows = vec![pen.row(&line.text, 1.0, pen.0.text_color)];
        if let Some(pinyin) = &line.pinyin {
            rows.push(pen.row(pinyin, PINYIN_SCALE, pen.0.pinyin_color));
        }
        layer.addSublayer(&pen.image(&rows, 0.0));
        Self {
            index: shown.index,
            slot: shown.slot,
            spot: NSPoint::ZERO,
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
            let row = pen.row(meaning, MEANING_SCALE, pen.0.meaning_color);
            self.widths.1 = row.size.width;
            let above = line_height(self.line.pinyin.is_some());
            let image = pen.image(&[row], above * pen.0.font_size);
            image.setOpacity(0.0);
            self.layer.addSublayer(&image);
            self.meaning = Some(image);
        }
    }

    fn place(&self, position: NSPoint, scale: f64, opacity: f32) {
        self.layer.setPosition(position);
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
    /// Tinggi yang disediakan. Teks yang dikecilkan berada di tengahnya.
    height: f64,
}

fn widest(rows: &[Row]) -> f64 {
    rows.iter().map(|row| row.size.width).fold(0.0, f64::max)
}

/// Menggambar teks menurut sebuah gaya.
struct Pen<'a>(&'a Style);

impl Pen<'_> {
    fn row(&self, text: &str, scale: f64, color: Color) -> Row {
        let text = NSString::from_str(text);
        let font_size = self.0.font_size * scale;
        let measure = |font_size: f64| {
            // SAFETY: konstanta AppKit, dan nilai NSFontAttributeName memang NSFont.
            unsafe {
                let font = NSFont::systemFontOfSize_weight(font_size, NSFontWeightSemibold);
                let size =
                    text.sizeWithAttributes(Some(&attributes(&[(NSFontAttributeName, &font)])));
                (font, size)
            }
        };
        let (mut font, mut size) = measure(font_size);
        // Huruf kecil relatif lebih lebar, jadi sekali mengecilkan belum tentu cukup.
        let mut fitted = font_size;
        while self.0.shrinks() && size.width > self.0.max_width {
            fitted *= 0.99 * self.0.max_width / size.width;
            (font, size) = measure(fitted);
        }
        Row {
            text,
            font,
            color,
            size,
            height: font_size * LINE_HEIGHT,
        }
    }

    /// Layer berisi gambar `rows` yang tersusun ke bawah, mulai `top` di bawah titik asal baris.
    fn image(&self, rows: &[Row], top: f64) -> Retained<CALayer> {
        let pixels = self.0.pixels;
        let centered = self.0.roll == Roll::Up;
        let bleed = self.0.align(self.0.font_size * BLEED);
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
        let image = bitmap(size, pixels, || {
            let mut y = size.height - bleed;
            for row in rows {
                y -= row.height;
                let x = if centered {
                    (size.width - row.size.width) / 2.0
                } else {
                    bleed
                };
                row.draw(NSPoint::new(x, y + (row.height - row.size.height) / 2.0));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn style(roll: Roll, smaller_next: bool) -> Style {
        let settings = Settings {
            roll,
            smaller_next,
            ..Settings::default()
        };
        Style::new(&settings, 20.0, 400.0, 2, false, 2.0)
    }

    /// Kotak sebuah baris: kiri, atas, kanan, bawah.
    type Bounds = [f64; 4];

    fn bounds(style: &Style, spot: NSPoint, width: f64, height: f64, scale: f64) -> Bounds {
        let (width, height) = (width * scale, height * scale * style.font_size);
        let left = match style.roll {
            Roll::Up => spot.x - width / 2.0,
            Roll::Left => spot.x,
        };
        [left, -spot.y, left + width, -spot.y + height]
    }

    fn overlap(a: Bounds, b: Bounds) -> bool {
        // Letaknya dibulatkan ke piksel, jadi boleh bersentuhan.
        let slack = 1.0;
        a[0] + slack < b[2] && b[0] + slack < a[2] && a[1] + slack < b[3] && b[1] + slack < a[3]
    }

    #[test]
    fn slots_follow_each_other_without_overlapping() {
        for (pinyin, meaning, next_scale) in [
            (false, false, NEXT_SCALE),
            (true, false, NEXT_SCALE),
            (false, true, NEXT_SCALE),
            (true, true, NEXT_SCALE),
            (true, true, 1.0),
        ] {
            let layout = Layout {
                pinyin,
                meaning,
                next_scale,
            };
            assert_eq!(layout.top(0), 0.0);
            let mut bottom = layout.height(0);
            for slot in 1..4 {
                assert!((layout.top(slot) - bottom - NEXT_GAP).abs() < 1e-9);
                bottom = layout.top(slot) + layout.next_height();
                assert!((layout.height(slot) - bottom).abs() < 1e-9);
            }
        }
    }

    /// Memeriksa setiap baris di sepanjang guliran, bukan hanya sebelum dan sesudahnya.
    #[test]
    fn rolling_lines_never_overlap() {
        let widths = [300.0, 120.0, 390.0, 80.0, 250.0, 310.0, 40.0, 200.0];
        for (roll, smaller) in [
            (Roll::Up, false),
            (Roll::Up, true),
            (Roll::Left, false),
            (Roll::Left, true),
        ] {
            let style = style(roll, smaller);
            let layout = style.layout(true, true);
            let lines = |first: usize| {
                let slots = (0..3).map(|slot| (slot, widths[first + slot]));
                let spots = style.spots(layout, slots);
                (first..first + 3).zip(spots).collect::<Vec<Placed>>()
            };
            let reach = |first: usize| {
                let widths = widths[first..first + 3].iter().enumerate();
                let total: f64 = widths.map(|(slot, width)| width * layout.scale(slot)).sum();
                (total + 2.0 * style.side_gap(), style.height(true, true))
            };
            // Maju satu baris, mundur satu baris, lalu melompat jauh ke dua arah.
            for (from, to) in [(0, 1), (1, 0), (0, 5), (5, 0), (0, 2)] {
                let (old, new) = (lines(from), lines(to));
                let distance = travel(&old, &new, distances(&style, reach(from), reach(to)));
                let place = |lines: &[Placed], index| {
                    let slot = lines.iter().position(|(other, _)| *other == index)?;
                    Some((lines[slot].1, slot))
                };
                for step in 0..=10 {
                    let t = f64::from(step) / 10.0;
                    let mix = |a: f64, b: f64| a + (b - a) * t;
                    let shown: Vec<Bounds> = (0..widths.len())
                        .filter_map(|index| {
                            let (before, after) = (place(&old, index), place(&new, index));
                            let (a, b, scales, spoken) = match (before, after) {
                                (Some((a, from)), Some((b, to))) => {
                                    (a, b, (layout.scale(from), layout.scale(to)), from == 0)
                                }
                                (Some((a, slot)), None) => {
                                    let b = NSPoint::new(a.x + distance.x, a.y + distance.y);
                                    (a, b, (layout.scale(slot), layout.scale(slot)), slot == 0)
                                }
                                (None, Some((b, slot))) => {
                                    let a = NSPoint::new(b.x - distance.x, b.y - distance.y);
                                    (a, b, (layout.scale(slot), layout.scale(slot)), slot == 0)
                                }
                                (None, None) => return None,
                            };
                            // Arti baris yang turun lagi langsung hilang.
                            let demoted = matches!((before, after), (Some((_, 0)), Some(_)));
                            let meaning = spoken && !demoted;
                            let height = if meaning {
                                layout.height(0)
                            } else {
                                line_height(true)
                            };
                            let spot = NSPoint::new(mix(a.x, b.x), mix(a.y, b.y));
                            let scale = mix(scales.0, scales.1);
                            Some(bounds(&style, spot, widths[index], height, scale))
                        })
                        .collect();
                    for (index, &line) in shown.iter().enumerate() {
                        for &other in &shown[index + 1..] {
                            assert!(
                                !overlap(line, other),
                                "{roll:?} {smaller} {from} ke {to} di {t}: {line:?} dan {other:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn upcoming_lines_are_to_the_right_when_rolling_left() {
        let style = style(Roll::Left, false);
        let layout = style.layout(true, false);
        let spots = style.spots(layout, [(0, 100.0), (1, 200.0)].into_iter());
        assert_eq!(spots[0], NSPoint::ZERO);
        assert_eq!(spots[1], NSPoint::new(100.0 + style.side_gap(), 0.0));
        // Semuanya di satu baris, jadi tingginya tidak bergantung pada banyaknya baris.
        let single = Style {
            next_lines: 0,
            ..style.clone()
        };
        assert_eq!(style.height(true, true), single.height(true, true));
    }

    #[test]
    fn long_lines_pan_until_their_end_is_visible() {
        assert_eq!(pan(200.0, Some(100.0), 30.0, 400.0, 0.5), 0.0, "sudah muat");
        let at = |progress| pan(600.0, Some(300.0), 30.0, 400.0, progress);
        assert_eq!(at(0.0), 0.0);
        assert_eq!(at(0.25), 0.0, "diam dulu supaya awalnya terbaca");
        assert!(at(0.5) > 0.0 && at(0.5) < at(0.85));
        assert_eq!(at(0.85), 600.0 + 30.0 + 100.0 - 400.0);
        assert_eq!(at(1.0), at(0.85));
        assert_eq!(pan(600.0, None, 30.0, 400.0, 1.0), 200.0);
    }
}
