//! Batang gulir di tepi kanan isi yang tidak muat.

use super::painter::Painter;
use crate::notch::geometry::Rect;
use crate::utils::palette::Palette;

/// Tempat batangnya, dan tebal batangnya sendiri.
pub const WIDTH: f64 = 12.0;
const THICKNESS: f64 = 5.0;
const SHORTEST: f64 = 30.0;

/// Gulungan paling jauh untuk isi setinggi `whole` di dalam `viewport`.
pub fn most(viewport: Rect, whole: f64) -> f64 {
    (whole - viewport.height).max(0.0)
}

/// Letak batangnya. `None` bila semua isinya terlihat.
pub fn bar(viewport: Rect, whole: f64, scroll: f64) -> Option<Rect> {
    let most = most(viewport, whole);
    let Rect {
        x,
        y,
        width,
        height,
    } = viewport;
    (most > 0.0).then(|| {
        let length = length(viewport, whole);
        let y = y + (height - length) * scroll / most;
        Rect::new(x + width - WIDTH, y, WIDTH, length)
    })
}

fn length(viewport: Rect, whole: f64) -> f64 {
    (viewport.height * viewport.height / whole).max(SHORTEST)
}

/// Gulungan saat batangnya diseret, dengan kursor di tengah batangnya.
pub fn dragged(viewport: Rect, whole: f64, cursor: f64) -> f64 {
    let length = length(viewport, whole);
    let fraction = (cursor - viewport.y - length / 2.0) / (viewport.height - length);
    fraction.clamp(0.0, 1.0) * most(viewport, whole)
}

pub fn draw(painter: &impl Painter, palette: &Palette, bar: Rect, active: bool) {
    let paint = if active {
        palette.secondary
    } else {
        palette.disabled
    };
    let bar = Rect::new(
        bar.x + (WIDTH - THICKNESS) / 2.0,
        bar.y + 2.0,
        THICKNESS,
        bar.height - 4.0,
    );
    painter.rounded(bar, THICKNESS / 2.0, paint);
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: Rect = Rect::new(0.0, 100.0, 200.0, 300.0);

    #[test]
    fn the_bar_reaches_both_ends() {
        assert_eq!(bar(VIEWPORT, 300.0, 0.0), None, "semuanya terlihat");
        let most = most(VIEWPORT, 900.0);
        let top = bar(VIEWPORT, 900.0, 0.0).unwrap();
        let bottom = bar(VIEWPORT, 900.0, most).unwrap();
        assert_eq!((top.y, top.height), (100.0, 100.0));
        assert_eq!(bottom.y + bottom.height, 400.0);
        let long = bar(VIEWPORT, 90_000.0, 0.0).unwrap();
        assert_eq!(long.height, SHORTEST);
    }

    #[test]
    fn dragging_follows_the_middle_of_the_bar() {
        let at = |y| dragged(VIEWPORT, 900.0, y);
        assert_eq!([at(0.0), at(150.0), at(250.0)], [0.0, 0.0, 300.0]);
        assert_eq!([at(350.0), at(999.0)], [600.0, 600.0]);
    }
}
