//! HUD volume dan kecerahan di notch.

pub mod levels;
pub mod media_keys;

use std::time::Instant;

use notch_tail_core::notch::geometry::{Meter, Point, Rect};
use notch_tail_core::strings::Strings;
use notch_tail_core::utils::time::Brief;
use windows::Win32::Graphics::Direct2D::ID2D1Image;
use windows::core::Result;

use crate::components::button::icons;
use crate::components::scrubber::Scrubber;
use crate::settings::Settings;
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{BLACK, Canvas, Font, Paint, WHITE, Writer};

pub use notch_tail_core::features::hud::*;

const NAME: Font = Font::Regular(11.0);
const VALUE: Font = Font::Regular(12.0);
const ICON_SIZE: f64 = 14.0;

pub struct Hud {
    /// Dalam persen.
    level: Option<(Kind, i64)>,
    active: Brief,
    /// Gambar terakhirnya, yang tetap dipakai selama HUD-nya memudar.
    picture: Option<Picture>,
    opacity: Animated<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Picture {
    meter: Meter,
    icon: char,
    name: &'static str,
    value: String,
    bar: Scrubber,
}

impl Hud {
    pub fn new(now: Instant) -> Self {
        Self {
            level: None,
            active: Brief::default(),
            picture: None,
            opacity: Animated::new(0.0, now),
        }
    }

    pub fn show(&mut self, kind: Kind, percent: i64, now: Instant) {
        self.level = Some((kind, percent));
        self.active.start(DURATION, now);
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active.is_active(now)
    }

    /// Yang sedang ditampilkan.
    pub fn kind(&self) -> Option<Kind> {
        self.level.map(|(kind, _)| kind)
    }

    /// Tempat slidernya, selama HUD-nya tampil.
    pub fn slider(&self) -> Option<Rect> {
        let picture = self.picture.as_ref()?;
        (self.opacity.target() > 0.0).then_some(picture.meter.bar)
    }

    /// Dipanggil tiap tick. Tanpa `meter` HUD-nya menghilang. `dragged` adalah nilai yang dituju
    /// selama slidernya digeser. Mengembalikan `true` bila harus digambar lagi.
    pub fn arrange(
        &mut self,
        meter: Option<Meter>,
        dragged: Option<i64>,
        settings: &Settings,
        accent: Paint,
        animated: bool,
        now: Instant,
    ) -> bool {
        let shown = meter.is_some() && self.level.is_some();
        let old = self.opacity.target();
        let curve = Curve::fade(shown).when(animated);
        self.opacity.go(if shown { 1.0 } else { 0.0 }, curve, now);
        let changed = self.opacity.target() != old;
        let (Some(meter), Some((kind, percent))) = (meter, self.level) else {
            return changed;
        };
        let text: &Strings = settings.language.strings();
        let color = if settings.hud_accent { accent } else { WHITE };
        let named = meter.name.is_some();
        let picture = Picture {
            meter,
            icon: glyph(icon(kind, percent)),
            name: text.levels[kind as usize],
            value: value(kind, percent, named, text),
            bar: Scrubber::new(meter.bar, percent, 100, dragged, color)
                .styled(settings.hud_gradient, settings.hud_glow),
        };
        if self.picture.as_ref() == Some(&picture) {
            return changed;
        }
        self.picture = Some(picture);
        true
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.opacity.is_moving(now)
    }

    /// Cahaya di belakang slidernya. Harus dibuat di luar `clipped`.
    pub fn glow(&self, canvas: &Canvas, now: Instant) -> Result<Option<ID2D1Image>> {
        let shown = self.picture.as_ref().filter(|_| self.opacity.at(now) > 0.0);
        let glow = shown.map(|picture| picture.bar.glow(canvas, self.opacity.at(now)));
        glow.transpose().map(Option::flatten)
    }

    pub fn draw(
        &self,
        canvas: &Canvas,
        writer: &Writer,
        glow: Option<&ID2D1Image>,
        now: Instant,
    ) -> Result<()> {
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        let meter = picture.meter;
        canvas.faded(self.opacity.at(now), |canvas| {
            if let Some(capsule) = meter.capsule {
                let radius = capsule.height / 2.0;
                canvas.rounded(capsule, radius, BLACK);
                canvas.bordered(capsule, radius, 1.0, Paint::gray(1.0, 0.1));
            }
            let icon = writer.icon(picture.icon, ICON_SIZE)?;
            canvas.write_centered(&icon, meter.icon, WHITE);
            if let Some(area) = meter.name {
                let name = writer.cut(picture.name, NAME, area.width)?;
                let y = area.y + (area.height - name.size.height) / 2.0;
                canvas.write(&name, Point::new(area.x, y), WHITE);
            }
            if let Some(area) = meter.value {
                let value = writer.cut(&picture.value, VALUE, area.width)?;
                let x = area.x + area.width - value.size.width;
                let y = area.y + (area.height - value.size.height) / 2.0;
                canvas.write(&value, Point::new(x, y), Paint::gray(1.0, 0.65));
            }
            if let Some(glow) = glow {
                canvas.image(glow);
            }
            picture.bar.draw(canvas);
            Ok(())
        })
    }
}

/// Kode ikonnya di Segoe Fluent Icons.
pub fn glyph(icon: Icon) -> char {
    match icon {
        Icon::Muted => icons::MUTED,
        Icon::Quiet => icons::QUIET,
        Icon::Medium => icons::MEDIUM,
        Icon::Loud => icons::LOUD,
        Icon::Dim | Icon::KeysDim => icons::DIM,
        Icon::Bright | Icon::KeysBright => icons::BRIGHT,
    }
}
