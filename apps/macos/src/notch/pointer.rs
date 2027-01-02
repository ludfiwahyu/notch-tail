//! Kursor, klik, dan gulir di atas notch.

use std::time::{Duration, Instant};

use objc2::DefinedClass;
use objc2_app_kit::{NSEvent, NSPasteboard, NSPasteboardNameDrag};
use objc2_foundation::NSArray;

use notch_tail_core::notch::gesture::{self, Turn};

use super::motion::scaled;
use super::*;
use crate::features::shelf::view::accepted_types;
use crate::notch::geometry::{HIDDEN_HEIGHT, Hover, Pointer, Rect, Tab};
use crate::settings::{Preview, Settings};
use crate::utils::animation::{RESIZING, animate};

impl Notch {
    /// File, tautan, atau teks sedang dibawa dengan mouse.
    pub(super) fn is_carrying(&self) -> bool {
        // SAFETY: konstanta AppKit.
        let pasteboard = NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag });
        let count = pasteboard.changeCount();
        if NSEvent::pressedMouseButtons() == 0 {
            self.drag_count.set(count);
            return false;
        }
        count != self.drag_count.get()
            && pasteboard
                .availableTypeFromArray(&NSArray::from_slice(&accepted_types()))
                .is_some()
    }

    pub(super) fn follow_mouse(&self, tick: &Tick) -> Hover {
        let &Tick {
            settings,
            mouse,
            now,
            ..
        } = tick;
        let mut clicked = self.view.ivars().clicked.take();
        if clicked {
            self.shelf.clear_selection();
        }
        let mut hover = self.hover.get();
        match self.follow_swipe(hover.open, settings, now) {
            Some(true) => clicked = true,
            Some(false) => {
                hover.dismiss();
                self.held_until.take();
            }
            None => {}
        }
        let carrying = settings.shelf && self.is_carrying();
        // Jendela yang di-drag melewati notch tidak membukanya.
        let pressed = NSEvent::pressedMouseButtons() != 0;
        let passing = !hover.open && !clicked && pressed && !carrying;
        let area = self.look.get().map(|look| {
            if look.invisible {
                hidden_area(look)
            } else if carrying && settings.wide_drop {
                look.layout.drop_area()
            } else {
                look.layout.hover_area()
            }
        });
        let inside = !passing && !tick.locked && area.is_some_and(|area| area.contains(mouse));
        if carrying && inside {
            self.tab.set(Tab::Shelf);
            clicked |= !hover.open;
        }
        let adjusting = self.hud.is_dragging();
        let dragging = self.player.is_dragging() || adjusting;
        let popover = self.header.follow_popover(inside, now);
        let shortcut = self.held_until.get().is_some_and(|until| now < until);
        if inside && !hover.inside && !hover.open && settings.haptics {
            vibrate();
        }
        // HUD dan judul lagu di bawah kursor tidak langsung tertutup oleh notch yang membuka.
        let busy = self.hud.is_active(now) || self.peek.is_active(now);
        hover.update(
            Pointer {
                inside,
                clicked,
                hold: tick.preview == Some(Preview::Open)
                    || shortcut
                    || popover
                    || (dragging && hover.open),
                delay: (settings.open_on_hover && !busy)
                    .then(|| Duration::from_secs_f64(settings.hover_delay)),
            },
            now,
        );
        self.hover.set(hover);
        self.summoned.set(self.summoned.get() && hover.open);
        // Lirik di bawah notch yang tertutup tidak membuka notch, tetapi bisa diklik dan diseret. Di
        // luar semua itu, klik tembus ke jendela di belakangnya.
        let on_lyrics = self
            .look
            .get()
            .is_some_and(|look| look.layout.has_lyrics_at(mouse));
        let held = dragging || self.view.is_pressed();
        let ignores = !(held || inside || on_lyrics && !tick.locked);
        if self.ignores_mouse.replace(ignores) != ignores {
            self.panel.setIgnoresMouseEvents(ignores);
        }
        hover
    }

    /// Menggulir ke bawah membuka notch, ke atas menutupnya. Mengembalikan `true` atau `false`
    /// begitu jaraknya cukup.
    pub(super) fn follow_swipe(
        &self,
        open: bool,
        settings: &Settings,
        now: Instant,
    ) -> Option<bool> {
        let view = self.view.ivars();
        let mut swipe = view.swipe.get();
        let Turn { opens, progress } = swipe.follow(open, settings, now);
        view.swipe.set(swipe);
        if opens.is_some() && settings.haptics {
            vibrate();
        }
        if self.progress.replace(progress) != progress {
            self.show_progress(progress, open);
        }
        opens
    }

    /// Notch sedikit mengikuti gerakan yang belum selesai.
    pub(super) fn show_progress(&self, progress: f64, open: bool) {
        if let Some(layer) = self.stage.layer() {
            let (bounds, anchor) = (layer.bounds().size, layer.anchorPoint());
            let scale = gesture::scale(progress);
            let transform = scaled(bounds, anchor, scale);
            animate(&layer, &["sublayerTransform"], Some(RESIZING), || {
                layer.setSublayerTransform(transform);
            });
        }
        if open && let Some(layer) = self.home.layer() {
            animate(&layer, &["opacity"], Some(RESIZING), || {
                self.home.setAlphaValue(gesture::opacity(progress));
            });
        }
    }
}

/// Tepi atas layar yang memunculkan lagi notch yang tidak terlihat. Notch yang melayang tidak punya
/// tepi yang mudah diraih, jadi seluruh tempatnya dipakai.
fn hidden_area(look: Look) -> Rect {
    let area = look.layout.hover_area();
    if look.layout.floats {
        return area;
    }
    Rect {
        height: HIDDEN_HEIGHT,
        ..area
    }
}
