//! Slider untuk posisi lagu, volume, dan HUD.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySliderRole, NSColor, NSControl, NSEvent, NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CAGradientLayer, CALayer};

use crate::utils::animation::{RESIZING, animate, change};
use crate::utils::drawing::rounded;

const TRACK_HEIGHT: f64 = 5.0;
const DRAGGED_TRACK_HEIGHT: f64 = 9.0;
const GLOW_RADIUS: f64 = 6.0;
/// Volume dikirim paling sering sekian selama slidernya digeser.
const LIVE_INTERVAL: Duration = Duration::from_millis(100);

/// Warna slider, serta apakah bergradasi dan bercahaya.
type Paint = (Retained<NSColor>, bool, bool);

pub struct ScrubberState {
    /// Cahaya di belakang bagian yang terisi.
    glow: Retained<CALayer>,
    track: Retained<CALayer>,
    fill: Retained<CAGradientLayer>,
    paint: RefCell<Option<Paint>>,
    /// Milidetik untuk posisi lagu, persen untuk volume.
    value: Cell<i64>,
    max: Cell<i64>,
    /// Pergeseran lewat VoiceOver.
    step: i64,
    /// Mengirim action selama digeser, bukan hanya di akhir.
    live: bool,
    sent_at: Cell<Option<Instant>>,
    dragging: Cell<bool>,
}

