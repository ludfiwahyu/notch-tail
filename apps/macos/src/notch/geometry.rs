//! Ukuran dan letak dari `core`, serta perubahannya ke tipe AppKit dan Core Graphics.
//!
//! Di `core`, titik asalnya di tengah tepi atas layar dan y bertambah ke bawah. Di AppKit, titik
//! asalnya di kiri bawah dan y bertambah ke atas.

pub use notch_tail_core::notch::geometry::*;

use std::ptr;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSPoint, NSRect, NSSize};

pub trait InWindow {
    /// Letaknya di jendela seukuran `window`.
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

/// Jendela di tengah atas `screen`.
pub fn window_frame(screen: NSRect, notch: Size, lyrics: f64) -> NSRect {
    let Size { width, height } = window_size(notch, lyrics);
    let origin = NSPoint::new(
        screen.origin.x + (screen.size.width - width) / 2.0,
        screen.origin.y + screen.size.height - height,
    );
    NSRect::new(origin, NSSize::new(width, height))
}

/// Titik di layar dalam koordinat `core`.
pub fn from_screen(point: NSPoint, screen: NSRect) -> Point {
    Point::new(
        point.x - screen.origin.x - screen.size.width / 2.0,
        screen.origin.y + screen.size.height - point.y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_hangs_from_the_top_of_any_screen() {
        // Monitor di kiri layar utama.
        let screen = NSRect::new(NSPoint::new(-1920.0, 200.0), NSSize::new(1920.0, 1080.0));
        let notch = Size::new(185.0, 32.0);
        let frame = window_frame(screen, notch, 120.0);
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
    }
}
