//! Lirik yang dilepas dari notch dan melayang di atas aplikasi lain.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSColor, NSEvent, NSMenu, NSPanel, NSScreen, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use crate::components::container::{Fader, host};
use crate::components::panel::{floating_panel, hide_in_recordings};
use crate::components::press::Press;
use crate::features::lyrics;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::view::LyricView;
use crate::notch::displays;
use crate::settings::Settings;
use crate::utils::animation::{RESIZING, animate, change, reduce_motion};
use notch_tail_core::features::music::sync::State;
use notch_tail_core::utils::time::Linger;

/// Tepat di bawah jendela notch.
const LEVEL: isize = 2;
/// Jarak teks dari tepi latarnya.
const PADDING: NSSize = NSSize::new(22.0, 12.0);
const CORNER_RADIUS: f64 = 16.0;
/// Lebar teks paling sedikit dan paling banyak.
const WIDTHS: (f64, f64) = (160.0, 860.0);
/// Jarak dari tepi layar.
const MARGIN: f64 = 12.0;
/// Jarak dari menu bar sebelum pertama kali dipindahkan. Di sana tidak menutupi jendela pengaturan,
/// yang terbuka di bawah notch.
const FIRST_TOP: f64 = 60.0;
/// Bayangan teks, supaya tetap terbaca tanpa latar.
const SHADOW: (f64, f32) = (3.0, 0.8);
/// Kepekatannya selama akan kembali ke notch bila dilepas.
const RETURNING_ALPHA: f64 = 0.45;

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
            self.ivars().press.begin(NSEvent::mouseLocation());
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            if self.ivars().press.follow(NSEvent::mouseLocation()) {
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
    view: Retained<OverlayView>,
    fader: Fader,
    backdrop: Retained<CALayer>,
    lyrics: LyricView,
    /// Ukuran latarnya.
    size: Cell<NSSize>,
    /// Titik tengah atas latarnya di layar.
    top: Cell<NSPoint>,
    /// Jarak kursor dari titik itu selama diseret.
    grab: Cell<Option<NSPoint>>,
    playing: Linger,
    singing: Linger,
    song: RefCell<String>,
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
        words.setShadowOpacity(SHADOW.1);
        root.addSublayer(&words);
        Self {
            lyrics: LyricView::new(&words),
            panel,
            view,
            fader,
            backdrop,
            size: Cell::default(),
            top: Cell::default(),
            grab: Cell::default(),
            playing: Linger::default(),
            singing: Linger::default(),
            song: RefCell::default(),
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

    /// Dipanggil tiap tick. `preview` menampilkannya walaupun tidak ada lagu, dan `hidden`
    /// menyembunyikannya di layar penuh.
    pub fn update(&self, state: &State, settings: &Settings, preview: bool, hidden: bool) {
        let (now, still) = (Instant::now(), reduce_motion());
        let song = state.playback();
        let id = song.map_or("", |song| &song.track.id);
        if *self.song.borrow() != id {
            self.song.replace(id.to_string());
            self.lyrics.forget_width();
        }
        let playing = song.is_some_and(|song| song.playing);
        let delay = Duration::from_secs_f64(settings.pause_delay);
        let playing = self.playing.update(playing, delay, now);
        let next_lines = settings.next_lines;
        let (mut content, progress) = lyrics::now(state, settings, next_lines, still);
        if preview && content.lines.is_empty() {
            content = lyrics::sample(settings, next_lines);
        }
        let singing = !content.lines.is_empty();
        let singing = self.singing.update(singing, lyrics::GAP_DELAY, now);
        let dragging = self.grab.get().is_some();
        let wanted = dragging || preview || (playing && singing && !hidden);
        let visible = settings.overlay && wanted;

        if visible {
            if !self.panel.isVisible() {
                self.panel.orderFrontRegardless();
            }
            if self.fader.view.isHidden() {
                self.lyrics.skip_roll();
            }
            let screen = nearest(self.panel.mtm(), self.top.get());
            let room = screen.size.width - 2.0 * (PADDING.width + MARGIN);
            let width = room.min(WIDTHS.1);
            let pixels = self.panel.backingScaleFactor();
            let size = settings.overlay_font_size;
            let style = Style::new(settings, size, width, next_lines, still, pixels);
            self.lyrics.show(&style, &content, progress);
            let text = NSSize::new(
                ((self.lyrics.widest() / 2.0).ceil() * 2.0).clamp(WIDTHS.0.min(width), width),
                style.height(content.pinyin, content.meaning),
            );
            self.resize(text, !still && !self.fader.view.isHidden());
            if !dragging {
                let top = settings.overlay_position.map(|[x, y]| NSPoint::new(x, y));
                self.move_to(top.unwrap_or_else(|| first_position(screen)));
            }
        }
        self.fader.show(visible, !still, now);
        if !visible && self.fader.view.isHidden() && self.panel.isVisible() {
            self.panel.orderOut(None);
        }
        let covers = visible && contains(self.frame(), NSEvent::mouseLocation());
        self.panel.setIgnoresMouseEvents(!(covers || dragging));
    }

    /// UUID layar tempatnya berada.
    pub fn display(&self) -> Option<String> {
        displays::at(self.panel.mtm(), self.top.get())
    }

    /// Diseret oleh kursor di titik itu. `returning` berarti kembali ke notch bila dilepas di sana.
    pub fn drag(&self, mouse: NSPoint, returning: bool) {
        let grab = self.grab.get().unwrap_or_else(|| {
            let NSPoint { x, y } = self.top.get();
            if contains(self.frame(), mouse) && self.panel.isVisible() {
                NSPoint::new(mouse.x - x, mouse.y - y)
            } else {
                // Baru dilepas dari notch, jadi langsung berada di bawah kursor.
                NSPoint::new(0.0, -self.size.get().height / 2.0)
            }
        });
        self.grab.set(Some(grab));
        self.top
            .set(NSPoint::new(mouse.x - grab.x, mouse.y - grab.y));
        self.follow_top();
        let alpha = if returning { RETURNING_ALPHA } else { 1.0 };
        self.panel.setAlphaValue(alpha);
    }

    /// Selesai diseret. Mengembalikan letaknya yang seluruhnya terlihat di layar.
    pub fn drop(&self) -> NSPoint {
        self.grab.take();
        self.panel.setAlphaValue(1.0);
        self.move_to(self.top.get());
        self.top.get()
    }

    /// Latarnya di layar.
    fn frame(&self) -> NSRect {
        let (top, size) = (self.top.get(), self.size.get());
        NSRect::new(
            NSPoint::new(top.x - size.width / 2.0, top.y - size.height),
            size,
        )
    }

    fn move_to(&self, top: NSPoint) {
        let screen = nearest(self.panel.mtm(), top);
        self.top.set(clamped(top, self.size.get(), screen));
        self.follow_top();
    }

    /// Memindahkan jendelanya. Lebarnya selalu cukup untuk teks yang paling lebar, supaya latarnya
    /// bisa melebar dengan halus di dalamnya.
    fn follow_top(&self) {
        let top = self.top.get();
        let (width, height) = (WIDTHS.1 + 2.0 * PADDING.width, self.size.get().height);
        let origin = NSPoint::new((top.x - width / 2.0).round(), (top.y - height).round());
        let frame = NSRect::new(origin, NSSize::new(width, height));
        if self.panel.frame() != frame {
            self.panel.setFrame_display(frame, true);
        }
    }

    /// Menyesuaikan latar dengan teks seukuran `text`.
    fn resize(&self, text: NSSize, animated: bool) {
        let size = NSSize::new(
            text.width + 2.0 * PADDING.width,
            text.height + 2.0 * PADDING.height,
        );
        if self.size.replace(size) == size {
            return;
        }
        self.follow_top();
        let spring = animated.then_some(RESIZING);
        let middle = WIDTHS.1 / 2.0 + PADDING.width;
        animate(&self.backdrop, &["position", "bounds"], spring, || {
            self.backdrop.setPosition(NSPoint::new(middle, size.height));
            self.backdrop.setBounds(NSRect::new(NSPoint::ZERO, size));
        });
        let origin = NSPoint::new(middle - text.width / 2.0, PADDING.height);
        self.lyrics.place(NSRect::new(origin, text), spring);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.panel.orderOut(None);
    }
}

fn contains(NSRect { origin, size }: NSRect, NSPoint { x, y }: NSPoint) -> bool {
    (origin.x..=origin.x + size.width).contains(&x)
        && (origin.y..=origin.y + size.height).contains(&y)
}

/// Bagian yang tidak tertutup menu bar dan Dock, di layar yang paling dekat dengan titik itu.
fn nearest(mtm: MainThreadMarker, point: NSPoint) -> NSRect {
    let screens = NSScreen::screens(mtm);
    let areas = screens.iter().map(|screen| screen.visibleFrame());
    closest(areas, point)
}

fn closest(areas: impl Iterator<Item = NSRect>, NSPoint { x, y }: NSPoint) -> NSRect {
    let distance = |area: &NSRect| {
        let NSRect { origin, size } = area;
        let across = x - x.clamp(origin.x, origin.x + size.width);
        let down = y - y.clamp(origin.y, origin.y + size.height);
        across.hypot(down)
    };
    areas
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .unwrap_or(NSRect::ZERO)
}

/// Titik tengah atas yang membuat latar seukuran `size` seluruhnya berada di `area`.
fn clamped(top: NSPoint, size: NSSize, area: NSRect) -> NSPoint {
    let half = size.width / 2.0 + MARGIN;
    let (left, right) = (area.origin.x + half, area.origin.x + area.size.width - half);
    let low = area.origin.y + size.height + MARGIN;
    let high = area.origin.y + area.size.height - MARGIN;
    NSPoint::new(
        top.x.min(right).max(left),
        // Bila tidak muat, yang terpotong bagian bawahnya.
        top.y.max(low).min(high),
    )
}

/// Di bawah notch, di tengah layar.
fn first_position(area: NSRect) -> NSPoint {
    NSPoint::new(
        area.origin.x + area.size.width / 2.0,
        area.origin.y + area.size.height - FIRST_TOP,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    const LAPTOP: NSRect = rect(0.0, 80.0, 1512.0, 865.0);
    const MONITOR: NSRect = rect(-1920.0, 0.0, 1920.0, 1055.0);
    const SIZE: NSSize = NSSize::new(400.0, 100.0);

    #[test]
    fn stays_fully_visible_on_the_nearest_screen() {
        for (x, y) in [
            (700.0, 500.0),
            (-5_000.0, 9_000.0),
            (5_000.0, -100.0),
            (-10.0, 60.0),
        ] {
            let point = NSPoint::new(x, y);
            let area = closest([LAPTOP, MONITOR].into_iter(), point);
            let top = clamped(point, SIZE, area);
            assert!(top.x - SIZE.width / 2.0 >= area.origin.x);
            assert!(top.x + SIZE.width / 2.0 <= area.origin.x + area.size.width);
            assert!(top.y - SIZE.height >= area.origin.y);
            assert!(top.y <= area.origin.y + area.size.height);
        }
        let inside = NSPoint::new(700.0, 500.0);
        assert_eq!(clamped(inside, SIZE, LAPTOP), inside, "tidak digeser");
        assert_eq!(
            closest([LAPTOP, MONITOR].into_iter(), NSPoint::new(-900.0, 500.0)),
            MONITOR
        );
    }

    #[test]
    fn first_appears_below_the_notch() {
        let top = first_position(LAPTOP);
        assert_eq!(clamped(top, SIZE, LAPTOP), top);
        assert_eq!(top.x, 756.0);
    }
}
