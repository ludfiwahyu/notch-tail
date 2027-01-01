//! Isi notch yang terbuka.

use objc2::DefinedClass;

use super::*;
use crate::features::lyrics;
use crate::features::lyrics::Content;
use crate::notch::displays::Place;
use crate::notch::geometry::{Body, Columns, InWindow, Layout, NOTE_HEIGHT, Tab};
use crate::settings::{Preview, Settings, Source};
use notch_tail_core::features::music::sync::Lyrics;
use notch_tail_core::strings::Strings;

impl Notch {
    pub(super) fn show_open(&self, tick: &Tick) -> Layout {
        let &Tick {
            state,
            settings,
            place,
            preview,
            reduce_motion,
            mouse,
            now,
            ..
        } = tick;
        let text = settings.language.strings();
        let tab = self.tab.get();
        let tabs = settings.shelf && (settings.always_tabs || !self.shelf.is_empty());
        let hud = settings.hud_open && self.hud.is_active(now);
        let battery = self.battery.get();
        let lyrics = state.playback().map(|_| state.lyrics);
        self.header
            .show(text, settings, tab, lyrics, battery, mouse, tabs, hud);
        let corners = |layout| Layout {
            big_corners: settings.big_corners,
            ..layout
        };
        let target = self.view.ivars().target.get();
        self.shelf.show(tab == Tab::Shelf, text, target);
        let style = open_style(settings, reduce_motion, place.pixels);
        if tab == Tab::Shelf {
            self.calendar.hide();
            self.mirror.hide();
            self.player.show_message("", "");
            self.open_lyrics.show(&style, &Content::default(), 0.0);
            return corners(Layout::open(place.notch, Body::Shelf, 0.0));
        }
        let columns = self.show_columns(place, settings, text);
        let song = state.playback();
        let next_lines = settings.next_lines;
        let (mut content, progress) = lyrics::now(state, settings, next_lines, reduce_motion);
        let mut has_lyrics = song.is_some() && matches!(state.lyrics, Lyrics::Found(_));
        if preview == Some(Preview::Open) && content.lines.is_empty() {
            content = lyrics::sample(settings, next_lines);
            has_lyrics = true;
        }
        let (height, note) = if settings.overlay {
            // Liriknya sedang melayang di luar notch.
            content = Content::default();
            (0.0, "")
        } else if has_lyrics {
            (style.height(content.pinyin, content.meaning), "")
        } else if song.is_some() {
            (NOTE_HEIGHT, note(state.lyrics, text))
        } else {
            (0.0, "")
        };
        self.open_lyrics.show(&style, &content, progress);

        self.player.set_tint(settings.tint);
        if let Some(song) = song {
            self.player
                .show(text, settings, song, note, reduce_motion, mouse);
        } else {
            let message = if state.is_permitted() {
                text.nothing_playing
            } else if settings.source == Source::YoutubeMusic {
                text.youtube_hint
            } else {
                text.permission_hint
            };
            self.player.show_message(message, note);
        }
        let message = if columns.calendar.or(columns.mirror).is_some() {
            Body::Columns
        } else {
            Body::Message
        };
        let body = song.map_or(message, |song| Body::Player {
            playing: song.playing,
        });
        corners(Layout::open(place.notch, body, height))
    }

    /// Kalender dan cermin di samping pemutar.
    pub(super) fn show_columns(
        &self,
        place: &Place,
        settings: &Settings,
        text: &'static Strings,
    ) -> Columns {
        let window = place.window.size;
        let mirror = settings.mirror && self.mirror.is_expanded();
        let columns = Columns::new(place.notch, settings.calendar, mirror);
        if self.columns.replace(Some(columns)) != Some(columns) {
            self.player.place(columns, window);
        }
        match columns.calendar {
            Some(rect) => self.calendar.show(rect.in_window(window), settings, text),
            None => self.calendar.hide(),
        }
        match columns.mirror {
            Some(rect) => self
                .mirror
                .show(rect.in_window(window), settings.round_mirror, text),
            None => self.mirror.hide(),
        }
        columns
    }
}

/// Keterangan di tempat lirik yang tidak ada.
fn note(lyrics: Lyrics, text: &Strings) -> &'static str {
    match lyrics {
        Lyrics::Searching => text.searching,
        Lyrics::Offline => text.offline,
        Lyrics::NotFound => text.not_found,
        Lyrics::Found(_) => "",
    }
}
