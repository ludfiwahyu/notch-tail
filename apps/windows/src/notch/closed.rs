//! Isi notch yang tertutup.

use std::time::Duration;

use notch_tail_core::notch::closed::{News, Song, announce, meter, song_sides, title_place};
use notch_tail_core::notch::geometry::{
    Below, Block, CLOSED_LYRICS_WIDTH, Lane, Layout, Sides, closed_lyrics_width, inside_width,
    lane_width, notice_sides, widest_inside, widest_lane,
};
use windows::core::Result;

use super::*;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::{self, Content, split};
use crate::settings::{LyricPlace, Preview};

impl Notch {
    pub(super) fn show_closed(&mut self, tick: &Tick) -> Result<Layout> {
        let &Tick {
            state,
            settings,
            place,
            preview,
            now,
            ..
        } = tick;
        let playback = state.playback();
        let playing = playback.is_some_and(|song| song.playing);
        let delay = Duration::from_secs_f64(settings.pause_delay);
        let song = Song {
            active: self.playing.update(playing, delay, now) && playback.is_some(),
            sampled: preview == Some(Preview::Closed),
            hidden: false,
        };
        let lyrics = song.is_shown() && settings.shows_closed_lyrics();
        let song = song_sides(settings, song);
        let shown = if lyrics {
            self.show_closed_lyrics(tick, song)?
        } else {
            (song, Below::Nothing)
        };
        let title = self.peek.is_active(now) && playback.is_some();
        let news = News::first(
            self.notice.is_active(now),
            self.is_showing_level(now),
            title,
        );
        let (sides, below) = announce(news, settings, song, shown);
        Ok(Layout::closed(place.closed, sides, below))
    }

    /// Kabar baterai, HUD, dan judul lagu yang baru diputar.
    pub(super) fn show_news(&mut self, layout: Layout, tick: &Tick) -> Result<()> {
        let &Tick {
            state,
            settings,
            place,
            reduce_motion,
            now,
            ..
        } = tick;
        let animated = !reduce_motion;
        let noticed = layout.sides == Sides::Notice;
        let sides = notice_sides(place.closed);
        self.dirty |= self.notice.arrange(noticed, sides, animated, now);
        let hud = self.is_showing_level(now);
        let meter = hud.then(|| meter(settings, layout, place.closed, place.notch));
        let dragged = self.dragged.filter(|(slider, _)| *slider == Slider::Level);
        let dragged = dragged.map(|(_, percent)| percent);
        let accent = settings.accent.map_or(self.accent, Paint::from);
        self.dirty |= self
            .hud
            .arrange(meter.flatten(), dragged, settings, accent, animated, now);
        let title = if hud {
            None
        } else {
            title_place(layout, place.closed)
        };
        let song = state.playback().map(|song| &song.track);
        self.dirty |= self
            .peek
            .arrange(&self.writer, title, song, animated, now)?;
        Ok(())
    }

    /// Lirik di bawah, di samping, atau di dalam notch. `song` adalah isi samping notch tanpa lirik.
    fn show_closed_lyrics(&mut self, tick: &Tick, song: Sides) -> Result<(Sides, Below)> {
        let &Tick {
            state,
            settings,
            place,
            preview,
            reduce_motion: still,
            now,
        } = tick;
        let position = settings.closed_place;
        let next_lines = if position == LyricPlace::Beside {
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
        let has_song = song == Sides::Song;
        let (sides, below) = if position == LyricPlace::Beside {
            let song = has_song;
            let room = widest_lane(place.closed, song, None);
            let style = style(room, 0);
            let (current, next) = split(content);
            self.dirty |= current_view.show(writer, &style, &current, progress, now)?;
            self.dirty |= next_view.show(writer, &style.for_next(), &next, 0.0, now)?;
            let widest = current_view.widest().max(next_view.widest());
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
                style.max_width = widest_inside(place.closed, height, has_song, None);
            }
            let nothing = Content::default();
            self.dirty |= current_view.show(writer, &style, &content, progress, now)?;
            self.dirty |= next_view.show(writer, &style, &nothing, 0.0, now)?;
            let widest = current_view.widest();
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
            Ok((sides, below))
        } else {
            Ok((song, Below::Nothing))
        }
    }
}
