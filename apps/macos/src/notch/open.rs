//! Isi notch yang terbuka.

use objc2::DefinedClass;

use super::*;
use crate::features::lyrics;
use crate::features::lyrics::Content;
use crate::features::shelf::strip::has_tabs;
use crate::notch::displays::Place;
use crate::notch::geometry::{
    Body, Columns, InWindow, Layout, NOTE_HEIGHT, PAD_RADII, Rect, Tab, shelf,
};
use crate::settings::{Backdrop, Preview, Settings, Source};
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
        let tabs = has_tabs(settings, self.shelf.is_empty());
        let hud = settings.hud_open && self.hud.is_active(now);
        let battery = self.battery.get().battery();
        let lyrics = state.playback().map(|_| state.lyrics);
        self.header
            .show(text, settings, tab, lyrics, battery, mouse, tabs, hud);
        let corners = |layout| Layout {
            big_corners: settings.big_corners,
            ..layout
        };
        let target = self.view.ivars().target.get();
        self.shelf.show(tab == Tab::Shelf, text, target);
        let style = |columns: Columns| {
            open_style(
                settings,
                columns.lyrics_width(),
                reduce_motion,
                place.pixels,
            )
        };
        if tab == Tab::Shelf {
            let columns = Columns::new(place.notch, settings.sizes(), false, false);
            self.calendar.hide();
            self.mirror.hide();
            self.player.show_message("", "");
            self.open_lyrics
                .show(&style(columns), &Content::default(), 0.0);
            self.show_pads(place, settings, shelf(place.notch).map(Some));
            return corners(Layout::open(place.notch, Body::Shelf, columns, 0.0));
        }
        let columns = self.show_columns(place, settings, text);
        let style = style(columns);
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
            (NOTE_HEIGHT, state.lyrics.note(text))
        } else {
            (0.0, "")
        };
        self.open_lyrics.show(&style, &content, progress);

        self.player.set_tint(settings.tint);
        if let Some(song) = song {
            if columns.sizes.style.is_some() {
                self.player
                    .show(text, settings, song, note, reduce_motion, mouse);
            } else {
                self.player.show_message("", note);
            }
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
        self.show_pads(place, settings, [self.player.pad(), columns.calendar]);
        let message = if columns.calendar.or(columns.mirror).is_some() {
            Body::Columns
        } else {
            Body::Message
        };
        let body = song.map_or(message, |song| Body::Player {
            playing: song.playing,
        });
        corners(Layout::open(place.notch, body, columns, height))
    }

    /// Latar di belakang setiap objek, di tema yang hanya gelap di belakangnya. `body` adalah latar
    /// di bawah baris tombol teratas.
    fn show_pads(&self, place: &Place, settings: &Settings, body: [Option<Rect>; 2]) {
        let shown = settings.backdrop == Backdrop::Objects;
        let areas = self.header.pads().into_iter().chain(body);
        change(None, || {
            for (layer, area) in self.home_pads.iter().zip(areas) {
                let area = area.filter(|_| shown);
                layer.setHidden(area.is_none());
                if let Some(area) = area {
                    layer.setFrame(area.in_window(place.window.size));
                    layer.setCornerRadius(PAD_RADII.0);
                }
            }
        });
    }

    /// Kalender dan cermin di samping pemutar.
    pub(super) fn show_columns(
        &self,
        place: &Place,
        settings: &Settings,
        text: &'static Strings,
    ) -> Columns {
        let window = place.window.size;
        let mirror = self.mirror.follow(settings.mirror);
        let columns = Columns::new(place.notch, settings.sizes(), settings.calendar, mirror);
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
