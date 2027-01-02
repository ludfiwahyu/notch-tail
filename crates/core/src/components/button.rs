//! Tombol bertulisan atau berikon.

use super::painter::{Icon, Painter, Ruler};
use crate::notch::geometry::{Point, Rect};
use crate::utils::drawing::{Font, Limit};
use crate::utils::palette::Palette;

pub const RADIUS: f64 = 5.0;
const TEXT: Font = Font::Regular(13.0);
/// Pintasan keyboard di samping tulisannya, dan jaraknya.
const HINT: Font = Font::Regular(11.0);
const HINT_GAP: f64 = 8.0;
/// Ikon di depan tulisannya, dan jaraknya.
const ICON: f64 = 11.0;
const ICON_GAP: f64 = 6.0;
/// Jarak tulisan dari tepi tombol.
const INSET: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face<'a> {
    /// Tulisan, dan pintasan keyboard-nya bila ada.
    Title(&'a str, &'a str),
    /// Ikon kecil di depan tulisannya.
    Named(Icon, &'a str),
    /// Ikon dan tingginya.
    Icon(Icon, f64),
}

impl Face<'_> {
    /// Lebar tombol yang membuat tulisannya tidak terpotong.
    pub fn width(self, ruler: &(impl Ruler + ?Sized)) -> f64 {
        let wide = |text, font| ruler.measure(text, font, Limit::Nothing).width.ceil();
        let inside = match self {
            Self::Title(title, "") => wide(title, TEXT),
            Self::Title(title, hint) => wide(title, TEXT) + HINT_GAP + wide(hint, HINT),
            Self::Named(_, title) => ICON + ICON_GAP + wide(title, TEXT),
            Self::Icon(_, size) => size,
        };
        inside + 2.0 * INSET
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// Tombol utama, yang memakai warna aksen.
    pub main: bool,
    pub disabled: bool,
    /// Di bawah kursor, atau dipilih dengan keyboard.
    pub highlighted: bool,
    /// Dipilih dengan keyboard.
    pub focused: bool,
}

pub fn draw(painter: &impl Painter, palette: &Palette, area: Rect, face: Face, look: Look) {
    let (fill, paint) = if look.disabled {
        (palette.control.faded(0.5), palette.disabled)
    } else if look.main {
        (palette.accent, palette.on_accent)
    } else {
        (palette.control, palette.label)
    };
    painter.rounded(area, RADIUS, fill);
    if look.highlighted && !look.disabled {
        painter.rounded(area, RADIUS, palette.hovered);
    }
    if look.focused {
        ring(painter, palette, area, RADIUS);
    }
    match face {
        Face::Title(title, "") => painter.write_centered(title, TEXT, area, paint),
        Face::Title(title, hint) => {
            let [named, hinted] = [(title, TEXT), (hint, HINT)]
                .map(|(text, font)| painter.measure(text, font, Limit::Nothing));
            let width = named.width + HINT_GAP + hinted.width;
            let x = area.x + (area.width - width) / 2.0;
            let at = |x, height| Point::new(x, area.y + (area.height - height) / 2.0);
            painter.write(title, TEXT, Limit::Nothing, at(x, named.height), paint);
            let x = x + named.width + HINT_GAP;
            let faint = paint.faded(0.65);
            painter.write(hint, HINT, Limit::Nothing, at(x, hinted.height), faint);
        }
        Face::Named(icon, title) => {
            let named = painter.measure(title, TEXT, Limit::Nothing);
            let x = area.x + (area.width - ICON - ICON_GAP - named.width) / 2.0;
            let mark = Rect::new(x, area.y, ICON, area.height);
            painter.icon(icon, ICON, mark, paint);
            let y = area.y + (area.height - named.height) / 2.0;
            let at = Point::new(x + ICON + ICON_GAP, y);
            painter.write(title, TEXT, Limit::Nothing, at, paint);
        }
        Face::Icon(icon, size) => painter.icon(icon, size, area, paint),
    }
}

/// Garis di sekeliling yang dipilih dengan keyboard.
pub fn ring(painter: &impl Painter, palette: &Palette, area: Rect, radius: f64) {
    let around = Rect::new(
        area.x - 2.0,
        area.y - 2.0,
        area.width + 4.0,
        area.height + 4.0,
    );
    painter.bordered(around, radius + 2.0, 1.5, palette.label);
}
