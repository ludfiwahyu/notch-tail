//! Isi notch yang terbuka.

use notch_tail_core::features::music::sync::Lyrics;
use notch_tail_core::notch::geometry::{
    Body, Columns, Header, Layout, NOTE_HEIGHT, OPEN_LYRICS_WIDTH, Rect,
};
use windows::core::Result;

use super::*;
use crate::components::button::{Button, ICON_SIZE, Ink, icons};
use crate::features::lyrics;
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::view::Lettering;
use crate::features::music::view::{GRAY, PlayerView};
use crate::settings::{MAX_NEXT_LINES, Preview, Roll, Settings};
use crate::utils::drawing::{Canvas, Font, Writer};

const MESSAGE: Font = Font::Regular(13.0);

/// Semua yang hanya tampil saat notch terbuka, kecuali sampul dan lirik.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub player: Option<PlayerView>,
    /// Tombol di samping notch asli.
    pub header: Vec<Button<Action>>,
    message: (Rect, &'static str),
    /// Keterangan di tempat lirik.
    note: (Rect, &'static str),
}

impl Home {
    pub fn buttons(&self) -> impl Iterator<Item = &Button<Action>> {
        let player = self.player.iter().flat_map(|player| &player.buttons);
        self.header.iter().chain(player)
    }

    pub fn draw(&self, canvas: &Canvas, writer: &Writer) -> Result<()> {
        if let Some(player) = &self.player {
            player.draw(canvas, writer)?;
        }
        for button in &self.header {
            button.draw(canvas, writer)?;
        }
        for ((rect, text), paint) in [(self.message, WHITE), (self.note, GRAY)] {
            if !text.is_empty() {
                let text = writer.cut(text, MESSAGE, rect.width)?;
                canvas.write_centered(&text, rect, paint);
            }
        }
        Ok(())
    }
}

impl Notch {
    pub(super) fn show_open(&mut self, tick: &Tick, mouse: Point) -> Result<(Layout, Home)> {
        let &Tick {
            state,
            settings,
            place,
            preview,
            reduce_motion,
            now,
        } = tick;
        let text = settings.language.strings();
        let song = state.playback();
        let style = open_style(settings, reduce_motion, place.pixels);
        let next_lines = settings.next_lines;
        let (mut content, progress) = lyrics::now(state, settings, next_lines, reduce_motion);
        let mut has_lyrics = song.is_some() && matches!(state.lyrics, Lyrics::Found(_));
        if preview == Some(Preview::Open) && content.lines.is_empty() {
            content = lyrics::sample(settings, next_lines);
            has_lyrics = true;
        }
        let (height, note) = if has_lyrics {
            (style.height(content.pinyin, content.meaning), "")
        } else if song.is_some() {
            (NOTE_HEIGHT, state.lyrics.note(text))
        } else {
            (0.0, "")
        };
        let lettering = Lettering::new(style, settings);
        self.dirty |= self
            .open_lyrics
            .show(&self.writer, &lettering, &content, progress, now)?;
        let body = song.map_or(Body::Message, |song| Body::Player {
            playing: song.playing,
        });
        let layout = Layout {
            big_corners: settings.big_corners,
            ..Layout::open(place.notch, body, height)
        };
        let columns = Columns::new(place.notch, false, false);
        let message = if song.is_some() {
            ""
        } else {
            text.nothing_playing
        };
        let (tint, accent, dragged) = (self.tint, self.accent, self.dragged);
        let home = Home {
            player: song.map(|song| {
                let column = columns.player;
                PlayerView::new(column, settings, song, tint, accent, dragged, mouse)
            }),
            header: header(place, song.map(|_| state.lyrics), mouse, dragged.is_some()),
            message: (columns.message(), message),
            note: (layout.note(), note),
        };
        Ok((layout, home))
    }
}

/// Tombol pengaturan, dan tombol yang mengambil ulang lirik bila ada lagu.
fn header(
    place: &Place,
    lyrics: Option<Lyrics>,
    mouse: Point,
    dragging: bool,
) -> Vec<Button<Action>> {
    let parts = Header::new(place.notch).with(false, true, false);
    let button = |rect: Rect, icon, ink, action| Button {
        rect,
        icon,
        size: ICON_SIZE,
        ink,
        action,
        hovered: !dragging && rect.contains(mouse),
    };
    let refetch = lyrics.map(|lyrics| {
        // Abu-abu selama liriknya sedang dicari.
        let ink = if lyrics == Lyrics::Searching {
            Ink::Gray
        } else {
            Ink::White
        };
        button(parts.refetch, icons::REFRESH, ink, Action::Refetch)
    });
    let gear = button(parts.gear, icons::SETTINGS, Ink::White, Action::Settings);
    refetch.into_iter().chain([gear]).collect()
}

fn open_style(settings: &Settings, still: bool, pixels: f64) -> Style {
    let (size, next_lines) = (settings.font_size, settings.next_lines);
    Style::new(settings, size, OPEN_LYRICS_WIDTH, next_lines, still, pixels)
}

/// Tinggi lirik paling banyak yang bisa dipilih di pengaturan.
pub fn tallest_lyrics() -> f64 {
    let common = notch_tail_core::settings::Settings {
        font_size: FONT_SIZES.1,
        next_lines: MAX_NEXT_LINES,
        roll: Roll::Up,
        smaller_next: false,
        ..Default::default()
    };
    let settings = Settings {
        common,
        ..Default::default()
    };
    open_style(&settings, false, 1.0).height(true, true)
}
