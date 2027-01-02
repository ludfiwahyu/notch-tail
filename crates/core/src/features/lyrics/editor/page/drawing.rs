//! Gambar jendela editor lirik.

use super::{Field, Page, Stop, Tab, Target, layout};
use crate::components::button::{self, Face, Look};
use crate::components::painter::{Icon, Painter};
use crate::components::{scroller, title_bar};
use crate::features::lyrics::editor::page::Action;
use crate::features::lyrics::editor::{Mark, Row};
use crate::notch::geometry::{Point, Rect, Size};
use crate::utils::drawing::{Font, Limit, Paint};
use crate::utils::palette::Palette;

const TITLE: Font = Font::Bold(13.0);
const SONG: Font = Font::Bold(15.0);
const TEXT: Font = Font::Regular(13.0);
const NOTE: Font = Font::Regular(12.0);
const DETAIL: Font = Font::Regular(11.0);
const LINE: Font = Font::Regular(15.0);
const PINYIN: Font = Font::Regular(11.5);

const RADIUS: f64 = 6.0;
const CARD_RADIUS: f64 = 9.0;
/// Titik di depan keterangan lirik yang sedang dibuka, dan jarak keterangannya.
const DOT: f64 = 8.0;
const DOT_GAP: f64 = 8.0;
/// Tanda putar dan waktunya, dari tepi kiri barisnya.
const PLAY: (f64, f64) = (11.0, 9.0);
const TIME_X: f64 = 27.0;
/// Jarak tulisan hasil pencarian dari tepi barisnya, dan tanda di depan yang sedang dibuka.
const RESULT_INSET: f64 = 10.0;
const CHECK: f64 = 11.0;
/// Jarak tulisan di daftar yang kosong dari tepinya.
const MARGIN: f64 = 20.0;

const ORANGE: Paint = Paint::new([0.93, 0.55, 0.13], 1.0);
const GREEN: Paint = Paint::new([0.2, 0.68, 0.36], 1.0);

impl Page {
    pub fn draw(&self, painter: &impl Painter, palette: &Palette) {
        let Size { width, height } = self.size;
        let text = self.text;
        painter.rounded(Rect::new(0.0, 0.0, width, height), 0.0, palette.page);
        if let Some(side) = self.layout.side {
            painter.rounded(Rect::new(0.0, 0.0, side, height), 0.0, palette.sidebar);
            let edge = Rect::new(side - 1.0, 0.0, 1.0, height);
            painter.rounded(edge, 0.0, palette.line);
        }
        let hovered = self.hovered();
        if let Some(close) = self.close_button() {
            let size = painter.measure(text.editor_title, TITLE, Limit::Nothing);
            let y = (title_bar::HEIGHT - size.height) / 2.0;
            let at = Point::new(layout::SIDE_MARGIN, y);
            painter.write(text.editor_title, TITLE, Limit::Nothing, at, palette.label);
            let is_closing = hovered == Some(Target::Close);
            title_bar::draw_close(painter, palette, close, is_closing);
        }

        self.draw_tabs(painter, palette, hovered);
        self.draw_search(painter, palette, hovered);
        self.draw_lyrics(painter, palette, hovered);
        for button in &self.layout.buttons {
            self.draw_button(painter, palette, button, button.area, hovered);
        }
    }

    fn draw_tabs(&self, painter: &impl Painter, palette: &Palette, hovered: Option<Target>) {
        let Some(areas) = self.tabs() else {
            return;
        };
        let names = [
            (Tab::Lyrics, self.text.lyrics),
            (Tab::Search, self.text.find_lyrics),
        ];
        for ((tab, name), area) in names.into_iter().zip(areas) {
            let focused = self.shows_focus && self.focus == Stop::Tab(tab);
            let look = Look {
                main: self.tab == tab,
                highlighted: focused || hovered == Some(Target::Tab(tab)),
                focused,
                ..Look::default()
            };
            button::draw(painter, palette, area, Face::Title(name, ""), look);
        }
    }

