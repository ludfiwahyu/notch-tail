//! Batang-batang yang bergerak selama lagu diputar.
//!
//! Tingginya acak semu dan berulang, bukan dihitung dari suara.

use std::time::Duration;

use notch_tail_core::notch::geometry::Rect;

use crate::utils::drawing::{Canvas, Paint};

const BAR_WIDTH: f64 = 2.0;
const HEIGHT: f64 = 12.0;
/// Tinggi batang saat diam, dibanding tinggi penuhnya.
const REST: f64 = 0.35;
const STEP_SECONDS: f64 = 0.3;
/// Jarak antar gambar selama hanya batangnya yang bergerak.
pub const FRAME: Duration = Duration::from_millis(42);
/// Tinggi setiap batang dari waktu ke waktu.
const PATTERN: [[f64; 8]; 4] = [
    [0.45, 0.90, 0.60, 0.75, 0.35, 1.00, 0.55, 0.80],
    [1.00, 0.50, 0.85, 0.40, 0.95, 0.65, 0.35, 0.70],
    [0.60, 0.80, 0.35, 1.00, 0.70, 0.45, 0.90, 0.50],
    [0.35, 0.65, 0.95, 0.55, 0.80, 0.40, 0.75, 1.00],
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Bars {
    #[default]
    Resting,
    Moving,
    /// Tinggi yang berbeda-beda tanpa gerakan, untuk pengguna yang mematikan animasi.
    Still,
}

impl Bars {
    pub fn new(playing: bool, reduce_motion: bool) -> Self {
        match (playing, reduce_motion) {
            (false, _) => Self::Resting,
            (true, false) => Self::Moving,
            (true, true) => Self::Still,
        }
    }

    /// Menggambar di tengah `area`. `elapsed` adalah waktu sejak aplikasi dibuka.
    pub fn draw(self, canvas: &Canvas, area: Rect, elapsed: Duration, paint: Paint) {
        // Jarak antar batang sama dengan lebarnya.
        let width = (2 * PATTERN.len() - 1) as f64 * BAR_WIDTH;
        let left = area.x + (area.width - width) / 2.0;
        let middle = area.y + area.height / 2.0;
        for (index, heights) in PATTERN.iter().enumerate() {
            let height = HEIGHT * self.height(heights, elapsed);
            let x = left + (2 * index) as f64 * BAR_WIDTH;
            let bar = Rect::new(x, middle - height / 2.0, BAR_WIDTH, height);
            canvas.rounded(bar, BAR_WIDTH / 2.0, paint);
        }
    }

    fn height(self, heights: &[f64; 8], elapsed: Duration) -> f64 {
        match self {
            Self::Resting => REST,
            Self::Still => heights[0],
            Self::Moving => {
                let step = elapsed.as_secs_f64() / STEP_SECONDS;
                let (index, part) = (step as usize, step.fract());
                // Kembali ke awal, supaya sambungan antar putaran tidak terlihat.
                let at = |index: usize| heights[index % heights.len()];
                at(index) + (at(index + 1) - at(index)) * part
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_repeats_without_a_jump() {
        let height = |seconds: f64| {
            let elapsed = Duration::from_secs_f64(seconds);
            Bars::Moving.height(&PATTERN[0], elapsed)
        };
        let round = STEP_SECONDS * 8.0;
        assert_eq!(height(0.0), PATTERN[0][0]);
        assert!((height(round - 1e-6) - height(0.0)).abs() < 1e-3);
        for step in 0..1000 {
            let height = height(f64::from(step) * 0.01);
            assert!((REST..=1.0).contains(&height));
        }
    }
}
