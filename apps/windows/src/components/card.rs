//! Kotak yang mengambang di atas isi lain, dengan bayangan di sekelilingnya.

use notch_tail_core::notch::geometry::Rect;
use windows::core::Result;

use crate::utils::drawing::{BLACK, Canvas};
use crate::utils::palette::Palette;

pub const CORNER_RADIUS: f64 = 8.0;
const BLUR: f64 = 8.0;
/// Lebih jauh dari ini dari tepi kotaknya, bayangannya tidak terlihat lagi.
pub const SHADOW: f64 = 3.0 * BLUR;

/// Harus dipanggil di luar `clipped`, `faded`, dan `scaled`, seperti `Canvas::blurred`.
pub fn shadow(canvas: &Canvas, area: Rect, opacity: f64) -> Result<()> {
    let shadow = canvas.blurred(BLACK.faded(0.45 * opacity), BLUR, |canvas| {
        canvas.rounded(area, CORNER_RADIUS, BLACK);
    })?;
    canvas.image(&shadow);
    Ok(())
}

pub fn fill(canvas: &Canvas, palette: &Palette, area: Rect) {
    canvas.rounded(area, CORNER_RADIUS, palette.list);
    canvas.bordered(area, CORNER_RADIUS, 1.0, palette.line);
}