define_class!(
    /// Slider posisi lagu atau volume. Mengirim action saat pengguna selesai menggesernya.
    // SAFETY: NSControl boleh di-subclass, dan Scrubber tidak mengimplementasikan Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ScrubberState]
    pub struct Scrubber;

    impl Scrubber {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if self.isEnabled() {
                self.set_dragging(true);
                self.follow(event);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if !self.is_dragging() {
                return;
            }
            self.follow(event);
            let state = self.ivars();
            let sent = state.sent_at.get();
            if state.live && sent.is_none_or(|sent| sent.elapsed() >= LIVE_INTERVAL) {
                state.sent_at.set(Some(Instant::now()));
                self.send();
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if !self.is_dragging() {
                return;
            }
            self.follow(event);
            self.set_dragging(false);
            self.send();
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn increment(&self) -> bool {
            self.step(self.ivars().step)
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn decrement(&self) -> bool {
            self.step(-self.ivars().step)
        }
    }
);

impl Scrubber {
    pub fn new(parent: &NSView, action: Sel, step: i64, live: bool) -> Retained<Self> {
        let (root, track, fill) = (CALayer::new(), CALayer::new(), CAGradientLayer::new());
        let glow = CALayer::new();
        glow.setShadowRadius(GLOW_RADIUS);
        glow.setShadowOffset(NSSize::ZERO);
        root.addSublayer(&glow);
        fill.setStartPoint(NSPoint::ZERO);
        fill.setEndPoint(NSPoint::new(1.0, 0.0));
        track.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.6, 0.35).CGColor()));
        track.setCornerRadius(TRACK_HEIGHT / 2.0);
        track.setMasksToBounds(true);
        track.addSublayer(&fill);
        root.addSublayer(&track);

        let this = Self::alloc(parent.mtm()).set_ivars(ScrubberState {
            glow,
            track,
            fill,
            paint: RefCell::default(),
            value: Cell::default(),
            max: Cell::default(),
            step,
            live,
            sent_at: Cell::default(),
            dragging: Cell::default(),
        });
        // SAFETY: signature init milik NSView, dan delegate aplikasi punya `action`.
        let this: Retained<Self> = unsafe {
            let this: Retained<Self> = msg_send![super(this), initWithFrame: NSRect::ZERO];
            this.setAction(Some(action));
            this.setAccessibilityRole(Some(NSAccessibilitySliderRole));
            this
        };
        this.setAccessibilityElement(true);
        this.setRefusesFirstResponder(true);
        this.setLayer(Some(&root));
        this.setWantsLayer(true);
        this.set_style(&NSColor::whiteColor(), false, false);
        parent.addSubview(&this);
        this
    }

    /// Boleh dipanggil tiap tick.
    pub fn set_style(&self, color: &NSColor, gradient: bool, glow: bool) {
        let state = self.ivars();
        let paint = Some((color.retain(), gradient, glow));
        if *state.paint.borrow() == paint {
            return;
        }
        state.paint.replace(paint);
        change(None, || {
            let end = color.CGColor();
            let start = if gradient {
                color.colorWithAlphaComponent(0.2).CGColor()
            } else {
                end.clone()
            };
            let colors: [&AnyObject; 2] = [(*start).as_ref(), (*end).as_ref()];
            // SAFETY: gradasi menerima CGColor.
            unsafe { state.fill.setColors(Some(&NSArray::from_slice(&colors))) };
            state.glow.setShadowColor(Some(&end));
            state.glow.setShadowOpacity(if glow { 0.8 } else { 0.0 });
        });
    }

    /// Nilai yang ditunjuk slider.
    pub fn value(&self) -> i64 {
        self.ivars().value.get()
    }

    pub fn is_dragging(&self) -> bool {
        self.ivars().dragging.get()
    }

    pub fn show(&self, value: i64, max: i64) {
        let state = self.ivars();
        if !state.dragging.get() {
            state.max.set(max);
            state.value.set(value.clamp(0, max.max(0)));
            self.draw();
        }
    }

    pub fn place(&self, frame: NSRect) {
        self.setFrame(frame);
        self.resize_track();
        self.draw();
    }

    fn follow(&self, event: &NSEvent) {
        let state = self.ivars();
        let x = self.convertPoint_fromView(event.locationInWindow(), None).x;
        let fraction = (x / self.bounds().size.width).clamp(0.0, 1.0);
        let value = fraction * state.max.get() as f64;
        state.value.set(value as i64);
        self.draw();
    }

    fn step(&self, change: i64) -> bool {
        if !self.isEnabled() {
            return false;
        }
        let state = self.ivars();
        let value = state.value.get() + change;
        state.value.set(value.clamp(0, state.max.get().max(0)));
        self.draw();
        self.send();
        true
    }

    fn send(&self) {
        // SAFETY: tanpa target, action sampai ke delegate aplikasi.
        unsafe { self.sendAction_to(self.action(), None) };
    }

    fn set_dragging(&self, dragging: bool) {
        self.ivars().dragging.set(dragging);
        self.resize_track();
    }

    fn resize_track(&self) {
        let state = self.ivars();
        let height = if state.dragging.get() {
            DRAGGED_TRACK_HEIGHT
        } else {
            TRACK_HEIGHT
        };
        let size = self.bounds().size;
        animate(
            &state.track,
            &["bounds", "cornerRadius"],
            Some(RESIZING),
            || {
                let track = NSSize::new(size.width, height);
                state.track.setBounds(NSRect::new(NSPoint::ZERO, track));
                state.track.setCornerRadius(height / 2.0);
                let center = NSPoint::new(size.width / 2.0, size.height / 2.0);
                state.track.setPosition(center);
            },
        );
    }

    fn draw(&self) {
        let state = self.ivars();
        let max = state.max.get().max(1) as f64;
        let width = self.bounds().size.width * state.value.get() as f64 / max;
        // Setengah poin adalah satu piksel di layar Retina; perubahan yang lebih kecil tidak
        // terlihat.
        let width = (width * 2.0).round() / 2.0;
        if state.fill.frame().size.width != width {
            let size = NSSize::new(width, DRAGGED_TRACK_HEIGHT);
            change(None, || {
                state.fill.setFrame(NSRect::new(NSPoint::ZERO, size));
                let y = (self.bounds().size.height - TRACK_HEIGHT) / 2.0;
                let filled = NSRect::new(NSPoint::new(0.0, y), NSSize::new(width, TRACK_HEIGHT));
                state
                    .glow
                    .setShadowPath(Some(&rounded(filled, TRACK_HEIGHT / 2.0)));
            });
        }
    }
}
