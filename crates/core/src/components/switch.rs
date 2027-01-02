//! Saklar nyala dan mati, serta kenop putihnya yang juga dipakai slider.

use super::painter::Painter;
use crate::notch::geometry::{Point, Rect, Size};
use crate::utils::drawing::{Paint, WHITE};
use crate::utils::palette::Palette;

pub const SIZE: Size = Size::new(36.0, 20.0);
/// Garis tengah kenopnya.
pub const KNOB: f64 = 16.0;

/// Letak kenop saat saklarnya diam.
pub fn rest(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

/// `position` adalah letak kenopnya: 0 untuk mati, 1 untuk nyala.
pub fn draw(painter: &impl Painter, palette: &Palette, area: Rect, position: f64) {
    let radius = area.height / 2.0;
    painter.rounded(area, radius, palette.control);
    painter.rounded(area, radius, palette.accent.faded(position));
    let gap = (area.height - KNOB) / 2.0;
    let x = area.x + gap + position * (area.width - KNOB - 2.0 * gap);
    knob(painter, Point::new(x, area.y + gap));
}

/// Kenop putih, dengan tepi gelap supaya terlihat di latar terang.
pub fn knob(painter: &impl Painter, Point { x, y }: Point) {
    let radius = KNOB / 2.0;
    let edge = Rect::new(x - 0.5, y, KNOB + 1.0, KNOB + 1.0);
    painter.rounded(edge, radius + 0.5, Paint::gray(0.0, 0.18));
    painter.rounded(Rect::new(x, y, KNOB, KNOB), radius, WHITE);
}
