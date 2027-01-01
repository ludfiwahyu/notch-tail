//! View notch yang menerima klik, seretan, gulir, dan file yang dibawa.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSControl, NSDragOperation, NSDraggingInfo, NSEvent, NSEventPhase, NSMenu,
    NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect};

use crate::features::shelf::view::{Shelf, Target, accepted_types};
use notch_tail_core::components::press::Press;
use notch_tail_core::notch::geometry::Point;
use notch_tail_core::notch::gesture::Swipe;

/// Satu langkah roda mouse kira-kira sejauh ini di trackpad.
const WHEEL_STEP: f64 = 8.0;

define_class!(
    // SAFETY: NSView boleh di-subclass, dan NotchView tidak mengimplementasikan Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewState]
    pub struct NotchView;

    impl NotchView {
        // Hanya tombol, slider, dan daftar yang bisa digulir yang menerima event sendiri.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: signature `hitTest:` milik NSView.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|hit| {
                if hit.downcast_ref::<NSControl>().is_some() || hit.enclosingScrollView().is_some() {
                    hit
                } else {
                    Retained::into_super(self.retain())
                }
            })
        }

        // Aplikasi ini tidak pernah aktif, jadi klik pertama harus langsung diterima.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let (state, point) = (self.ivars(), event.locationInWindow());
            state.press.begin(Point::new(point.x, point.y));
            let on_lyrics = state.lyrics.get().iter().any(|rect| contains(*rect, point));
            state.moves_lyrics.set(on_lyrics);
        }

        // Lirik bisa diseret keluar dari notch.
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let state = self.ivars();
            let NSPoint { x, y } = event.locationInWindow();
            if state.press.follow(Point::new(x, y)) && state.moves_lyrics.get() {
                self.send(sel!(dragLyrics:));
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            let state = self.ivars();
            if !state.press.end() {
                state.clicked.set(true);
            } else if state.moves_lyrics.take() {
                self.send(sel!(dropLyrics:));
            }
        }

        // Tombol pemutar tidak memakai gulir, jadi gulir di atasnya juga sampai ke sini.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let state = self.ivars();
            let mut swipe = state.swipe.get();
            if event.phase() == NSEventPhase::Ended || event.momentumPhase() == NSEventPhase::Ended {
                swipe.end();
            } else {
                let step = if event.hasPreciseScrollingDeltas() {
                    1.0
                } else {
                    WHEEL_STEP
                };
                let change = (event.scrollingDeltaX() * step, event.scrollingDeltaY() * step);
                swipe.scroll(change, Instant::now());
            }
            state.swipe.set(swipe);
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.ivars().menu.borrow().clone()
        }

        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.follow_drag(info)
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.follow_drag(info)
        }

        #[unsafe(method(draggingExited:))]
        fn dragging_exited(&self, _info: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            self.ivars().target.take();
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            self.follow_drag(info);
            let state = self.ivars();
            match (state.target.take(), state.shelf.get()) {
                (Some(target), Some(shelf)) => shelf.drop_on(target, &info.draggingPasteboard()),
                _ => false,
            }
        }
    }
);

#[derive(Default)]
pub struct ViewState {
    /// Notch baru saja diklik.
    pub clicked: Cell<bool>,
    pub swipe: Cell<Swipe>,
    press: Press,
    /// Tempat lirik yang bisa diseret, dalam koordinat jendela.
    pub lyrics: Cell<[NSRect; 2]>,
    /// Tekanan mouse yang sekarang dimulai di atas lirik.
    moves_lyrics: Cell<bool>,
    /// Menu klik kanan.
    pub menu: RefCell<Option<Retained<NSMenu>>>,
    pub shelf: OnceCell<Rc<Shelf>>,
    /// Kotak AirDrop, dalam koordinat jendela.
    pub share: Cell<NSRect>,
    /// Tempat isi yang sedang dibawa akan jatuh.
    pub target: Cell<Option<Target>>,
}

impl NotchView {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(ViewState::default());
        // SAFETY: signature init milik NSView.
        let view: Retained<Self> = unsafe { msg_send![super(view), init] };
        view.setWantsLayer(true);
        view.registerForDraggedTypes(&NSArray::from_slice(&accepted_types()));
        view
    }

    /// Tombol mouse sedang ditekan di notch ini.
    pub fn is_pressed(&self) -> bool {
        self.ivars().press.is_held()
    }

    fn send(&self, action: Sel) {
        // SAFETY: tanpa target, action sampai ke delegate aplikasi, yang menerima pengirim apa pun.
        unsafe {
            NSApplication::sharedApplication(self.mtm()).sendAction_to_from(
                action,
                None,
                Some(self),
            )
        };
    }

    fn follow_drag(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        let state = self.ivars();
        // Item dari rak ini sendiri tidak perlu dititipkan lagi, tetapi boleh lewat AirDrop.
        let own = info.draggingSource().is_some();
        let over = contains(state.share.get(), info.draggingLocation());
        let target = match (over, own) {
            (true, _) => Some(Target::Share),
            (false, false) => Some(Target::Shelf),
            (false, true) => None,
        };
        state.target.set(target);
        if target.is_some() {
            NSDragOperation::Copy
        } else {
            NSDragOperation::None
        }
    }
}

fn contains(NSRect { origin, size }: NSRect, NSPoint { x, y }: NSPoint) -> bool {
    (origin.x..origin.x + size.width).contains(&x)
        && (origin.y..origin.y + size.height).contains(&y)
}
