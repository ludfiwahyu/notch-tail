//! View dan layer kosong tempat komponen lain dipasang.

use std::cell::Cell;
use std::ptr;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_foundation::NSPoint;
use objc2_quartz_core::CALayer;

use crate::utils::animation::fade;

/// Memasang `child` seluas `parent`.
pub fn fill(parent: &NSView, child: &NSView) {
    child.setFrame(parent.bounds());
    child.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    parent.addSubview(child);
}

/// View baru seluas `parent` yang berisi layer buatan sendiri, bukan layer milik AppKit.
pub fn host(parent: &NSView) -> Retained<CALayer> {
    let (view, root) = (NSView::new(parent.mtm()), CALayer::new());
    view.setLayer(Some(&root));
    view.setWantsLayer(true);
    fill(parent, &view);
    root
}

define_class!(
    /// View yang meneruskan klik di luar isinya ke view di belakangnya.
    // SAFETY: NSView boleh di-subclass, dan Overlay tidak mengimplementasikan Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Overlay;

    impl Overlay {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: signature `hitTest:` milik NSView.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            let own: &NSView = self;
            hit.filter(|hit| !ptr::eq(&**hit, own))
        }
    }
);

define_class!(
    /// View yang koordinatnya dimulai dari kiri atas, supaya isinya menempel di atas saat digulir.
    // SAFETY: NSView boleh di-subclass, dan Flipped tidak mengimplementasikan Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Flipped;

    impl Flipped {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

pub fn flipped(mtm: MainThreadMarker) -> Retained<NSView> {
    // SAFETY: signature init milik NSView.
    let view: Retained<Flipped> = unsafe { msg_send![Flipped::alloc(mtm), init] };
    Retained::into_super(view)
}

impl Overlay {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: signature init milik NSView.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// `fade` sudah selesai setelah ini.
const FADE_DELAY: Duration = Duration::from_millis(500);

/// View seluas `parent` yang muncul dan menghilang perlahan. Setelah hilang, isinya tidak menerima
/// klik lagi.
pub struct Fader {
    pub view: Retained<NSView>,
    shown: Cell<bool>,
    faded_at: Cell<Option<Instant>>,
}

impl Fader {
    pub fn new(parent: &NSView) -> Self {
        let view = Retained::into_super(Overlay::new(parent.mtm()));
        view.setWantsLayer(true);
        view.setAlphaValue(0.0);
        view.setHidden(true);
        fill(parent, &view);
        Self {
            view,
            shown: Cell::default(),
            faded_at: Cell::default(),
        }
    }

    /// Dipanggil tiap tick.
    pub fn show(&self, visible: bool, animated: bool, now: Instant) {
        if self.shown.replace(visible) == visible {
            if !visible && self.faded_at.get().is_some_and(|at| now >= at) {
                self.faded_at.take();
                self.view.setHidden(true);
            }
            return;
        }
        self.faded_at.set((!visible).then_some(now + FADE_DELAY));
        if visible {
            self.view.setHidden(false);
        }
        let alpha = if visible { 1.0 } else { 0.0 };
        match self.view.layer() {
            Some(layer) => fade(&layer, visible, animated, || self.view.setAlphaValue(alpha)),
            None => self.view.setAlphaValue(alpha),
        }
    }
}
