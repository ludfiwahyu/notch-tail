//! Slider untuk posisi lagu, volume, dan HUD.

use notch_tail_core::notch::geometry::{Point, Rect};

use windows::Win32::Graphics::Direct2D::ID2D1Image;
use windows::core::Result;

use crate::utils::drawing::{Canvas, Paint};

const TRACK_HEIGHT: f64 = 5.0;
const DRAGGED_TRACK_HEIGHT: f64 = 9.0;
const GLOW_RADIUS: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrubber {
    pub area: Rect,
    /// Lebar bagian yang terisi.
    filled: f64,
    dragging: bool,
    paint: Paint,
    /// Warnanya memudar ke kiri.
    gradient: bool,
    /// Bercahaya di belakang bagian yang terisi.
    glowing: bool,
}

impl Scrubber {
    /// `dragged` adalah nilai yang sedang dituju pengguna, bila slidernya sedang digeser.
    pub fn new(area: Rect, value: i64, max: i64, dragged: Option<i64>, paint: Paint) -> Self {
        let value = dragged.unwrap_or(value).clamp(0, max.max(0));
        let width = area.width * value as f64 / max.max(1) as f64;
        Self {
            area,
            // Perubahan yang lebih kecil dari setengah poin tidak terlihat.
            filled: (width * 2.0).round() / 2.0,
            dragging: dragged.is_some(),
            paint,
            gradient: false,
            glowing: false,
        }
    }

    pub fn styled(self, gradient: bool, glowing: bool) -> Self {
        Self {
            gradient,
            glowing,
            ..self
        }
    }

    /// Alur slidernya, dan bagiannya yang terisi.
    fn parts(&self) -> (Rect, Option<Rect>) {
        let height = if self.dragging {
            DRAGGED_TRACK_HEIGHT
        } else {
            TRACK_HEIGHT
        };
        let y = self.area.y + (self.area.height - height) / 2.0;
        let track = Rect::new(self.area.x, y, self.area.width, height);
        let filled = Rect {
            width: self.filled.max(height),
            ..track
        };
        (track, (self.filled > 0.0).then_some(filled))
    }

    pub fn draw(&self, canvas: &Canvas) {
        let (track, filled) = self.parts();
        let radius = track.height / 2.0;
        canvas.rounded(track, radius, Paint::gray(0.6, 0.35));
        let Some(filled) = filled else {
            return;
        };
        if self.gradient {
            let ends = (
                Point::new(filled.x, filled.y),
                Point::new(filled.x + filled.width, filled.y),
            );
            let paints = [self.paint.faded(0.2), self.paint];
            // Gagal hanya bila kartu grafisnya berganti, dan semuanya digambar ulang setelah itu.
            let _ = canvas.gradient(filled, radius, ends, &paints);
        } else {
            canvas.rounded(filled, radius, self.paint);
        }
    }

    /// Cahayanya, bila menyala. Harus dibuat di luar `clipped`, dan digambar sebelum slidernya.
    pub fn glow(&self, canvas: &Canvas, opacity: f64) -> Result<Option<ID2D1Image>> {
        let (track, filled) = self.parts();
        let filled = filled.filter(|_| self.glowing);
        let paint = self.paint.faded(0.8 * opacity);
        let glow = filled.map(|filled| {
            canvas.blurred(paint, GLOW_RADIUS, |canvas| {
                canvas.rounded(filled, track.height / 2.0, self.paint);
            })
        });
        glow.transpose()
    }
}

/// Nilai slider saat kursor berada di `point`.
pub fn value_at(area: Rect, point: Point, max: i64) -> i64 {
    let fraction = ((point.x - area.x) / area.width.max(1.0)).clamp(0.0, 1.0);
    (fraction * max as f64) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::drawing::WHITE;

    #[test]
    fn the_filled_part_follows_the_value() {
        let area = Rect::new(-50.0, 10.0, 200.0, 14.0);
        let filled = |value, max, dragged| Scrubber::new(area, value, max, dragged, WHITE).filled;
        assert_eq!(filled(50, 100, None), 100.0);
        assert_eq!(filled(50, 100, Some(25)), 50.0);
        assert_eq!(filled(500, 100, None), 200.0);
        assert_eq!(filled(5, 0, None), 0.0, "tanpa durasi");
    }

    #[test]
    fn dragging_outside_the_slider_stops_at_its_ends() {
        let area = Rect::new(-50.0, 10.0, 200.0, 14.0);
        let at = |x| value_at(area, Point::new(x, 0.0), 1_000);
        assert_eq!(at(-50.0), 0);
        assert_eq!(at(50.0), 500);
        assert_eq!(at(900.0), 1_000);
        assert_eq!(at(-900.0), 0);
    }
}
