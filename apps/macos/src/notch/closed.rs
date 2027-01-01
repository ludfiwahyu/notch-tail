//! Isi notch yang tertutup.

use super::*;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::{self, Content, split};
use crate::features::music::peek;
use crate::notch::geometry::{
    Below, Block, CLOSED_LYRICS_WIDTH, Lane, Layout, Meter, Sides, Size, closed_lyrics_width,
    lane_width, widest_lane,
};
use crate::settings::{PeekStyle, Preview};

impl Notch {
    /// Mengembalikan juga ukuran notch yang tertutup, yang lebih tinggi bila ada isi di bawahnya.
    pub(super) fn show_closed(&self, tick: &Tick, active: bool) -> (Layout, Size) {
        let &Tick {
            state,
            settings,
            place,
            now,
            ..
        } = tick;
        let sampled = tick.preview == Some(Preview::Closed);
        let (playing, active) = (active, active || sampled);
        let song = if settings.face && !playing && !tick.hidden {
            Sides::Face
        } else if active && settings.closed_song {
            Sides::Song
        } else {
            Sides::Empty
        };
        let (sides, below) = if active && settings.shows_closed_lyrics() {
            self.show_closed_lyrics(tick, song)
        } else {
            (song, Below::Nothing)
        };
        let title = self.peek.is_active(now) && state.playback().is_some() && !tick.hidden;
        let (sides, below) = if self.notice.is_active(now) {
            (Sides::Notice, below)
        } else if self.hud.is_active(now) {
            match settings.hud_style {
                PeekStyle::Below => (sides, Below::Row),
                PeekStyle::Beside => (Sides::Hud, below),
            }
        } else if title {
            match settings.peek_style {
                PeekStyle::Below => (sides, Below::Row),
                PeekStyle::Beside if song == Sides::Song => (Sides::Title, below),
                PeekStyle::Beside => (sides, below),
            }
        } else {
            (sides, below)
        };
        // Isi di bawah notch tidak boleh tertutup notch asli yang lebih tinggi.
        let closed = if below != Below::Nothing && place.has_notch {
            place.notch
        } else {
            place.closed
        };
        (Layout::closed(closed, sides, below), closed)
    }

    /// Lirik di bawah atau di samping notch. `song` adalah isi samping notch tanpa lirik.
    fn show_closed_lyrics(&self, tick: &Tick, song: Sides) -> (Sides, Below) {
        let &Tick {
            state,
            settings,
            place,
            reduce_motion: still,
            now,
            ..
        } = tick;
        let beside = settings.closed_place == PeekStyle::Beside;
        let next_lines = if beside {
            1
        } else {
            settings.closed_next_lines
        };
        let (mut content, progress) = lyrics::now(state, settings, next_lines, still);
        if tick.preview == Some(Preview::Closed) && content.lines.is_empty() {
            content = lyrics::sample(settings, next_lines);
        }
        let singing = !content.lines.is_empty();
        let size = settings.closed_font_size;
        let style =
            |width, next_lines| Style::new(settings, size, width, next_lines, still, place.pixels);
        let (sides, below) = if beside {
            let song = song == Sides::Song;
            let room = widest_lane(place.closed, song, tick.icon);
            let style = style(room, 0);
            let (current, next) = split(content);
            self.closed_lyrics.show(&style, &current, progress);
            self.closed_next.show(&style.for_next(), &next, 0.0);
            let widest = self.closed_lyrics.widest().max(self.closed_next.widest());
            let lane = Lane {
                width: lane_width(widest, room),
                height: style.height(current.pinyin, current.meaning),
                song,
            };
            (Sides::Lyrics(lane), Below::Nothing)
        } else {
            let style = style(CLOSED_LYRICS_WIDTH, next_lines);
            self.closed_lyrics.show(&style, &content, progress);
            self.closed_next.show(&style, &Content::default(), 0.0);
            let block = Block {
                width: closed_lyrics_width(self.closed_lyrics.widest()),
                height: style.height(content.pinyin, content.meaning),
            };
            (song, Below::Lyrics(block))
        };
        if self.singing.update(singing, lyrics::GAP_DELAY, now) {
            (sides, below)
        } else {
            (song, Below::Nothing)
        }
    }

    /// Judul lagu dan HUD.
    pub(super) fn show_news(&self, look: Look, tick: &Tick) {
        let &Tick {
            state,
            settings,
            place,
            now,
            ..
        } = tick;
        let Look { layout, closed, .. } = look;
        let (window, animated) = (place.window.size, !tick.reduce_motion);
        let text = settings.language.strings();
        let hud = self.hud.is_active(now);
        let meter = if !hud {
            None
        } else if layout.open {
            let percentage = settings.hud_open_percentage;
            settings
                .hud_open
                .then(|| Meter::in_header(place.notch, percentage))
        } else if layout.sides == Sides::Hud {
            Some(Meter::beside(closed, settings.hud_percentage))
        } else if layout.below == Below::Row {
            Some(Meter::below(layout.row(), settings.hud_percentage))
        } else {
            None
        };
        self.hud
            .arrange(meter, window, settings, text, animated, now);
        let title = if layout.open || hud {
            None
        } else if layout.sides == Sides::Title {
            Some(peek::Place::Beside(closed))
        } else if layout.below == Below::Row {
            Some(peek::Place::Below(layout.row()))
        } else {
            None
        };
        let song = state.playback().map(|song| &song.track);
        self.peek.arrange(title, song, window, animated, now);
    }
}
