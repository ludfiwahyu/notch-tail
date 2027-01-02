//! Gerakan notch dari satu susunan ke susunan berikutnya.

use std::time::Instant;

use objc2_foundation::{NSPoint, NSRect, NSSize, NSValue, ns_string};
use objc2_quartz_core::{CATransform3D, CATransform3DIdentity, NSValueCATransform3DAdditions};

use super::*;
use crate::notch::geometry::{Layout, PAD_RADII, Rect, Sides};
use crate::utils::animation::{CLOSING, OPENING, RESIZING, SMOOTH, Spring, animate, change, fade};
use crate::utils::drawing::rounded;

impl Notch {
    /// Menggerakkan semua bagian ke susunan yang baru.
    pub(super) fn arrange(&self, look: Look, tick: &Tick) {
        let &Tick { place, now, .. } = tick;
        let old = self.look.replace(Some(look));
        if old == Some(look) {
            let faded = |closed: Instant| now - closed >= FADE_DELAY;
            if self.closed_at.get().is_some_and(faded) {
                self.closed_at.take();
                self.home.setHidden(true);
            }
            return;
        }
        let was_open = old.is_some_and(|old| old.layout.open);
        let layout = look.layout;
        let spring = match (was_open, layout.open) {
            (false, true) => OPENING,
            (true, false) => CLOSING,
            _ => RESIZING,
        };
        // Tanpa susunan sebelumnya tidak ada yang bisa digerakkan.
        let animated = !tick.reduce_motion && old.is_some();
        let spring = animated.then_some(spring);
        let window = place.stage;
        if old.map(|old| old.layout.at) != Some(layout.at) {
            self.move_stage(place.stage_origin(layout.at), spring);
        }

        let path = geometry::path(layout, window);
        animate(
            &self.shape,
            &["path", "shadowPath", "shadowOpacity", "opacity"],
            spring,
            || {
                self.shape.setPath(Some(&path));
                self.shape.setShadowPath(Some(&path));
                let opacity = if look.raised { SHADOW_OPACITY } else { 0.0 };
                self.shape.setShadowOpacity(opacity);
                self.shape
                    .setOpacity(if look.invisible { 0.0 } else { 1.0 });
            },
        );
        for mask in [&self.mask, &self.glow_mask] {
            animate(mask, &["path"], spring, || mask.setPath(Some(&path)));
        }

        let (art, bars) = (layout.art.in_window(window), layout.bars.in_window(window));
        let art_keys = ["position", "bounds", "cornerRadius", "opacity"];
        animate(&self.art, &art_keys, spring, || {
            self.art.setPosition(center(art));
            self.art.setBounds(NSRect::new(NSPoint::ZERO, art.size));
            self.art.setCornerRadius(layout.art_radius());
            self.art.setOpacity(layout.art_opacity);
        });
        let icon = layout.app_icon.in_window(window);
        let icon_keys = ["position", "bounds", "opacity"];
        animate(&self.app_icon, &icon_keys, spring, || {
            self.app_icon.setPosition(center(icon));
            self.app_icon
                .setBounds(NSRect::new(NSPoint::ZERO, icon.size));
            let visible = layout.open && layout.art_opacity > 0.0;
            self.app_icon.setOpacity(if visible { 1.0 } else { 0.0 });
        });
        change(None, || {
            let path = rounded(art, layout.art_radius());
            self.glow.setShadowPath(Some(&path));
        });
        animate(&self.glow, &["shadowOpacity"], spring, || {
            let opacity = if look.glowing { GLOW_OPACITY } else { 0.0 };
            self.glow.setShadowOpacity(opacity);
        });
        let notice = layout.sides == Sides::Notice;
        self.notice.arrange(notice, look.closed, window, animated);
        let bars_visible = layout.art_opacity > 0.0 && !layout.open;
        for (layer, visible) in [
            (&self.visualizer.layer, bars_visible),
            (&self.face, layout.sides == Sides::Face),
        ] {
            animate(layer, &["position"], spring, || {
                layer.setPosition(center(bars))
            });
            fade(layer, visible, animated, || {
                layer.setOpacity(if visible { 1.0 } else { 0.0 });
            });
        }

        self.place_pads(look, old, window, spring);
        self.place_lyrics(layout, old.map(|old| old.layout), window, spring);
        if was_open != layout.open || old.is_none() {
            self.show_home(layout.open, window, animated, now);
        }
    }

    /// Seluruh isi notch bergeser bersama bentuknya, misalnya saat notch di pojok layar terbuka.
    fn move_stage(&self, origin: NSPoint, spring: Option<Spring>) {
        let moved = || self.stage.setFrameOrigin(origin);
        match self.stage.layer() {
            Some(layer) => animate(&layer, &["position"], spring, moved),
            None => moved(),
        }
    }

