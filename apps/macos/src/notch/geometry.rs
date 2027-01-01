//! Ukuran dan letak dari `core`, serta perubahannya ke tipe AppKit dan Core Graphics.
//!
//! Di `core`, titik asalnya di tengah tepi atas notch atau layar, dan y bertambah ke bawah. Di
//! AppKit, titik asalnya di kiri bawah dan y bertambah ke atas.
//!
//! Semua isi notch berada di satu view, panggungnya, yang bergeser bersama notch di dalam jendelanya.

pub use notch_tail_core::notch::geometry::*;

use std::ptr;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize};

pub trait InWindow {
    /// Letaknya di jendela atau panggung seukuran `window`, yang tengah tepi atasnya adalah titik
    /// asal di `core`.
    fn in_window(self, window: NSSize) -> NSRect;
}

impl InWindow for Rect {
    fn in_window(self, window: NSSize) -> NSRect {
        NSRect::new(
            NSPoint::new(
                window.width / 2.0 + self.x,
                window.height - self.y - self.height,
            ),
            NSSize::new(self.width, self.height),
        )
    }
}

/// Bentuk notch di jendela seukuran `window`.
pub fn path(layout: Layout, window: NSSize) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let shape = Some(&*path);
    let at = |point: Point| (window.width / 2.0 + point.x, window.height - point.y);
    for segment in layout.outline() {
        // SAFETY: transform kosong diperbolehkan.
        unsafe {
            match segment {
                Segment::Move(to) => {
                    let (x, y) = at(to);
                    CGMutablePath::move_to_point(shape, ptr::null(), x, y);
                }
                Segment::Line(to) => {
                    let (x, y) = at(to);
                    CGMutablePath::add_line_to_point(shape, ptr::null(), x, y);
                }
                Segment::Curve { control, to } => {
                    let ((cx, cy), (x, y)) = (at(control), at(to));
                    CGMutablePath::add_quad_curve_to_point(shape, ptr::null(), cx, cy, x, y);
                }
            }
        }
    }
    path
}

/// Jendela yang memuat `area`, yang dihitung dari tengah tepi atas `screen`. Letaknya dibulatkan,
/// supaya AppKit tidak menggesernya.
pub fn window_frame(screen: NSRect, area: Rect) -> NSRect {
    let top = top_center(screen);
    let (left, right) = (top.x + area.x, top.x + area.x + area.width);
    let (low, high) = (top.y - area.y - area.height, top.y - area.y);
    let origin = NSPoint::new(left.floor(), low.floor());
    NSRect::new(
        origin,
        NSSize::new(right.ceil() - origin.x, high.ceil() - origin.y),
    )
}

/// Letak panggung seluas `stage` di `window`, selama notch-nya di `at` menurut `Layout::at`.
pub fn stage_origin(screen: NSRect, window: NSRect, stage: NSSize, at: Point) -> NSPoint {
    let top = top_center(screen);
    NSPoint::new(
        top.x + at.x - stage.width / 2.0 - window.origin.x,
        top.y - at.y - stage.height - window.origin.y,
    )
}

/// Titik di layar, dihitung dari tengah tepi atasnya.
pub fn from_screen(point: NSPoint, screen: NSRect) -> Point {
    let top = top_center(screen);
    Point::new(point.x - top.x, top.y - point.y)
}

fn top_center(NSRect { origin, size }: NSRect) -> NSPoint {
    NSPoint::new(origin.x + size.width / 2.0, origin.y + size.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn window_hangs_from_the_top_of_any_screen() {
        // Monitor di kiri layar utama.
        let screen = NSRect::new(NSPoint::new(-1920.0, 200.0), NSSize::new(1920.0, 1080.0));
        let notch = Size::new(185.0, 32.0);
        let usual = Settings::default().spot();
        let size = Size::new(1920.0, 1080.0);
        let free = Rect::new(-960.0, 25.0, 1920.0, 1055.0);
        let spot = Spot::new(size, free, notch, usual, 1.0);
        let frame = window_frame(screen, spot.window(largest_size(notch, 120.0)));
        assert_eq!(
            frame.origin.y + frame.size.height,
            1280.0,
            "menempel di atas"
        );
        assert_eq!(frame.origin.x + frame.size.width / 2.0, -960.0, "di tengah");

        let columns = Columns::new(notch, Sizes::LARGEST, false, false);
        let layout = Layout::open(notch, Body::Player { playing: true }, columns, 120.0);
        let art = layout.art.in_window(frame.size);
        assert_eq!(
            art.origin.y + art.size.height,
            frame.size.height - layout.art.y
        );
        let top_center = from_screen(NSPoint::new(-960.0, 1280.0), screen);
        assert_eq!(top_center, Point::ZERO);
        let below = from_screen(NSPoint::new(-950.0, 1270.0), screen);
        assert_eq!(below, Point::new(10.0, 10.0));
        // Panggungnya sama dengan jendelanya.
        let Size { width, height } = window_size(notch, 120.0);
        assert_eq!(frame.size, NSSize::new(width, height));
        let origin = stage_origin(screen, frame, frame.size, Point::ZERO);
        assert_eq!(origin, NSPoint::ZERO);
    }

    #[test]
    fn the_stage_follows_a_moved_notch_inside_its_window() {
        let screen = NSRect::new(NSPoint::new(-1920.0, 200.0), NSSize::new(1920.0, 1080.0));
        let (size, notch) = (Size::new(1920.0, 1080.0), Size::new(185.0, 32.0));
        let free = Rect::new(-960.0, 25.0, 1920.0, 1055.0);
        let spot = Spot::new(size, free, notch, (100.0, 100.0), 2.0);
        let frame = window_frame(screen, spot.window(largest_size(notch, 120.0)));
        let Size { width, height } = window_size(notch, 120.0);
        let stage = NSSize::new(width, height);
        let closed = spot.settle(Layout::closed(notch, Sides::Empty, Below::Nothing));
        let origin = stage_origin(screen, frame, stage, closed.at);
        // Titik yang sama di layar, lewat panggungnya dan langsung dari `core`.
        let middle = Rect::new(0.0, 10.0, 0.0, 0.0).in_window(stage).origin;
        let on_screen = NSPoint::new(
            frame.origin.x + origin.x + middle.x,
            frame.origin.y + origin.y + middle.y,
        );
        let expected = closed.at + Point::new(0.0, 10.0);
        assert_eq!(from_screen(on_screen, screen), expected);
        assert!(closed.at.x > 800.0 && closed.at.y > 1000.0);
    }
}
