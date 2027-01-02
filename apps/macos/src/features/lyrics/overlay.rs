//! Lirik yang dilepas dari notch dan melayang di atas aplikasi lain.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSColor, NSEvent, NSMenu, NSPanel, NSScreen, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use crate::components::container::{Fader, host};
use crate::components::panel::{Order, floating_panel, hide_in_recordings};
use crate::features::lyrics;
use crate::features::lyrics::view::LyricView;
use crate::notch::displays;
use crate::settings::Settings;
use crate::utils::animation::{RESIZING, animate, change, reduce_motion};
use notch_tail_core::components::press::Press;
use notch_tail_core::features::lyrics::overlay::{
    CORNER_RADIUS, Floating, Moment, PADDING, RETURNING_OPACITY, SHADOW, Screen, WIDEST, style,
};
use notch_tail_core::features::music::sync::State;
use notch_tail_core::notch::geometry::{Point, Rect, Size};

/// Tepat di bawah jendela notch.
const LEVEL: isize = 2;
define_class!(
    // SAFETY: NSView boleh di-subclass, dan OverlayView tidak mengimplementasikan Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewState]
    struct OverlayView;

    impl OverlayView {
        // Aplikasi ini tidak pernah aktif, jadi klik pertama harus langsung diterima.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.ivars().press.begin(flipped(NSEvent::mouseLocation()));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            let mouse = flipped(NSEvent::mouseLocation());
            if self.ivars().press.follow(mouse) {
                self.send(sel!(dragLyrics:));
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if self.ivars().press.end() {
                self.send(sel!(dropLyrics:));
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.ivars().menu.borrow().clone()
        }
    }
);

#[derive(Default)]
struct ViewState {
    press: Press,
    menu: RefCell<Option<Retained<NSMenu>>>,
}

impl OverlayView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(ViewState::default());
        // SAFETY: signature init milik NSView.
        let view: Retained<Self> = unsafe { msg_send![super(view), init] };
        view.setWantsLayer(true);
        view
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
}

pub struct Overlay {
    panel: Retained<NSPanel>,
    order: Order,
    /// Kursor berada di atas jendela aplikasi ini yang ada di depan liriknya.
    yields: Cell<bool>,
    view: Retained<OverlayView>,
    fader: Fader,
    backdrop: Retained<CALayer>,
    lyrics: LyricView,
    floating: RefCell<Floating>,
}