    /// Latar di belakang setiap objek di notch yang tertutup. Tanpa objeknya, latarnya memudar di
    /// tempat terakhirnya.
    fn place_pads(&self, look: Look, old: Option<Look>, window: NSSize, spring: Option<Spring>) {
        let pads = |look: Look| {
            if look.backdrop == Backdrop::Objects {
                look.layout.pads(look.closed)
            } else {
                [None; 3]
            }
        };
        let old = old.map_or([None; 3], pads);
        for ((layer, area), old) in self.pads.iter().zip(pads(look)).zip(old) {
            if let Some(area) = area {
                let frame = area.in_window(window);
                // Yang baru muncul tidak bergeser dari tempat objek sebelumnya.
                let spring = spring.filter(|_| old.is_some());
                animate(layer, &["position", "bounds"], spring, || {
                    layer.setPosition(center(frame));
                    layer.setBounds(NSRect::new(NSPoint::ZERO, frame.size));
                    layer.setCornerRadius(PAD_RADII.1);
                });
            }
            let visible = area.is_some();
            fade(layer, visible, spring.is_some(), || {
                layer.setOpacity(if visible { 1.0 } else { 0.0 });
            });
        }
    }

    /// Tempat lirik yang bisa diseret keluar dari notch.
    pub(super) fn draggable_lyrics(&self, layout: Layout) -> [Rect; 2] {
        if layout.open && self.open_lyrics.is_empty() {
            // Tempatnya berisi keterangan, misalnya bahwa liriknya tidak ditemukan.
            return [Rect::default(); 2];
        }
        [layout.lyrics, layout.next]
    }

    /// Lirik ikut bergerak bersama bentuk notch, kecuali kalau baru muncul.
    fn place_lyrics(
        &self,
        layout: Layout,
        old: Option<Layout>,
        window: NSSize,
        spring: Option<Spring>,
    ) {
        let areas = [layout.lyrics, layout.next].map(|area| area.in_window(window));
        if layout.open {
            let spring = spring.filter(|_| old.is_some_and(|old| old.open));
            self.open_lyrics.place(areas[0], spring);
            change(None, || self.player.place_note(layout.note(), window));
        } else if layout.has_closed_lyrics() {
            let spring = spring.filter(|_| old.is_some_and(Layout::has_closed_lyrics));
            self.closed_lyrics.place(areas[0], spring);
            if layout.next != Rect::default() {
                self.closed_next.place(areas[1], spring);
            }
        }
        let visible = layout.has_closed_lyrics();
        fade(&self.closed_words, visible, spring.is_some(), || {
            self.closed_words
                .setOpacity(if visible { 1.0 } else { 0.0 });
        });
    }

    /// Isi notch muncul sambil membesar, dan menghilang sambil mengecil.
    pub(super) fn show_home(&self, visible: bool, window: NSSize, animated: bool, now: Instant) {
        if visible {
            self.home.setHidden(false);
        }
        self.closed_at.set((!visible).then_some(now));
        let alpha = if visible { 1.0 } else { 0.0 };
        let Some(layer) = self.home.layer() else {
            return;
        };
        fade(&layer, visible, animated, || self.home.setAlphaValue(alpha));
        if !animated {
            return;
        }
        // AppKit yang mengatur transform layer milik view, jadi hanya animasinya yang ditambahkan.
        // SAFETY: konstanta Core Animation, dan kedua nilainya disalin.
        let (small, full) = unsafe {
            (
                NSValue::valueWithCATransform3D(scaled(window, NSPoint::ZERO, CONTENT_SCALE)),
                NSValue::valueWithCATransform3D(CATransform3DIdentity),
            )
        };
        let (from, to) = if visible {
            (&small, &full)
        } else {
            (&full, &small)
        };
        let animation = SMOOTH.animation("transform");
        // SAFETY: `transform` memang berupa CATransform3D.
        unsafe {
            animation.setFromValue(Some(from));
            animation.setToValue(Some(to));
        }
        layer.addAnimation_forKey(&animation, Some(ns_string!("transform")));
    }
}

fn center(rect: NSRect) -> NSPoint {
    NSPoint::new(
        rect.origin.x + rect.size.width / 2.0,
        rect.origin.y + rect.size.height / 2.0,
    )
}

/// Membesarkan atau mengecilkan layer seukuran `size` ke arah tengah tepi atasnya.
pub(super) fn scaled(size: NSSize, anchor: NSPoint, scale: f64) -> CATransform3D {
    let rest = 1.0 - scale;
    CATransform3D {
        m11: scale,
        m22: scale,
        m41: rest * size.width * (0.5 - anchor.x),
        m42: rest * size.height * (1.0 - anchor.y),
        // SAFETY: konstanta Core Animation.
        ..unsafe { CATransform3DIdentity }
    }
}