    fn draw_button(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        layout::Button {
            action,
            title,
            hint,
            ..
        }: &layout::Button,
        area: Rect,
        hovered: Option<Target>,
    ) {
        let action = *action;
        let face = match action {
            Action::PlayPause if self.shown.playing => Face::Icon(Icon::Pause, 12.0),
            Action::PlayPause => Face::Icon(Icon::Play, 12.0),
            Action::Undo => Face::Icon(Icon::Undo, 13.0),
            Action::Redo => Face::Icon(Icon::Redo, 13.0),
            Action::Delete => Face::Icon(Icon::Delete, 13.0),
            Action::Add if title.is_empty() => Face::Icon(Icon::More, 12.0),
            Action::PlayFrom(_) => Face::Named(Icon::Play, title),
            _ => Face::Title(title, hint),
        };
        let focused = self.shows_focus && self.focus == Stop::Button(action);
        let look = Look {
            main: action == Action::Save,
            disabled: !self.is_enabled(action),
            highlighted: focused || hovered == Some(Target::Button(action)),
            focused,
        };
        button::draw(painter, palette, area, face, look);
    }

    fn draw_frame(&self, painter: &impl Painter, palette: &Palette, field: Field) {
        let Some(area) = self.frame(field) else {
            return;
        };
        painter.rounded(area, RADIUS, palette.field);
        let (width, paint) = if self.focus == Stop::Field(field) {
            (1.5, palette.accent)
        } else {
            (1.0, palette.line)
        };
        painter.bordered(area, RADIUS, width, paint);
    }

    // Kolom pencarian.

    fn draw_search(&self, painter: &impl Painter, palette: &Palette, hovered: Option<Target>) {
        let Some(search) = &self.layout.search else {
            return;
        };
        let names = [self.text.song_title, self.text.artist];
        for (name, at) in names.into_iter().zip(search.captions) {
            painter.write(name, DETAIL, Limit::Nothing, at, palette.secondary);
        }
        for field in [Field::Title, Field::Artist] {
            self.draw_frame(painter, palette, field);
        }
        let status = &self.shown.search_status;
        note(painter, status, DETAIL, search.status, palette.secondary);

        let (area, list) = (search.results, self.results());
        painter.rounded(area, RADIUS, palette.field);
        let bar = self.results_bar();
        let right = bar.map_or(list.x + list.width, |bar| bar.x);
        painter.within(list, &mut || {
            let first = (self.results_offset / layout::RESULT) as usize;
            let count = (list.height / layout::RESULT) as usize + 2;
            let rows = self.shown.results.iter().enumerate();
            for (index, row) in rows.skip(first).take(count) {
                let y = list.y + index as f64 * layout::RESULT - self.results_offset;
                let area = Rect::new(list.x, y, right - list.x, layout::RESULT);
                let is_hovered = hovered == Some(Target::Result(index));
                self.draw_result(painter, palette, index, row, area, is_hovered);
            }
        });
        painter.bordered(area, RADIUS, 1.0, palette.line);
        if let Some(bar) = bar {
            let is = |target| target == Some(Target::ResultsBar);
            scroller::draw(painter, palette, bar, is(self.held) || is(hovered));
        }
        if self.shows_focus && self.focus == Stop::Results {
            button::ring(painter, palette, area, RADIUS);
        }
    }

