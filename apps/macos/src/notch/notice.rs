//! Keterangan sesaat di kiri dan kanan notch yang tertutup, misalnya saat pengisi daya dipasang.

use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSFont, NSImage};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use crate::notch::geometry::{InWindow, Size, notice_sides};
use crate::utils::animation::{change, fade};
use crate::utils::drawing::medium;
use crate::utils::drawing::{draw_text, image, text_size};
use notch_tail_core::utils::time::Brief;

const DURATION: Duration = Duration::from_secs(3);
const FONT_SIZE: f64 = 12.0;

pub struct NoticeView {
    left: Retained<CALayer>,
    right: Retained<CALayer>,
    sizes: Cell<[NSSize; 2]>,
    active: Brief,
}

impl NoticeView {
    pub fn new(parent: &CALayer) -> Self {
        let [left, right] = [(); 2].map(|()| {
            let layer = CALayer::new();
            layer.setOpacity(0.0);
            parent.addSublayer(&layer);
            layer
        });
        Self {
            left,
            right,
            sizes: Cell::default(),
            active: Brief::default(),
        }
    }

    pub fn show(&self, text: &str, right: &NSImage, now: Instant) {
        let font = NSFont::systemFontOfSize_weight(FONT_SIZE, medium());
        let left = image(text_size(text, &font), || {
            draw_text(text, &font, &NSColor::whiteColor(), NSPoint::ZERO);
        });
        self.sizes.set([left.size(), right.size()]);
        change(None, || {
            for (layer, image) in [(&self.left, &*left), (&self.right, right)] {
                // SAFETY: `contents` menerima NSImage.
                unsafe { layer.setContents(Some(image)) };
            }
        });
        self.active.start(DURATION, now);
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active.is_active(now)
    }

    /// Teks rata kiri di sisi kiri, gambar rata kanan di sisi kanan.
    pub fn arrange(&self, visible: bool, notch: Size, window: NSSize, animated: bool) {
        let [left, right] = notice_sides(notch).map(|side| side.in_window(window));
        let [text, picture] = self.sizes.get();
        let middle = left.origin.y + left.size.height / 2.0;
        change(None, || {
            for (layer, size, x) in [
                (&self.left, text, left.origin.x),
                (
                    &self.right,
                    picture,
                    right.origin.x + right.size.width - picture.width,
                ),
            ] {
                layer.setFrame(NSRect::new(
                    NSPoint::new(x, (middle - size.height / 2.0).round()),
                    size,
                ));
            }
        });
        for layer in [&self.left, &self.right] {
            fade(layer, visible, animated, || {
                layer.setOpacity(if visible { 1.0 } else { 0.0 });
            });
        }
    }
}
