//! Warna dan jenis huruf, dalam bentuk yang sama di semua platform.

use crate::settings::Color;

/// Perbedaan terang yang membuat saklar, slider, dan tulisan terlihat di latarnya, menurut WCAG.
const VISIBLE: f64 = 4.0;
/// Banyaknya campuran yang dicoba untuk mencapainya.
const MIXES: u32 = 20;

/// Warna merah, hijau, biru, masing-masing 0 sampai 1, dan kepekatannya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub color: [f64; 3],
    pub alpha: f64,
}

pub const BLACK: Paint = Paint::gray(0.0, 1.0);
pub const WHITE: Paint = Paint::gray(1.0, 1.0);

impl Paint {
    pub const fn gray(white: f64, alpha: f64) -> Self {
        Self::new([white; 3], alpha)
    }

    pub const fn new(color: [f64; 3], alpha: f64) -> Self {
        Self { color, alpha }
    }

    pub fn faded(self, opacity: f64) -> Self {
        Self {
            alpha: self.alpha * opacity,
            ..self
        }
    }

    /// Warna yang sama, dicampur putih atau hitam seperlunya sampai terlihat di `background`.
    pub fn visible_on(self, background: Self) -> Self {
        let back = background.luminance();
        let contrast = |paint: Self| {
            let light = paint.luminance();
            (light.max(back) + 0.05) / (light.min(back) + 0.05)
        };
        // Di luminans ini kontrasnya sama terhadap putih dan hitam.
        let end = if back < 0.18 { 1.0 } else { 0.0 };
        let mixed = |step| {
            let part = f64::from(step) / f64::from(MIXES);
            let color = self.color.map(|value| value + (end - value) * part);
            Self { color, ..self }
        };
        let mut mixes = (0..MIXES).map(mixed);
        let found = mixes.find(|paint| contrast(*paint) >= VISIBLE);
        found.unwrap_or_else(|| mixed(MIXES))
    }

    /// Terangnya bagi mata: 0 untuk hitam, 1 untuk putih.
    fn luminance(self) -> f64 {
        let [red, green, blue] = self.color.map(|value| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }
}

impl From<Color> for Paint {
    fn from(Color(red, green, blue): Color) -> Self {
        Self::new(
            [red, green, blue].map(|value| f64::from(value) / 255.0),
            1.0,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Font {
    Regular(f64),
    Bold(f64),
    /// Isinya satu karakter dari font ikon.
    Icon(f64),
}

/// Yang dilakukan pada teks yang terlalu lebar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Nothing,
    /// Dipotong dengan elipsis.
    Cut(f64),
    /// Dilipat ke baris berikutnya.
    Wrap(f64),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_change_only_when_they_would_be_hard_to_see() {
        let brown = Paint::from(Color(79, 59, 53));
        let [red, green, blue] = brown.visible_on(BLACK).color;
        assert!(red > green && green > blue && blue > 0.3, "tetap cokelat");
        assert_eq!(brown.visible_on(WHITE), brown);

        let yellow = Paint::from(Color(255, 210, 60));
        assert_eq!(yellow.visible_on(BLACK), yellow);
        assert!(yellow.visible_on(WHITE).color[0] < 0.7);

        // Warna yang sama dengan latarnya pun menjadi terlihat.
        for background in [BLACK, WHITE] {
            let [value, ..] = background.visible_on(background).color;
            assert!((value - background.color[0]).abs() > 0.4);
        }
    }
}
