//! Judul lagu yang tampil sebentar di notch yang tertutup saat lagu berganti.

use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSFont, NSImageView, NSTextAlignment, NSView};
use objc2_foundation::NSSize;

use crate::components::container::Fader;
use crate::components::label::Label;
use crate::components::marquee::Marquee;
use crate::features::music::Track;
use crate::notch::geometry::InWindow;
use crate::utils::drawing::medium;
use crate::utils::drawing::symbol;
use notch_tail_core::notch::closed::TitlePlace;
use notch_tail_core::utils::time::Brief;

const DURATION: Duration = Duration::from_secs(3);

pub struct Peek {
    below: Fader,
    icon: Retained<NSImageView>,
    line: Marquee,
    beside: Fader,
    title: Marquee,
    artist: Label,
    active: Brief,
    placed: Cell<Option<TitlePlace>>,
}

impl Peek {
    pub fn new(parent: &NSView) -> Self {
        let (below, beside) = (Fader::new(parent), Fader::new(parent));
        let gray = NSColor::colorWithWhite_alpha(1.0, 0.65);
        let font = NSFont::systemFontOfSize_weight(12.0, medium());
        let icon = symbol("music.note", 12.0, medium(), &gray);
        let icon = NSImageView::imageViewWithImage(&icon, objc2::MainThreadOnly::mtm(parent));
        below.view.addSubview(&icon);
        Self {
            icon,
            line: Marquee::new(&below.view, &font, &gray),
            title: Marquee::new(&beside.view, &font, &gray),
            artist: Label::new(&beside.view, &font, NSTextAlignment::Right, &gray),
            below,
            beside,
            active: Brief::default(),
            placed: Cell::default(),
        }
    }

    pub fn start(&self, now: Instant) {
        self.active.start(DURATION, now);
    }

    pub fn stop(&self) {
        self.active.stop();
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active.is_active(now)
    }

    pub fn set_color(&self, color: &NSColor) {
        self.line.set_color(color);
        self.title.set_color(color);
        self.artist.field.setTextColor(Some(color));
    }

    /// Dipanggil tiap tick. Tanpa `place` judulnya menghilang.
    pub fn arrange(
        &self,
        place: Option<TitlePlace>,
        song: Option<&Track>,
        window: NSSize,
        animated: bool,
        now: Instant,
    ) {
        let is_below = matches!(place, Some(TitlePlace::Below { .. }));
        self.below.show(is_below, animated, now);
        self.beside
            .show(place.is_some() && !is_below, animated, now);
        let (Some(place), Some(song)) = (place, song) else {
            return;
        };
        let still = !animated;
        match place {
            TitlePlace::Below { .. } => self
                .line
                .set(&format!("{} - {}", song.name, song.artist), still),
            TitlePlace::Beside { .. } => {
                self.title.set(&song.name, still);
                self.artist.set(&song.artist);
            }
        }
        if self.placed.replace(Some(place)) == Some(place) {
            return;
        }
        match place {
            TitlePlace::Below { icon, line } => {
                self.icon.setFrame(icon.in_window(window));
                self.line.place(line.in_window(window));
            }
            TitlePlace::Beside { title, artist } => {
                self.title.place(title.in_window(window));
                self.artist.field.setFrame(artist.in_window(window));
            }
        }
    }
}