impl Overlay {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = floating_panel(mtm, LEVEL);
        let view = OverlayView::new(mtm);
        panel.setContentView(Some(&view));
        let fader = Fader::new(&view);
        let root = host(&fader.view);
        let backdrop = CALayer::new();
        backdrop.setCornerRadius(CORNER_RADIUS);
        backdrop.setAnchorPoint(NSPoint::new(0.5, 1.0));
        backdrop.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
        root.addSublayer(&backdrop);
        let words = CALayer::new();
        words.setShadowColor(Some(&NSColor::blackColor().CGColor()));
        words.setShadowOffset(NSSize::ZERO);
        words.setShadowRadius(SHADOW.0);
        words.setShadowOpacity(SHADOW.1 as f32);
        root.addSublayer(&words);
        Self {
            lyrics: LyricView::new(&words),
            panel,
            order: Order::above_menu_bar(LEVEL),
            yields: Cell::default(),
            view,
            fader,
            backdrop,
            floating: RefCell::default(),
        }
    }

    /// Mengikuti pengaturan yang tidak diperiksa tiap tick.
    pub fn configure(&self, settings: &Settings) {
        hide_in_recordings(&self.panel, settings.hide_in_recordings);
        let menu = lyrics::menu(self.panel.mtm(), settings);
        self.view.ivars().menu.replace(Some(menu));
        let color = NSColor::colorWithWhite_alpha(0.0, settings.overlay_backdrop / 100.0);
        change(None, || {
            self.backdrop.setBackgroundColor(Some(&color.CGColor()));
        });
    }

    /// Mengalah pada jendela aplikasi ini yang sedang terlihat, kecuali selama liriknya diseret.
    pub fn make_way(&self, window: Option<&NSWindow>, now: Instant) {
        let held = self.floating.borrow().is_dragged() || self.view.ivars().press.is_held();
        let yields = self
            .order
            .make_way(&self.panel, window.filter(|_| !held), now);
        self.yields.set(yields);
    }

    /// Pengaturannya baru saja diubah, dan hasilnya terlihat di liriknya.
    pub fn show_change(&self, now: Instant) {
        self.order.show_change(now);
    }

    /// Dipanggil tiap tick. Isi `looks` menampilkannya walaupun tidak ada lagu, dan menyembunyikannya di
    /// layar penuh. `reachable` berarti bisa diklik dan digeser.
    pub fn update(&self, state: &State, settings: &Settings, looks: (bool, bool), reachable: bool) {
        let (now, still) = (Instant::now(), reduce_motion());
        let mut floating = self.floating.borrow_mut();
        let moment = floating.follow(state, settings, looks, still, now);
        let Moment {
            content, visible, ..
        } = &moment;
        if moment.new_song {
            self.lyrics.forget_width();
        }
        let near = |point| nearest(self.panel.mtm(), point);
        if *visible {
            if !self.panel.isVisible() {
                self.order.show(&self.panel);
            }
            if self.fader.view.isHidden() {
                self.lyrics.skip_roll();
            }
            let screen = near(floating.top());
            let style = style(settings, screen, still, self.panel.backingScaleFactor());
            self.lyrics.show(&style, content, moment.progress);
            let height = style.height(content.pinyin, content.meaning);
            if floating.fit(self.lyrics.widest(), height, screen) {
                self.follow_top(&floating);
                self.resize(floating.size(), !still && !self.fader.view.isHidden());
            }
            let position = settings.overlay_position;
            let position = position.map(|[x, y]| flipped(NSPoint::new(x, y)));
            floating.settle(position, near);
            self.follow_top(&floating);
        }
        self.fader.show(*visible, !still, now);
        if !visible && self.fader.view.isHidden() && self.panel.isVisible() {
            self.panel.orderOut(None);
        }
        let mouse = flipped(NSEvent::mouseLocation());
        // Klik tembus ke aplikasi di belakangnya, kecuali diminta atau selama diseret dari notch.
        let reachable = reachable && !self.yields.get();
        let covers = reachable && *visible && floating.frame(1.0).contains(mouse);
        let clickable = covers || floating.is_dragged();
        self.panel.setIgnoresMouseEvents(!clickable);
    }

    /// UUID layar tempatnya berada.
    pub fn display(&self) -> Option<String> {
        displays::at(self.panel.mtm(), unflipped(self.floating.borrow().top()))
    }

    /// Diseret oleh kursor di titik itu. `returning` berarti kembali ke notch bila dilepas di sana.
    pub fn drag(&self, mouse: NSPoint, returning: bool) {
        let mouse = flipped(mouse);
        let screen = nearest(self.panel.mtm(), mouse);
        let mut floating = self.floating.borrow_mut();
        floating.drag(mouse, self.panel.isVisible(), screen);
        self.follow_top(&floating);
        let alpha = if returning { RETURNING_OPACITY } else { 1.0 };
        self.panel.setAlphaValue(alpha);
    }

    /// Selesai diseret. Mengembalikan letaknya yang seluruhnya terlihat di layar.
    pub fn drop(&self) -> NSPoint {
        self.panel.setAlphaValue(1.0);
        let mut floating = self.floating.borrow_mut();
        let top = floating.drop(|point| nearest(self.panel.mtm(), point));
        self.follow_top(&floating);
        unflipped(top)
    }

    /// Memindahkan jendelanya. Lebarnya selalu cukup untuk teks yang paling lebar.
    fn follow_top(&self, floating: &Floating) {
        let top = unflipped(floating.top());
        let height = floating.size().height;
        let origin = NSPoint::new((top.x - WIDEST / 2.0).round(), (top.y - height).round());
        let frame = NSRect::new(origin, NSSize::new(WIDEST, height));
        if self.panel.frame() != frame {
            self.panel.setFrame_display(frame, true);
        }
    }

    /// Menyesuaikan latar dan tempat teksnya.
    fn resize(&self, Size { width, height }: Size, animated: bool) {
        let spring = animated.then_some(RESIZING);
        let middle = WIDEST / 2.0;
        animate(&self.backdrop, &["position", "bounds"], spring, || {
            self.backdrop.setPosition(NSPoint::new(middle, height));
            let size = NSSize::new(width, height);
            self.backdrop.setBounds(NSRect::new(NSPoint::ZERO, size));
        });
        let text = NSSize::new(width - 2.0 * PADDING.width, height - 2.0 * PADDING.height);
        let origin = NSPoint::new(middle - text.width / 2.0, PADDING.height);
        self.lyrics.place(NSRect::new(origin, text), spring);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.panel.orderOut(None);
    }
}

/// Titik di AppKit, yang y-nya bertambah ke atas, menjadi titik di `core`.
fn flipped(NSPoint { x, y }: NSPoint) -> Point {
    Point::new(x, -y)
}

fn unflipped(Point { x, y }: Point) -> NSPoint {
    NSPoint::new(x, -y)
}

/// Bagian yang tidak tertutup menu bar dan Dock, di layar yang paling dekat dengan titik itu.
fn nearest(mtm: MainThreadMarker, point: Point) -> Screen {
    let screens = NSScreen::screens(mtm);
    let areas = screens.iter().map(|screen| {
        let NSRect { origin, size } = screen.visibleFrame();
        Rect::new(origin.x, -origin.y - size.height, size.width, size.height)
    });
    Screen {
        area: closest(areas, point),
        scale: 1.0,
    }
}

fn closest(areas: impl Iterator<Item = Rect>, Point { x, y }: Point) -> Rect {
    let distance = |area: &Rect| {
        let across = x - x.clamp(area.x, area.x + area.width);
        let down = y - y.clamp(area.y, area.y + area.height);
        across.hypot(down)
    };
    areas
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_screen_nearest_to_a_point() {
        let laptop = Rect::new(0.0, -945.0, 1512.0, 865.0);
        let monitor = Rect::new(-1920.0, -1055.0, 1920.0, 1055.0);
        let at = |x, y| closest([laptop, monitor].into_iter(), Point::new(x, y));
        assert_eq!(at(700.0, -500.0), laptop);
        assert_eq!(at(-900.0, -500.0), monitor);
        assert_eq!(at(5_000.0, 100.0), laptop, "di luar semua layar");
    }

    #[test]
    fn flipping_twice_gives_the_same_point() {
        let point = NSPoint::new(12.0, 34.0);
        assert_eq!(unflipped(flipped(point)), point);
    }
}
