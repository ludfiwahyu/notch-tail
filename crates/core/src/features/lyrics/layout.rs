//! Ukuran dan letak baris lirik, serta cara semuanya bergeser saat baris berganti.
//!
//! Titik asalnya berada di tengah atas tempat lirik, atau di kiri atasnya bila liriknya bergulir ke
//! kiri, dan y bertambah ke bawah.

use std::time::Duration;

use crate::notch::geometry::Point;
use crate::settings::{Color, Roll, Settings, Typeface};

// Ukuran berikut relatif terhadap ukuran font baris yang sedang dinyanyikan.
pub const LINE_HEIGHT: f64 = 1.18;
pub const PINYIN_SCALE: f64 = 0.65;
pub const MEANING_SCALE: f64 = 0.65;
/// Ukuran baris berikutnya bila dikecilkan.
const NEXT_SCALE: f64 = 0.65;
/// Jarak antar baris: ke bawah, dan ke samping.
const NEXT_GAP: f64 = 0.2;
const SIDE_GAP: f64 = 1.5;

/// Kepekatan baris berikutnya.
pub const NEXT_OPACITY: f32 = 0.55;

pub const ROLL: Duration = Duration::from_millis(300);

/// Tepi jendela yang memudar, di luar tempat liriknya.
pub const EDGE: f64 = 8.0;
/// Di tepi kanan, sebagian lagi di dalamnya, karena di sana baris berikutnya bisa terpotong.
pub const CUT: f64 = 16.0;

/// Baris yang tidak muat digeser selama bagian ini dari lamanya dinyanyikan.
const PAN: (f64, f64) = (0.25, 0.85);
/// Setelah digeser, baris berikutnya terlihat paling banyak selebar ini, relatif terhadap jendela.
const REVEAL: f64 = 0.25;
/// Sedikit lebih lama daripada jarak antar tick, supaya geserannya tidak tersendat.
pub const PAN_STEP: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// Huruf untuk liriknya, dan untuk pinyin serta artinya.
    pub words: Typeface,
    pub small: Typeface,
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
    /// Tebal garis di sekeliling huruf dibanding ukuran font-nya. 0 berarti tanpa garis.
    pub outline: f64,
    pub outline_color: Color,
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
        let [words, small] = settings.typefaces();
        Self {
            words,
            small,
            font_size,
            max_width,
            next_lines,
            roll: settings.roll,
            smaller_next: settings.smaller_next,
            still,
            text_color: settings.text_color,
            pinyin_color: settings.pinyin_color,
            meaning_color: settings.meaning_color,
            outline: settings.outline_width / 100.0,
            outline_color: settings.outline_color,
            pixels,
        }
    }

    /// Gaya untuk baris berikutnya yang tampil sendirian, terpisah dari baris yang sedang
    /// dinyanyikan.
    pub fn for_next(&self) -> Self {
        Self {
            font_size: self.font_size * self.next_scale(),
            ..self.clone()
        }
    }

    /// Tinggi yang dibutuhkan untuk lagu dengan atau tanpa pinyin dan arti.
    pub fn height(&self, pinyin: bool, meaning: bool) -> f64 {
        let below = match self.roll {
            Roll::Up => self.next_lines,
            Roll::Left => 0,
        };
        (self.stack(pinyin, meaning).height(below) * self.font_size).ceil()
    }

    pub fn stack(&self, pinyin: bool, meaning: bool) -> Stack {
        Stack {
            pinyin,
            meaning,
            next_scale: self.next_scale(),
        }
    }

    /// Baris yang terlalu lebar dikecilkan sampai muat. Kalau tidak, baris itu digeser.
    pub fn shrinks(&self) -> bool {
        self.still || self.roll == Roll::Up
    }

    /// Dibulatkan ke piksel terdekat, supaya teks tajam.
    pub fn align(&self, length: f64) -> f64 {
        (length * self.pixels).round() / self.pixels
    }

    /// Letak setiap baris di jendela. `lines` berisi slot dan lebarnya, berurutan.
    pub fn spots(&self, stack: Stack, lines: impl Iterator<Item = (usize, f64)>) -> Vec<Point> {
        let mut x = 0.0;
        let spot = |(slot, width): (usize, f64)| match self.roll {
            Roll::Up => Point::new(0.0, self.align(stack.top(slot) * self.font_size)),
            Roll::Left => {
                let scale = stack.scale(slot);
                // Baris yang lebih kecil berada di tengah baris yang sedang dinyanyikan.
                let lower = (1.0 - scale) * LINE_HEIGHT / 2.0 * self.font_size;
                let spot = Point::new(self.align(x), self.align(lower));
                x += width * scale + self.side_gap();
                spot
            }
        };
        lines.map(spot).collect()
    }

    fn side_gap(&self) -> f64 {
        SIDE_GAP * self.font_size
    }

    fn next_scale(&self) -> f64 {
        if self.smaller_next { NEXT_SCALE } else { 1.0 }
    }

    /// Sejauh apa semua baris digeser ke kiri, supaya baris panjang terbaca seluruhnya. `lines`
    /// sama seperti di `length`, dan `progress` bagian baris sekarang yang sudah dinyanyikan.
    pub fn pan(
        &self,
        mut lines: impl Iterator<Item = (usize, f64, Point)>,
        window: f64,
        progress: f64,
    ) -> f64 {
        match lines.next() {
            Some((0, width, _)) if !self.shrinks() => {
                let next = lines.next().map(|(_, next, _)| next * self.next_scale());
                pan(width, next, self.side_gap(), window, progress)
            }
            _ => 0.0,
        }
    }
}

