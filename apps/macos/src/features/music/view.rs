//! Isi notch yang terbuka selain sampul dan lirik: judul, slider posisi, tombol, dan keterangan.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSColor, NSFont, NSFontWeightSemibold, NSTextAlignment, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::components::button::{IconButton, Ink, Look};
use crate::components::label::Label;
use crate::components::marquee::Marquee;
use crate::components::scrubber::Scrubber;
use crate::features::hud::{Icon, symbol_name, volume_icon};
use crate::features::music::{Playback, Repeat};
use crate::notch::geometry::{self, Columns, InWindow, Point, Rect, split_volume};
use crate::settings::{Control, Settings, SliderColor, accent_color};
use crate::utils::drawing::medium;
use notch_tail_core::strings::Strings;
use notch_tail_core::utils::time;

/// Pergeseran slider lewat VoiceOver.
const STEP_MS: i64 = 5_000;
const VOLUME_STEP: i64 = 5;
const PLAY_ICON_SIZE: f64 = 24.0;

/// Tombol yang terpasang, apakah slider volumenya terbuka, dan letak setiap tombol.
type Slots = ([Control; 5], bool, [Rect; 5]);

pub struct PlayerView {
    /// Judul, slider, dan tombol. Disembunyikan bila tidak ada lagu.
    controls: Retained<NSView>,
    /// Judul, slider posisi, dan waktunya. Disembunyikan di tema yang tidak menampilkannya.
    titles: Retained<NSView>,
    /// Tombol tak terlihat di atas sampul, untuk membuka aplikasi pemutarnya.
    cover: Retained<IconButton>,
    title: Marquee,
    artist: Marquee,
    scrubber: Retained<Scrubber>,
    elapsed: Label,
    total: Label,
    buttons: [Retained<IconButton>; 5],
    volume: Retained<Scrubber>,
    volume_open: Cell<bool>,
    message: Label,
    note: Label,
    parts: Cell<geometry::Player>,
    window: Cell<NSSize>,
    /// Warna dari sampul lagu.
    color: RefCell<Retained<NSColor>>,
    /// `None` bila warnanya harus dipasang lagi.
    tinted: Cell<Option<bool>>,
    /// Kosong bila tombolnya harus ditata ulang.
    slots: Cell<Option<Slots>>,
    /// Latarnya, di tema yang hanya gelap di belakang objek.
    pad: Cell<Rect>,
}

