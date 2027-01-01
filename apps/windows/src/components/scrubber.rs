//! Slider untuk posisi lagu.

use notch_tail_core::notch::geometry::{Point, Rect};

use crate::utils::drawing::{Canvas, Paint};

const TRACK_HEIGHT: f64 = 5.0;
const DRAGGED_TRACK_HEIGHT: f64 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrubber {
    pub area: Rect,
    /// Lebar bagian yang terisi.
    filled: f64,
    dragging: bool,
    paint: Paint,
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
        }
    }

    pub fn draw(&self, canvas: &Canvas) {
        let height = if self.dragging {
            DRAGGED_TRACK_HEIGHT
        } else {
            TRACK_HEIGHT
        };
        let y = self.area.y + (self.area.height - height) / 2.0;
        let track = Rect::new(self.area.x, y, self.area.width, height);
        canvas.rounded(track, height / 2.0, Paint::gray(0.6, 0.35));
        if self.filled > 0.0 {
            let filled = Rect {
                width: self.filled.max(height),
                ..track
            };
            canvas.rounded(filled, height / 2.0, self.paint);
        }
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