/// Susunan baris dari atas ke bawah, dalam satuan ukuran font.
#[derive(Clone, Copy)]
pub struct Stack {
    pinyin: bool,
    meaning: bool,
    /// Ukuran baris berikutnya dibanding baris yang sedang dinyanyikan.
    next_scale: f64,
}

impl Stack {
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

    pub fn scale(self, slot: usize) -> f64 {
        if slot == 0 { 1.0 } else { self.next_scale }
    }
}

/// Tinggi teks satu baris beserta pinyin-nya.
pub fn line_height(pinyin: bool) -> f64 {
    LINE_HEIGHT * if pinyin { 1.0 + PINYIN_SCALE } else { 1.0 }
}

/// Urutan baris di dalam lagu, dan letaknya di jendela.
pub type Placed = (usize, Point);

/// Sejauh apa semua baris bergeser bersama-sama saat isi `old` berganti menjadi `new`: sejauh baris
/// yang ada di keduanya, atau sejauh `(maju, mundur)` menurut arah lagunya bila tidak ada.
pub fn travel(old: &[Placed], new: &[Placed], (forward, backward): (Point, Point)) -> Point {
    let kept = new.iter().find_map(|(index, to)| {
        let (_, from) = old.iter().find(|(old, _)| old == index)?;
        Some(Point::new(to.x - from.x, to.y - from.y))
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

/// Lebar dan tinggi semua baris yang tampil. `lines` berisi slot, lebar, dan letaknya.
pub fn length(
    style: &Style,
    stack: Stack,
    lines: impl Iterator<Item = (usize, f64, Point)>,
) -> (f64, f64) {
    let ends = lines.map(|(slot, width, spot)| {
        let width = width * stack.scale(slot);
        match style.roll {
            Roll::Up => width,
            Roll::Left => spot.x + width,
        }
    });
    let height = style.height(stack.pinyin, stack.meaning);
    (ends.fold(0.0, f64::max), height)
}

/// Geseran saat tidak ada baris yang tetap tampil, ke baris sesudahnya dan ke baris sebelumnya: baris
/// yang baru menyambung tepat setelah atau sebelum yang lama.
pub fn distances(style: &Style, old: (f64, f64), new: (f64, f64)) -> (Point, Point) {
    match style.roll {
        Roll::Up => {
            let y = style.align(new.1 + NEXT_GAP * style.font_size);
            (Point::new(0.0, -y), Point::new(0.0, y))
        }
        Roll::Left => {
            let far = |width: f64| style.align(width + style.side_gap());
            (Point::new(-far(old.0), 0.0), Point::new(far(new.0), 0.0))
        }
    }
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

    fn bounds(style: &Style, spot: Point, width: f64, height: f64, scale: f64) -> Bounds {
        let (width, height) = (width * scale, height * scale * style.font_size);
        let left = match style.roll {
            Roll::Up => spot.x - width / 2.0,
            Roll::Left => spot.x,
        };
        [left, spot.y, left + width, spot.y + height]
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
            let stack = Stack {
                pinyin,
                meaning,
                next_scale,
            };
            assert_eq!(stack.top(0), 0.0);
            let mut bottom = stack.height(0);
            for slot in 1..4 {
                assert!((stack.top(slot) - bottom - NEXT_GAP).abs() < 1e-9);
                bottom = stack.top(slot) + stack.next_height();
                assert!((stack.height(slot) - bottom).abs() < 1e-9);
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
            let stack = style.stack(true, true);
            let lines = |first: usize| {
                let slots = (0..3).map(|slot| (slot, widths[first + slot]));
                let spots = style.spots(stack, slots);
                (first..first + 3).zip(spots).collect::<Vec<Placed>>()
            };
            let reach = |first: usize| {
                let widths = widths[first..first + 3].iter().enumerate();
                let total: f64 = widths.map(|(slot, width)| width * stack.scale(slot)).sum();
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
                                    (a, b, (stack.scale(from), stack.scale(to)), from == 0)
                                }
                                (Some((a, slot)), None) => {
                                    let b = Point::new(a.x + distance.x, a.y + distance.y);
                                    (a, b, (stack.scale(slot), stack.scale(slot)), slot == 0)
                                }
                                (None, Some((b, slot))) => {
                                    let a = Point::new(b.x - distance.x, b.y - distance.y);
                                    (a, b, (stack.scale(slot), stack.scale(slot)), slot == 0)
                                }
                                (None, None) => return None,
                            };
                            // Arti baris yang turun lagi langsung hilang.
                            let demoted = matches!((before, after), (Some((_, 0)), Some(_)));
                            let meaning = spoken && !demoted;
                            let height = if meaning {
                                stack.height(0)
                            } else {
                                line_height(true)
                            };
                            let spot = Point::new(mix(a.x, b.x), mix(a.y, b.y));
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
        let stack = style.stack(true, false);
        let spots = style.spots(stack, [(0, 100.0), (1, 200.0)].into_iter());
        assert_eq!(spots[0], Point::ZERO);
        assert_eq!(spots[1], Point::new(100.0 + style.side_gap(), 0.0));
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