impl PlayerView {
    pub fn new(parent: &NSView) -> Self {
        let mtm: MainThreadMarker = parent.mtm();
        let (controls, titles) = (NSView::new(mtm), NSView::new(mtm));
        parent.addSubview(&controls);
        // Di bawah tombol-tombolnya, karena seluas jendelanya.
        controls.addSubview(&titles);
        let white = NSColor::whiteColor();
        let gray = gray();
        let (left, center) = (NSTextAlignment::Left, NSTextAlignment::Center);
        let text = NSFont::systemFontOfSize_weight(13.0, medium());
        let digits = NSFont::monospacedDigitSystemFontOfSize_weight(10.0, medium());
        // SAFETY: konstanta AppKit.
        let bold = NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold });
        Self {
            cover: IconButton::new(&controls, sel!(openPlayer:)),
            title: Marquee::new(&titles, &bold, &white),
            artist: Marquee::new(&titles, &text, &gray),
            scrubber: Scrubber::new(&titles, sel!(seek:), STEP_MS, false),
            elapsed: Label::new(&titles, &digits, left, &gray),
            total: Label::new(&titles, &digits, NSTextAlignment::Right, &gray),
            buttons: [(); 5].map(|()| IconButton::new(&controls, sel!(playPause:))),
            volume: Scrubber::new(&controls, sel!(changeVolume:), VOLUME_STEP, true),
            volume_open: Cell::default(),
            message: Label::new(parent, &text, center, &white),
            note: Label::new(parent, &text, center, &gray),
            parts: Cell::default(),
            window: Cell::default(),
            color: RefCell::new(gray.clone()),
            tinted: Cell::default(),
            slots: Cell::default(),
            pad: Cell::default(),
            controls,
            titles,
        }
    }

    /// Menata semuanya di kolom yang baru.
    pub fn place(&self, columns: Columns, window: NSSize) {
        let parts = columns.parts();
        self.parts.set(parts);
        self.window.set(window);
        self.slots.take();
        for view in [&self.controls, &self.titles] {
            view.setFrame(NSRect::new(NSPoint::ZERO, window));
        }
        self.titles.setHidden(!parts.has_titles());
        self.cover.setHidden(parts.art.width == 0.0);
        self.cover.setFrame(parts.art.in_window(window));
        self.title.place(parts.title.in_window(window));
        self.artist.place(parts.artist.in_window(window));
        self.scrubber.place(parts.scrubber.in_window(window));
        for (label, rect) in [
            (&self.elapsed, parts.elapsed),
            (&self.total, parts.total),
            (&self.message, columns.message()),
        ] {
            label.field.setFrame(rect.in_window(window));
        }
    }

    pub fn place_note(&self, rect: Rect, window: NSSize) {
        self.note.field.setFrame(rect.in_window(window));
    }

    /// Warna dari sampul lagu.
    pub fn set_color(&self, color: Retained<NSColor>) {
        self.color.replace(color);
        self.tinted.take();
    }

    /// Warna slider posisi. Dipanggil tiap tick.
    fn paint_scrubber(&self, settings: &Settings) {
        let color = match settings.slider_color {
            SliderColor::White => NSColor::whiteColor(),
            SliderColor::Artwork => self.color.borrow().clone(),
            SliderColor::Accent => accent_color(settings),
        };
        self.scrubber.set_style(&color, false, false);
    }

    /// Memakai warna sampul, atau abu-abu. Dipanggil tiap tick.
    pub fn set_tint(&self, tint: bool) {
        if self.tinted.replace(Some(tint)) == Some(tint) {
            return;
        }
        let color = if tint {
            self.color.borrow().clone()
        } else {
            gray()
        };
        let color = &*color;
        self.artist.set_color(color);
        for label in [&self.elapsed, &self.total] {
            label.field.setTextColor(Some(color));
        }
    }

    /// Latar di belakangnya, di tema yang hanya gelap di belakang objek. `None` bila tidak ada lagu.
    pub fn pad(&self) -> Option<Rect> {
        (!self.controls.isHidden()).then(|| self.pad.get())
    }

    pub fn is_dragging(&self) -> bool {
        self.scrubber.is_dragging() || self.volume.is_dragging()
    }

    pub fn toggle_volume(&self) {
        self.volume_open.set(!self.volume_open.get());
    }

    /// Menampilkan `message` atau `note` saja, tanpa pemutar.
    pub fn show_message(&self, message: &str, note: &str) {
        self.controls.setHidden(true);
        self.message.set(message);
        self.note.set(note);
    }

    /// Dipanggil tiap tick selama notch terbuka. `note` tampil di tempat lirik.
    pub fn show(
        &self,
        text: &'static Strings,
        settings: &Settings,
        song: &Playback,
        note: &str,
        reduce_motion: bool,
        mouse: Point,
    ) {
        self.controls.setHidden(false);
        self.message.set("");
        self.note.set(note);
        self.cover.set_label_once(text.open_player);
        if self.parts.get().has_titles() {
            self.show_titles(text, settings, song, reduce_motion);
        }

        self.volume.show(song.volume.unwrap_or(0), 100);
        let rects = self.arrange_slots(settings.controls, song.volume.is_some(), text);
        for ((button, control), rect) in self.buttons.iter().zip(settings.controls).zip(rects) {
            if let Some(look) = look(control, song, text) {
                button.show(look, rect.contains(mouse) && !self.is_dragging());
            }
        }
    }

    /// Judul, artis, dan posisi lagunya.
    fn show_titles(
        &self,
        text: &'static Strings,
        settings: &Settings,
        song: &Playback,
        reduce_motion: bool,
    ) {
        self.title.set(&song.track.name, reduce_motion);
        self.artist.set(&song.track.artist, reduce_motion);
        let duration = song.track.duration_ms;
        self.paint_scrubber(settings);
        self.scrubber.show(song.position_ms(), duration);
        self.scrubber.setEnabled(song.supports(Control::Back));
        let (elapsed, total) = (time::clock(self.scrubber.value()), time::clock(duration));
        if self.elapsed.set(&elapsed) | self.total.set(&total) {
            let label = NSString::from_str(text.position);
            let value = NSString::from_str(&format!("{elapsed} / {total}"));
            self.scrubber.setAccessibilityLabel(Some(&label));
            // SAFETY: nilai aksesibilitas boleh berupa NSString.
            unsafe { self.scrubber.setAccessibilityValue(Some(&value)) };
        }
    }

    /// Memasang tombol pilihan pengguna, bila belum terpasang.
    fn arrange_slots(&self, controls: [Control; 5], loud: bool, text: &Strings) -> [Rect; 5] {
        let open = loud && self.volume_open.get() && controls.contains(&Control::Volume);
        if let Some((old, old_open, rects)) = self.slots.get()
            && (old, old_open) == (controls, open)
        {
            return rects;
        }
        let (window, parts) = (self.window.get(), self.parts.get());
        let (fitting, mut rects) = parts.controls(controls, open);
        self.pad.set(parts.pad((fitting, rects)));
        self.volume.setHidden(!open);
        for ((button, control), rect) in self.buttons.iter().zip(fitting).zip(&mut rects) {
            if control == Control::Volume {
                let (place, slider) = split_volume(*rect);
                *rect = place;
                self.volume.place(slider.in_window(window));
                let label = NSString::from_str(text.controls[Control::Volume as usize]);
                self.volume.setAccessibilityLabel(Some(&label));
            }
            button.setFrame(rect.in_window(window));
            let action = action(control);
            button.setHidden(action.is_none());
            // SAFETY: delegate aplikasi punya semua action di `action`.
            unsafe { button.setAction(action) };
        }
        self.slots.set(Some((controls, open, rects)));
        rects
    }
}