    fn draw_result(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        index: usize,
        Row { title, details }: &Row,
        area: Rect,
        is_hovered: bool,
    ) {
        let inside = shrunk(area, 3.0, 2.0);
        let is_open = self.shown.open == Some(index);
        let (label, secondary) = if is_open {
            painter.rounded(inside, button::RADIUS, palette.accent);
            (palette.on_accent, palette.on_accent.faded(0.8))
        } else {
            // Yang terakhir dipilih, tetapi liriknya belum atau tidak bisa dibuka.
            if self.shown.chosen == Some(index) {
                painter.rounded(inside, button::RADIUS, palette.control);
            }
            if is_hovered {
                painter.rounded(inside, button::RADIUS, palette.hovered);
            }
            (palette.label, palette.secondary)
        };
        let mut left = area.x + RESULT_INSET;
        if is_open {
            let mark = Rect::new(left, area.y, CHECK, area.height);
            painter.icon(Icon::Check, CHECK, mark, label);
            left += CHECK + RADIUS;
        }
        let limit = Limit::Cut(area.x + area.width - RESULT_INSET - left);
        let texts = [(title, TEXT, label), (details, DETAIL, secondary)];
        let heights = texts.map(|(text, font, _)| painter.measure(text, font, limit).height);
        let mut y = area.y + (layout::RESULT - heights.iter().sum::<f64>()) / 2.0;
        for ((text, font, paint), height) in texts.into_iter().zip(heights) {
            painter.write(text, font, limit, Point::new(left, y), paint);
            y += height;
        }
    }

    // Kolom liriknya.

    fn draw_lyrics(&self, painter: &impl Painter, palette: &Palette, hovered: Option<Target>) {
        let Some(lyrics) = &self.layout.lyrics else {
            return;
        };
        self.draw_song(painter, palette, lyrics.song);
        self.draw_opened(painter, palette, lyrics.opened);
        let position = &self.shown.position;
        painter.write_centered(position, TEXT, lyrics.position, palette.label);

        painter.rounded(lyrics.group, RADIUS + 2.0, palette.card);
        painter.bordered(lyrics.group, RADIUS + 2.0, 1.0, palette.line);
        name(painter, palette, self.text.all_lines, lyrics.name);
        let shifted = layout::seconds(self.text, self.shown.shifted);
        let shifted = format!("{shifted} {}", self.text.seconds);
        let paint = if self.shown.shifted == 0 {
            palette.secondary
        } else {
            palette.label
        };
        painter.write_centered(&shifted, TEXT, lyrics.total, paint);

        let list = lyrics.list;
        for y in [list.y - 1.0, list.y + list.height] {
            let edge = Rect::new(list.x, y, list.width, 1.0);
            painter.rounded(edge, 0.0, palette.line);
        }
        if self.shown.verses.is_empty() && self.shown.has_song {
            self.draw_empty(painter, palette, list);
        }
        painter.within(list, &mut || {
            for index in 0..self.shown.verses.len() {
                let area = self.line(index);
                if area.y + area.height < list.y || area.y > list.y + list.height {
                    continue;
                }
                self.draw_line(painter, palette, index, area, hovered);
            }
        });
        if let Some(bar) = self.lines_bar() {
            let is = |target| target == Some(Target::LinesBar);
            scroller::draw(painter, palette, bar, is(self.held) || is(hovered));
        }
        if self.shows_focus && self.focus == Stop::Lines {
            button::ring(painter, palette, list, 0.0);
        }
        if let Some(area) = self.follow_button() {
            painter.rounded(area, button::RADIUS, palette.list);
            let look = Look {
                highlighted: hovered == Some(Target::Follow),
                ..Look::default()
            };
            let face = Face::Title(self.text.current_line, "");
            button::draw(painter, palette, area, face, look);
            painter.bordered(area, button::RADIUS, 1.0, palette.line);
        }
        let status = &self.shown.status;
        note(painter, status, NOTE, lyrics.status, palette.secondary);
    }

    /// Durasinya tetap terbaca bila nama lagunya terlalu panjang.
    fn draw_song(&self, painter: &impl Painter, palette: &Palette, area: Rect) {
        let (song, duration) = (&self.shown.song, &self.shown.duration);
        let size = painter.measure(duration, TEXT, Limit::Nothing);
        let limit = Limit::Cut(area.width - size.width - layout::SPACING);
        let named = painter.measure(song, SONG, limit);
        let at = |x, height| Point::new(x, area.y + (area.height - height) / 2.0);
        painter.write(song, SONG, limit, at(area.x, named.height), palette.label);
        let at = at(area.x + named.width + layout::SPACING, size.height);
        painter.write(duration, TEXT, Limit::Nothing, at, palette.secondary);
    }

