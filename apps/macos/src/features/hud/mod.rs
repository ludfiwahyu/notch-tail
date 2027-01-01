//! HUD volume, kecerahan, dan lampu keyboard di notch.

pub mod levels;
pub mod media_keys;

use std::cell::Cell;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSColor, NSFont, NSImageScaling, NSImageView, NSTextAlignment, NSView,
};
use objc2_foundation::{NSSize, NSString};
use objc2_quartz_core::CALayer;

use crate::components::container::Fader;
use crate::components::label::Label;
use crate::components::scrubber::Scrubber;
use crate::notch::geometry::{InWindow, Meter};
use crate::settings::{Settings, accent_color};
use crate::utils::animation::change;
use crate::utils::drawing::medium;
use crate::utils::drawing::symbol;
use notch_tail_core::strings::Strings;
use notch_tail_core::utils::time::Brief;

pub use notch_tail_core::features::hud::*;

/// Pergeseran slider lewat VoiceOver, dalam persen.
const STEP: i64 = 6;

pub struct Hud {
    fader: Fader,
    capsule: Retained<CALayer>,
    icon: Retained<NSImageView>,
    /// Ikon yang sedang tampil.
    drawn: Cell<&'static str>,
    name: Label,
    bar: Retained<Scrubber>,
    value: Label,
    /// Dalam persen.
    level: Cell<Option<(Kind, i64)>>,
    active: Brief,
    placed: Cell<Option<Meter>>,
}

impl Hud {
    pub fn new(parent: &NSView) -> Self {
        let fader = Fader::new(parent);
        let capsule = CALayer::new();
        capsule.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
        capsule.setBorderColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.1).CGColor()));
        capsule.setBorderWidth(1.0);
        if let Some(layer) = fader.view.layer() {
            layer.addSublayer(&capsule);
        }
        let icon = NSImageView::new(parent.mtm());
        icon.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        fader.view.addSubview(&icon);
        let text = NSFont::systemFontOfSize_weight(11.0, medium());
        let digits = NSFont::monospacedDigitSystemFontOfSize_weight(12.0, medium());
        let (white, gray) = (
            NSColor::whiteColor(),
            NSColor::colorWithWhite_alpha(1.0, 0.65),
        );
        Self {
            capsule,
            icon,
            drawn: Cell::new(""),
            name: Label::new(&fader.view, &text, NSTextAlignment::Left, &white),
            bar: Scrubber::new(&fader.view, sel!(changeLevel:), STEP, true),
            value: Label::new(&fader.view, &digits, NSTextAlignment::Right, &gray),
            level: Cell::default(),
            active: Brief::default(),
            placed: Cell::default(),
            fader,
        }
    }

    /// `level` antara 0 dan 1.
    pub fn show(&self, kind: Kind, level: f32, now: Instant) {
        self.level.set(Some((kind, (level * 100.0).round() as i64)));
        self.active.start(DURATION, now);
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.is_dragging() || self.active.is_active(now)
    }

    pub fn is_dragging(&self) -> bool {
        self.bar.is_dragging()
    }

    /// Slidernya digeser. Mengembalikan nilai barunya, antara 0 dan 1.
    pub fn drag(&self) -> Option<(Kind, f32)> {
        let (kind, _) = self.level.get()?;
        let level = self.bar.value() as f32 / 100.0;
        self.show(kind, level, Instant::now());
        Some((kind, level))
    }

    /// Dipanggil tiap tick. Tanpa `meter` HUD-nya menghilang.
    pub fn arrange(
        &self,
        meter: Option<Meter>,
        window: NSSize,
        settings: &Settings,
        text: &Strings,
        animated: bool,
        now: Instant,
    ) {
        self.fader.show(meter.is_some(), animated, now);
        let (Some(meter), Some((kind, percent))) = (meter, self.level.get()) else {
            return;
        };
        if self.placed.replace(Some(meter)) != Some(meter) {
            self.place(meter, window);
        }
        let color = if settings.hud_accent {
            accent_color(settings)
        } else {
            NSColor::whiteColor()
        };
        self.bar
            .set_style(&color, settings.hud_gradient, settings.hud_glow);
        self.bar.show(percent, 100);
        let icon = symbol_name(icon(kind, percent));
        if self.drawn.replace(icon) != icon {
            let image = symbol(icon, 14.0, medium(), &NSColor::whiteColor());
            self.icon.setImage(Some(&image));
        }
        let name = text.levels[kind as usize];
        self.name.set(if meter.name.is_some() { name } else { "" });
        let value = if meter.value.is_none() {
            String::new()
        } else {
            value(kind, percent, meter.name.is_some(), text)
        };
        if self.value.set(&value) {
            self.bar
                .setAccessibilityLabel(Some(&NSString::from_str(name)));
            let value = NSString::from_str(&format!("{percent}%"));
            // SAFETY: nilai aksesibilitas boleh berupa NSString.
            unsafe { self.bar.setAccessibilityValue(Some(&value)) };
        }
    }

    fn place(&self, meter: Meter, window: NSSize) {
        self.icon.setFrame(meter.icon.in_window(window));
        self.bar.place(meter.bar.in_window(window));
        for (label, rect) in [(&self.name, meter.name), (&self.value, meter.value)] {
            if let Some(rect) = rect {
                label.field.setFrame(rect.in_window(window));
            }
        }
        change(None, || {
            self.capsule.setHidden(meter.capsule.is_none());
            if let Some(capsule) = meter.capsule {
                self.capsule.setFrame(capsule.in_window(window));
                self.capsule.setCornerRadius(capsule.height / 2.0);
            }
        });
    }
}

/// Nama gambarnya di SF Symbols.
pub fn symbol_name(icon: Icon) -> &'static str {
    match icon {
        Icon::Muted => "speaker.slash.fill",
        Icon::Quiet => "speaker.wave.1.fill",
        Icon::Medium => "speaker.wave.2.fill",
        Icon::Loud => "speaker.wave.3.fill",
        Icon::Dim => "sun.min.fill",
        Icon::Bright => "sun.max.fill",
        Icon::KeysBright => "light.max",
        Icon::KeysDim => "light.min",
    }
}
