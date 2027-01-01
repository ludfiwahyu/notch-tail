//! Isi notch yang tertutup.

use super::*;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::{self, Content, split};
use crate::notch::geometry::{
    Below, Block, CLOSED_LYRICS_WIDTH, Lane, Layout, Sides, Size, closed_lyrics_width,
    inside_width, lane_width, widest_inside, widest_lane,
};
use crate::settings::{LyricPlace, Preview};
use notch_tail_core::notch::closed::{News, Song, announce, meter, song_sides, title_place};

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
        let song = Song {
            active,
            sampled,
            hidden: tick.hidden,
        };
        let lyrics = song.is_shown() && settings.shows_closed_lyrics();
        let song = song_sides(settings, song);
        let shown = if lyrics {
            self.show_closed_lyrics(tick, song)
        } else {
            (song, Below::Nothing)
        };
        let title = self.peek.is_active(now) && state.playback().is_some() && !tick.hidden;
        let news = News::first(self.notice.is_active(now), self.hud.is_active(now), title);
        let (sides, below) = announce(news, settings, song, shown);
        // Isi di bawah notch tidak boleh tertutup notch asli yang lebih tinggi.
        let closed = if below != Below::Nothing && place.has_notch {
            place.notch
        } else {
            place.closed
        };
        (Layout::closed(closed, sides, below), closed)
    }

    /// Lirik di bawah, di samping, atau di dalam notch. `song` adalah isi samping notch tanpa lirik.
    fn show_closed_lyrics(&self, tick: &Tick, song: Sides) -> (Sides, Below) {
        let &Tick {
            state,
            settings,
            place,
            reduce_motion: still,
            now,
            ..
        } = tick;
        let position = settings.closed_place.on(place.has_notch);
        let next_lines = if position == LyricPlace::Beside {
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
        let has_song = song == Sides::Song;
        let (sides, below) = if position == LyricPlace::Beside {
            let song = has_song;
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
            let is_inside = position == LyricPlace::Inside;
            let mut style = style(CLOSED_LYRICS_WIDTH, next_lines);
            let height = style.height(content.pinyin, content.meaning);
            if is_inside {
                style.max_width = widest_inside(place.closed, height, has_song, tick.icon);
            }
            self.closed_lyrics.show(&style, &content, progress);
            self.closed_next.show(&style, &Content::default(), 0.0);
            let widest = self.closed_lyrics.widest();
            if is_inside {
                let lane = Lane {
                    width: inside_width(place.closed, widest, style.max_width),
                    height,
                    song: has_song,
                };
                (Sides::Inside(lane), Below::Nothing)
            } else {
                let block = Block {
                    width: closed_lyrics_width(widest),
                    height,
                };
                (song, Below::Lyrics(block))
            }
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
        let meter = hud.then(|| meter(settings, layout, closed, place.notch));
        self.hud
            .arrange(meter.flatten(), window, settings, text, animated, now);
        let title = if hud {
            None
        } else {
            title_place(layout, closed)
        };
        let song = state.playback().map(|song| &song.track);
        self.peek.arrange(title, song, window, animated, now);
    }
}