    /// Lirik mana yang sedang dibuka, dengan titik yang warnanya menandai sudah tersimpan atau belum.
    fn draw_opened(&self, painter: &impl Painter, palette: &Palette, area: Rect) {
        if self.shown.opened.is_empty() {
            return;
        }
        let paint = match self.shown.mark {
            Mark::Nothing => palette.disabled,
            Mark::Saved => GREEN.visible_on(palette.page),
            Mark::Unsaved => ORANGE.visible_on(palette.page),
            Mark::Busy => palette.accent,
        };
        let y = area.y + (area.height - DOT) / 2.0;
        painter.rounded(Rect::new(area.x, y, DOT, DOT), DOT / 2.0, paint);
        let left = DOT + DOT_GAP;
        let area = Rect::new(area.x + left, area.y, area.width - left, area.height);
        let opened = format!("{} {}", self.text.in_editor, self.shown.opened);
        note(painter, &opened, TEXT, area, palette.label);
    }

    fn draw_empty(&self, painter: &impl Painter, palette: &Palette, list: Rect) {
        let limit = Limit::Wrap(list.width - 2.0 * MARGIN);
        let text = self.text.empty_editor;
        let size = painter.measure(text, TEXT, limit);
        let x = list.x + (list.width - size.width) / 2.0;
        let y = list.y + list.height / 2.0 - size.height - layout::SPACING;
        painter.write(text, TEXT, limit, Point::new(x, y), palette.secondary);
    }

    fn draw_line(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        index: usize,
        area: Rect,
        hovered: Option<Target>,
    ) {
        let inside = shrunk(area, 0.0, 1.0);
        let is_selected = self.card.is_some() && self.shown.selected == Some(index);
        let is_hovered = [Target::Time(index), Target::Line(index)]
            .map(Some)
            .contains(&hovered);
        let radius = if is_selected { CARD_RADIUS } else { RADIUS };
        if is_selected {
            painter.rounded(inside, radius, palette.card);
        } else if is_hovered {
            painter.rounded(inside, radius, palette.hovered);
        }
        if self.shown.current == Some(index) {
            let tint = palette.accent.faded(0.2 * self.faint);
            painter.rounded(inside, radius, tint);
            let bar = Rect::new(area.x, area.y + 6.0, 3.0, area.height - 12.0);
            painter.rounded(bar, 1.5, palette.accent.faded(self.faint));
        }
        if is_selected {
            painter.bordered(inside, radius, 1.0, palette.accent.faded(0.7));
            self.draw_card(painter, palette, index, area, hovered);
            return;
        }

        let verse = &self.shown.verses[index];
        // Kredit dan terjemahan di waktu yang sama tidak tampil di notch.
        let is_hidden = !verse.is_shown && verse.time.is_some();
        let paint = if is_hidden {
            palette.disabled
        } else if verse.text.is_empty() {
            palette.secondary
        } else {
            palette.label
        };
        let text = if verse.text.is_empty() {
            self.text.gap
        } else {
            &verse.text
        };
        let x = area.x + layout::TIME + layout::TEXT_INSET;
        let limit = Limit::Cut(area.x + area.width - layout::TEXT_INSET - x);
        let pinyin = verse.pinyin.as_deref();
        let height = painter.measure(text, LINE, limit).height;
        let below = pinyin.map_or(0.0, |pinyin| painter.measure(pinyin, PINYIN, limit).height);
        let y = area.y + (area.height - height - below) / 2.0;
        let paint = paint.faded(self.faint);
        painter.write(text, LINE, limit, Point::new(x, y), paint);
        if let Some(pinyin) = pinyin {
            let at = Point::new(x, y + height);
            let paint = palette.secondary.faded(self.faint);
            painter.write(pinyin, PINYIN, limit, at, paint);
        }
        self.draw_time(
            painter,
            palette,
            index,
            Rect {
                width: layout::TIME,
                ..area
            },
            hovered,
        );
    }

