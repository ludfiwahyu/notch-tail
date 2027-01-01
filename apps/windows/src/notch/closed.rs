//! Isi notch yang tertutup.

use std::time::Duration;

use notch_tail_core::features::music::sync::State;
use notch_tail_core::notch::geometry::{
    Below, Block, CLOSED_LYRICS_WIDTH, Lane, Layout, Sides, closed_lyrics_width, lane_width,
    widest_lane,
};
use windows::core::Result;

use super::*;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::view::Lettering;
use crate::features::lyrics::{self, Content, split};
use crate::settings::{PeekStyle, Preview};

impl Notch {
    /// Susunannya, dan apakah ada lirik di dalamnya.
    pub(super) fn show_closed(&mut self, tick: &Tick) -> Result<(Layout, bool)> {
        let &Tick {
            state,
            settings,
            place,
            preview,
            now,
            ..
        } = tick;
        let sampled = preview == Some(Preview::Closed);
        let song = state.playback();
        let playing = song.is_some_and(|song| song.playing);
        let delay = Duration::from_secs_f64(settings.pause_delay);
        let active = self.playing.update(playing, delay, now) && song.is_some() || sampled;
        let song = if active && settings.closed_song {
            Sides::Song
        } else {
            Sides::Empty
        };
        let (sides, below) = if active && settings.closed_lyrics {
            self.show_closed_lyrics(tick, song)?
        } else {
            (song, Below::Nothing)
        };
        let singing = (sides, below) != (song, Below::Nothing);
        Ok((Layout::closed(place.notch, sides, below), singing))
    }

    /// Lirik di bawah atau di samping notch. `song` adalah isi samping notch tanpa lirik.
    fn show_closed_lyrics(&mut self, tick: &Tick, song: Sides) -> Result<(Sides, Below)> {
        let &Tick {
            state,
            settings,
            place,
            preview,
            reduce_motion: still,
            now,
        } = tick;
        let beside = settings.closed_place == PeekStyle::Beside;
        let next_lines = if beside {
            1
        } else {
            settings.closed_next_lines
        };
        let (mut content, progress) = lyrics::now(state, settings, next_lines, still);
        if preview == Some(Preview::Closed) && content.lines.is_empty() {
            content = lyrics::sample(settings, next_lines);
        }
        let singing = !content.lines.is_empty();
        let size = settings.closed_font_size;
        let style =
            |width, next_lines| Style::new(settings, size, width, next_lines, still, place.pixels);
        let (writer, current_view, next_view) =
            (&self.writer, &mut self.closed_lyrics, &mut self.closed_next);
        let (sides, below) = if beside {
            let song = song == Sides::Song;
            let room = widest_lane(place.notch, song, None);
            let style = style(room, 0);
            let (current, next) = split(content);
            let lettering = Lettering::new(style.clone(), settings);
            self.dirty |= current_view.show(writer, &lettering, &current, progress, now)?;
            let lettering = Lettering::new(style.for_next(), settings);
            self.dirty |= next_view.show(writer, &lettering, &next, 0.0, now)?;
            let widest = current_view.widest().max(next_view.widest());
            let lane = Lane {
                width: lane_width(widest, room),
                height: style.height(current.pinyin, current.meaning),
                song,
            };
            (Sides::Lyrics(lane), Below::Nothing)
        } else {
            let style = style(CLOSED_LYRICS_WIDTH, next_lines);
            let lettering = Lettering::new(style.clone(), settings);
            let nothing = Content::default();
            self.dirty |= current_view.show(writer, &lettering, &content, progress, now)?;
            self.dirty |= next_view.show(writer, &lettering, &nothing, 0.0, now)?;
            let block = Block {
                width: closed_lyrics_width(current_view.widest()),
                height: style.height(content.pinyin, content.meaning),
            };
            (song, Below::Lyrics(block))
        };
        if self.singing.update(singing, lyrics::GAP_DELAY, now) {
            Ok((sides, below))
        } else {
            Ok((song, Below::Nothing))
        }
    }
}

/// Lagu yang judulnya berganti membuat lebar liriknya dihitung dari awal.
pub(super) fn song_id(state: &State) -> &str {
    state.playback().map_or("", |song| &song.track.id)
}
