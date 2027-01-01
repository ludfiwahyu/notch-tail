//! Title bar yang menyatu dengan isi jendelanya, untuk platform yang tombol tutupnya digambar sendiri.

use super::painter::{Icon, Painter};
use crate::notch::geometry::Rect;
use crate::utils::drawing::{Paint, WHITE};
use crate::utils::palette::Palette;

pub const HEIGHT: f64 = 38.0;
const CLOSE_WIDTH: f64 = 46.0;
const CLOSE_RED: Paint = Paint::new([0.77, 0.17, 0.11], 1.0);

/// Tombol tutup di jendela selebar `width`.
pub fn close_button(width: f64) -> Rect {
    Rect::new(width - CLOSE_WIDTH, 0.0, CLOSE_WIDTH, HEIGHT - 6.0)
}

pub fn draw_close(painter: &impl Painter, palette: &Palette, area: Rect, hovered: bool) {
    let ink = if hovered {
        painter.rounded(area, 0.0, CLOSE_RED);
        WHITE
    } else {
        palette.label
    };
    painter.icon(Icon::CloseWindow, 10.0, area, ink);
}