    /// Waktu barisnya. Di bawah kursor ada tanda bahwa lagunya bisa diputar dari sana.
    fn draw_time(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        index: usize,
        area: Rect,
        hovered: Option<Target>,
    ) {
        let verse = &self.shown.verses[index];
        let time = verse.time.map_or("--:--".into(), |time| {
            let (minutes, tenths) = (time / 60_000, time % 60_000 / 100);
            format!("{minutes}:{:02}.{}", tenths / 10, tenths % 10)
        });
        let is_playable = self.shown.is_current && verse.time.is_some();
        let over_time = is_playable && hovered == Some(Target::Time(index));
        let paint = if over_time {
            palette.accent
        } else if verse.is_early {
            // Urutannya tidak cocok dengan waktunya.
            ORANGE.visible_on(palette.page)
        } else if verse.is_shown {
            palette.secondary
        } else {
            palette.disabled
        };
        let paint = paint.faded(self.faint);
        if over_time || is_playable && hovered == Some(Target::Line(index)) {
            let mark = Rect::new(area.x + PLAY.0, area.y, PLAY.1, area.height);
            painter.icon(Icon::Play, PLAY.1, mark, paint);
        }
        let size = painter.measure(&time, NOTE, Limit::Nothing);
        let y = area.y + (area.height - size.height) / 2.0;
        let at = Point::new(area.x + TIME_X, y);
        painter.write(&time, NOTE, Limit::Nothing, at, paint);
    }

    fn draw_card(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        index: usize,
        area: Rect,
        hovered: Option<Target>,
    ) {
        let Some(card) = &self.card else {
            return;
        };
        let origin = Point::new(area.x, area.y);
        let at = |area: Rect| layout::moved(area, origin);
        let frame = at(card.frame);
        let verse = &self.shown.verses[index];
        self.draw_time(
            painter,
            palette,
            index,
            Rect {
                x: area.x,
                width: layout::TIME,
                ..frame
            },
            hovered,
        );
        self.draw_frame(painter, palette, Field::Line);
        // Di bawah kotak teksnya, yang disembunyikan selama daftarnya bergerak.
        let limit = Limit::Cut(frame.width - 2.0 * layout::TEXT_INSET);
        let height = painter.measure(&verse.text, LINE, limit).height;
        let y = frame.y + (frame.height - height) / 2.0;
        let text = Point::new(frame.x + layout::TEXT_INSET, y);
        painter.write(&verse.text, LINE, limit, text, palette.label);
        if let (Some(area), Some(pinyin)) = (card.pinyin.map(at), &verse.pinyin) {
            let limit = Limit::Cut(area.width);
            let at = Point::new(area.x, area.y);
            painter.write(pinyin, PINYIN, limit, at, palette.secondary);
        }
        name(painter, palette, self.text.this_line, at(card.name));
        for button in &card.buttons {
            self.draw_button(painter, palette, button, at(button.area), hovered);
        }
    }
}

fn shrunk(area: Rect, side: f64, above: f64) -> Rect {
    Rect::new(
        area.x + side,
        area.y + above,
        area.width - 2.0 * side,
        area.height - 2.0 * above,
    )
}

/// Nama kelompok tombol di sampingnya.
fn name(painter: &impl Painter, palette: &Palette, text: &str, area: Rect) {
    let limit = Limit::Nothing;
    let height = painter.measure(text, layout::LABEL, limit).height;
    let at = Point::new(area.x, area.y + (area.height - height) / 2.0);
    painter.write(text, layout::LABEL, limit, at, palette.label);
}

/// Kabar yang dilipat menjadi paling banyak dua baris di tengah `area`.
fn note(painter: &impl Painter, text: &str, font: Font, area: Rect, paint: Paint) {
    let limit = Limit::Wrap(area.width);
    let height = painter.measure(text, font, limit).height;
    let room = Rect::new(area.x, area.y - 2.0, area.width, area.height + 4.0);
    let y = (area.y + (area.height - height) / 2.0).max(room.y);
    painter.within(room, &mut || {
        painter.write(text, font, limit, Point::new(area.x, y), paint);
    });
}