fn action(control: Control) -> Option<Sel> {
    Some(match control {
        Control::Empty => return None,
        Control::Shuffle => sel!(toggleShuffle:),
        Control::Previous => sel!(previousSong:),
        Control::PlayPause => sel!(playPause:),
        Control::Next => sel!(nextSong:),
        Control::Repeat => sel!(toggleRepeat:),
        Control::Volume => sel!(toggleVolume:),
        Control::Back => sel!(skipBack:),
        Control::Forward => sel!(skipForward:),
        Control::Favorite => sel!(toggleFavorite:),
    })
}

fn look(control: Control, song: &Playback, text: &'static Strings) -> Option<Look> {
    let toggle = |icon, labels: [&'static str; 2], on: bool| Look {
        ink: if on { Ink::Red } else { Ink::White },
        ..Look::new(icon, labels[usize::from(on)])
    };
    let label = text.controls[control as usize];
    let look = match control {
        Control::Empty => return None,
        Control::Shuffle => toggle("shuffle", text.shuffle, song.shuffling),
        Control::Previous => Look::new("backward.fill", label),
        Control::PlayPause => Look {
            size: PLAY_ICON_SIZE,
            ..if song.playing {
                Look::new("pause.fill", text.pause)
            } else {
                Look::new("play.fill", text.play)
            }
        },
        Control::Next => Look::new("forward.fill", label),
        Control::Repeat => {
            let icon = if song.repeat == Repeat::One {
                "repeat.1"
            } else {
                "repeat"
            };
            toggle(icon, text.repeat, song.repeat != Repeat::Off)
        }
        Control::Volume => {
            let icon = song.volume.map_or(Icon::Loud, volume_icon);
            Look::new(symbol_name(icon), label)
        }
        Control::Favorite => match song.favorite {
            Some(true) => toggle("heart.fill", text.favorite, true),
            Some(false) => toggle("heart", text.favorite, false),
            None => Look::new("heart", label),
        },
        Control::Back => Look::new("gobackward.15", label),
        Control::Forward => Look::new("goforward.15", label),
    };
    Some(if song.supports(control) {
        look
    } else {
        Look {
            ink: Ink::Gray,
            ..look
        }
    })
}

fn gray() -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(1.0, 0.65)
}
