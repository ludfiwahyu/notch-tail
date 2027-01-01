//! Kisi tempat sampul dan pemutar diubah ukurannya dengan menyeretnya. Isi dan hitungannya ada di
//! `settings/board.rs` di `core`.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSBezierPath, NSColor, NSControl, NSEvent, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::form::rgb;
use crate::notch::geometry::{Point, Rect, Sizes};
use crate::settings::board::{Board, Grip, Part, Shape};
use crate::utils::drawing::rounded_fill;
use notch_tail_core::utils::drawing::Paint;

pub struct PadState {
    sizes: Cell<Sizes>,
    grip: Cell<Option<Grip>>,
    /// Ukuran yang baru diseret, sampai diambil oleh `take`.
    dragged: Cell<Option<Sizes>>,
}

define_class!(
    /// View yang mengirim action-nya setiap kali ukurannya berubah karena diseret.
    // SAFETY: NSControl boleh di-subclass, dan Pad tidak mengimplementasikan Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PadState]
    pub struct Pad;

    impl Pad {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let active = self.ivars().grip.get().map(|grip| grip.part);
            self.draw(active);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if self.isEnabled() {
                let grip = self.board().grip_at(self.point(event));
                self.ivars().grip.set(grip);
                NSView::setNeedsDisplay(self, true);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let Some(grip) = self.ivars().grip.get() else {
                return;
            };
            let sizes = self.board().dragged(grip, self.point(event));
            self.ivars().dragged.set(Some(sizes));
            // SAFETY: targetnya punya action ini.
            unsafe { self.sendAction_to(self.action(), self.target().as_deref()) };
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.ivars().grip.take();
            NSView::setNeedsDisplay(self, true);
        }
    }
);

impl Pad {
    pub fn new(
        mtm: MainThreadMarker,
        sizes: Sizes,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PadState {
            sizes: Cell::new(sizes),
            grip: Cell::default(),
            dragged: Cell::default(),
        });
        // SAFETY: signature init milik NSView, dan `target` punya `action`.
        let this: Retained<Self> = unsafe {
            let this: Retained<Self> = msg_send![super(this), initWithFrame: NSRect::ZERO];
            this.setTarget(Some(target));
            this.setAction(Some(action));
            this
        };
        this.setRefusesFirstResponder(true);
        this.heightAnchor()
            .constraintEqualToConstant(Board::HEIGHT)
            .setActive(true);
        this
    }

    /// Menyamakan isinya dengan pengaturan.
    pub fn show(&self, sizes: Sizes) {
        if self.ivars().sizes.replace(sizes) != sizes {
            NSView::setNeedsDisplay(self, true);
        }
    }

    /// Ukuran yang baru diseret.
    pub fn take(&self) -> Option<Sizes> {
        self.ivars().dragged.take()
    }

    fn board(&self) -> Board {
        let NSSize { width, height } = self.bounds().size;
        let area = Rect::new(0.0, 0.0, width, height);
        Board::new(self.ivars().sizes.get(), area)
    }

    fn point(&self, event: &NSEvent) -> Point {
        let NSPoint { x, y } = self.convertPoint_fromView(event.locationInWindow(), None);
        Point::new(x, y)
    }

    fn draw(&self, active: Option<Part>) {
        let accent = Paint::from(rgb(&NSColor::controlAccentColor()));
        let strength = if self.isEnabled() { 1.0 } else { 0.4 };
        for shape in self.board().shapes(accent, active) {
            fill(shape, strength);
        }
    }
}

fn fill(shape: Shape, strength: f64) {
    let Shape {
        area,
        radius,
        paint,
        border,
    } = shape;
    let inset = border.unwrap_or_default() / 2.0;
    let area = NSRect::new(
        NSPoint::new(area.x + inset, area.y + inset),
        NSSize::new(area.width - 2.0 * inset, area.height - 2.0 * inset),
    );
    let [red, green, blue] = paint.color;
    let alpha = paint.alpha * strength;
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha);
    let Some(width) = border else {
        rounded_fill(area, radius, &color);
        return;
    };
    color.setStroke();
    let radius = radius - inset;
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, radius, radius);
    path.setLineWidth(width);
    path.stroke();
}
