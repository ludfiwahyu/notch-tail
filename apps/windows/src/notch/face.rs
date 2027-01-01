//! Wajah kecil yang berkedip di samping notch selama tidak ada lagu. Bentuknya ada di `core`.

use std::time::Duration;

pub use notch_tail_core::notch::face::{BLINK_INTERVAL, rest};
use notch_tail_core::notch::face::{MOUTH_STROKE, blink, eyes, mouth, nose};
use notch_tail_core::notch::geometry::{Point, Rect};
use windows::core::Result;

use crate::utils::drawing::{Canvas, WHITE};

/// Menggambar di tengah `area`. Tanpa `elapsed` matanya tidak berkedip.
pub fn draw(canvas: &Canvas, area: Rect, elapsed: Option<Duration>) -> Result<()> {
    let middle = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
    let open = elapsed.map_or(1.0, blink);
    canvas.scaled(middle, 1.0, |canvas| {
        for eye in eyes() {
            let height = eye.height * open;
            let y = eye.y + (eye.height - height) / 2.0;
            let eye = Rect { y, height, ..eye };
            canvas.rounded(eye, height / 2.0, WHITE);
        }
        let nose = nose();
        canvas.rounded(nose, nose.width / 2.0, WHITE);
        canvas.curve(mouth(), MOUTH_STROKE, WHITE)
    })
}
