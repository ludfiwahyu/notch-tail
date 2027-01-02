//! Isi notch yang terbuka.

use notch_tail_core::features::music::sync::Lyrics;
use notch_tail_core::features::shelf::strip::has_tabs;
use notch_tail_core::notch::geometry::{
    Body, Columns, Header, Layout, NOTE_HEIGHT, OPEN_LYRICS_WIDTH, Rect, pad, shelf,
};
use windows::core::Result;

use super::*;
use crate::components::button::{Button, ICON_SIZE, Ink, icons};
use crate::features::lyrics::layout::Style;
use crate::features::lyrics::{self, Content};
use crate::features::music::view::{GRAY, PlayerView, Touch};
use crate::features::shelf::view;
use crate::settings::{MAX_NEXT_LINES, Preview, Roll, Settings};
use crate::utils::animation::SMOOTH;
use crate::utils::drawing::{Canvas, Font, Writer};

const MESSAGE: Font = Font::Regular(13.0);
const TABS: [(Tab, char); 2] = [(Tab::Player, icons::HOME), (Tab::Shelf, icons::SHELF)];

/// Semua yang hanya tampil saat notch terbuka, kecuali sampul dan lirik.
#[derive(Clone, Debug, PartialEq)]
pub struct Home {
    pub player: Option<PlayerView>,
    /// Pemutar dan rak. Kosong bila pilihannya tidak tampil.
    pub tabs: Vec<Button<Action>>,
    pub shelf: Option<view::Scene>,
    /// Tombol di samping notch asli.
    pub header: Vec<Button<Action>>,
    /// Baterai di tepi kanannya.
    pub battery: Option<(Rect, battery::Picture)>,
    pub mirror: Option<mirror::Tile>,
    message: (Rect, &'static str),
    /// Keterangan di tempat lirik.
    note: (Rect, &'static str),
}

impl Home {
    pub fn buttons(&self) -> impl Iterator<Item = &Button<Action>> {
        let player = self.player.iter().flat_map(|player| &player.buttons);
        self.tabs.iter().chain(&self.header).chain(player)
    }

    /// Judul dan artis beserta tempatnya. Kosong bila tidak ada lagu, atau tidak ada di tema
    /// pemutarnya.
    pub fn titles(&self) -> &[(Rect, String)] {
        self.player.as_ref().map_or(&[], |player| &player.titles)
    }

    /// Latar di belakang setiap objeknya, untuk tema yang hanya gelap di belakang objek.
    pub fn pads(&self) -> impl Iterator<Item = Rect> {
        let areas = |buttons: &[Button<Action>]| -> Vec<Rect> {
            buttons.iter().map(|button| button.rect).collect()
        };
        let battery = self.battery.map(|(area, _)| area);
        let header = areas(&self.header).into_iter().chain(battery);
        let rows = [
            pad(areas(&self.tabs)),
            pad(header),
            self.player.as_ref().map(|player| player.pad),
        ];
        let shelf = self
            .shelf
            .iter()
            .flat_map(|shelf| [shelf.tile, shelf.panel]);
        rows.into_iter().flatten().chain(shelf)
    }

    /// `reflection` adalah gambar terakhir dari kamera.
    pub fn draw(
        &self,
        canvas: &Canvas,
        writer: &Writer,
        reflection: Option<&ID2D1Bitmap1>,
    ) -> Result<()> {
        if let Some(player) = &self.player {
            player.draw(canvas, writer)?;
        }
        for button in self.tabs.iter().chain(&self.header) {
            button.draw(canvas, writer)?;
        }
        if let Some((area, picture)) = self.battery {
            picture.draw(canvas, writer, area, 1.0)?;
        }
        if let Some(mirror) = &self.mirror {
            mirror.draw(canvas, writer, reflection)?;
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
        let tabs = self.show_tabs(tick);
        if self.tab == Tab::Shelf {
            return self.show_shelf(tick, mouse, tabs);
        }
        let song = state.playback();
        let mirror = self.mirror.follow(settings.mirror);
        if self.mirror.camera().is_none() {
            self.reflection = None;
        }
        let columns = Columns::new(place.notch, settings.sizes(), false, mirror);
        let style = open_style(
            settings,
            columns.lyrics_width(),
            reduce_motion,
            place.pixels,
        );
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
        self.dirty |= self
            .open_lyrics
            .show(&self.writer, &style, &content, progress, now)?;
        let message = if columns.mirror.is_some() {
            Body::Columns
        } else {
            Body::Message
        };
        let body = song.map_or(message, |song| Body::Player {
            playing: song.playing,
        });
        let layout = Layout {
            big_corners: settings.big_corners,
            ..Layout::open(place.notch, body, columns, height)
        };
        let touch = Touch {
            mouse,
            dragged: self.dragged,
            volume_open: self.volume_open,
        };
        let message = if song.is_some() {
            ""
        } else {
            text.nothing_playing
        };
        let (header, battery) = self.show_header(tick, song.map(|_| state.lyrics), touch);
        let (tint, accent) = (self.tint, self.accent);
        let home = Home {
            player: song
                .filter(|_| columns.sizes.style.is_some())
                .map(|song| PlayerView::new(columns.parts(), settings, song, tint, accent, touch)),
            tabs,
            shelf: None,
            header,
            battery,
            mirror: columns.mirror.map(|area| {
                let denied = self.mirror.is_denied();
                mirror::Tile::new(area, settings.round_mirror, denied, text)
            }),
            message: (columns.message(), message),
            note: (layout.note(), note),
        };
        for (title, (area, text)) in self.titles.iter_mut().zip(home.titles()) {
            self.dirty |= title.set(&self.writer, text, *area, reduce_motion, now)?;
        }
        Ok((layout, home))
    }

    /// Tombol dan baterai di kanan atas. HUD menggantikan semuanya.
    fn show_header(
        &self,
        tick: &Tick,
        lyrics: Option<Lyrics>,
        touch: Touch,
    ) -> (Vec<Button<Action>>, Option<(Rect, battery::Picture)>) {
        let settings = tick.settings;
        if settings.hud_open && self.is_showing_level(tick.now) {
            return (Vec::new(), None);
        }
        let battery = self.battery.battery().filter(|_| settings.battery);
        let parts =
            Header::new(tick.place.notch).with(battery.is_some(), settings.gear, settings.mirror);
        let battery = battery.map(|battery| {
            let picture = battery::Picture {
                battery,
                percentage: settings.battery_percentage,
                icons: settings.power_icons,
            };
            (parts.battery, picture)
        });
        (header(parts, settings, lyrics, touch), battery)
    }

    /// Pilihan pemutar dan rak di kiri atas.
    fn show_tabs(&mut self, tick: &Tick) -> Vec<Button<Action>> {
        if !has_tabs(tick.settings, self.shelf.is_empty()) {
            return Vec::new();
        }
        let areas = Header::new(tick.place.notch).tabs;
        let mark = areas[self.tab as usize];
        // Latarnya baru bergeser setelah pernah tampil.
        let appeared = self.tab_mark.target() != Rect::default();
        let curve = Curve::Spring(SMOOTH).when(appeared && !tick.reduce_motion);
        self.tab_mark.go(mark, curve, tick.now);
        let tabs = TABS.iter().zip(areas).map(|(&(tab, icon), rect)| Button {
            rect,
            icon,
            size: ICON_SIZE,
            ink: if tab == self.tab {
                Ink::White
            } else {
                Ink::Dim
            },
            action: Action::Tab(tab),
            hovered: false,
        });
        tabs.collect()
    }

    fn show_shelf(
        &mut self,
        tick: &Tick,
        mouse: Point,
        tabs: Vec<Button<Action>>,
    ) -> Result<(Layout, Home)> {
        let &Tick {
            settings,
            place,
            reduce_motion,
            now,
            ..
        } = tick;
        self.mirror.stop();
        self.reflection = None;
        let columns = Columns::new(place.notch, settings.sizes(), false, false);
        let style = open_style(
            settings,
            columns.lyrics_width(),
            reduce_motion,
            place.pixels,
        );
        self.dirty |= self
            .open_lyrics
            .show(&self.writer, &style, &Content::default(), 0.0, now)?;
        let layout = Layout {
            big_corners: settings.big_corners,
            ..Layout::open(place.notch, Body::Shelf, columns, 0.0)
        };
        let [tile, _] = shelf(place.notch);
        let corner = place.spot.settle(layout).at + Point::new(tile.x, tile.y);
        let (left, top) = place.on_screen(corner);
        let (right, bottom) = place.on_screen(corner + Point::new(tile.width, tile.height));
        self.landing.share.set(RECT {
            left,
            top,
            right,
            bottom,
        });
        let scene = match &self.surface {
            Some(surface) => Some(self.shelf.show(
                &surface.canvas,
                place.notch,
                place.pixels,
                self.landing.target(),
                settings.language.strings(),
                now,
            )?),
            None => None,
        };
        let touch = Touch {
            mouse,
            dragged: self.dragged,
            volume_open: false,
        };
        let (header, battery) = self.show_header(tick, None, touch);
        let home = Home {
            player: None,
            tabs,
            shelf: scene,
            header,
            battery,
            mirror: None,
            message: (Rect::default(), ""),
            note: (Rect::default(), ""),
        };
        Ok((layout, home))
    }
}

/// Tombol cermin dan pengaturan bila dipilih, dan tombol yang mengambil ulang lirik bila ada lagu.
fn header(
    parts: Header,
    settings: &Settings,
    lyrics: Option<Lyrics>,
    touch: Touch,
) -> Vec<Button<Action>> {
    let button = |rect: Rect, icon, ink, action| Button {
        rect,
        icon,
        size: ICON_SIZE,
        ink,
        action,
        hovered: touch.dragged.is_none() && rect.contains(touch.mouse),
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
    let mirror = || button(parts.mirror, icons::CAMERA, Ink::White, Action::Mirror);
    let gear = || button(parts.gear, icons::SETTINGS, Ink::White, Action::Settings);
    let chosen = [settings.mirror.then(mirror), settings.gear.then(gear)];
    refetch
        .into_iter()
        .chain(chosen.into_iter().flatten())
        .collect()
}

fn open_style(settings: &Settings, width: f64, still: bool, pixels: f64) -> Style {
    let (size, next_lines) = (settings.font_size, settings.next_lines);
    Style::new(settings, size, width, next_lines, still, pixels)
}

/// Tinggi lirik paling banyak yang bisa dipilih di pengaturan.
pub fn tallest_lyrics() -> f64 {
    let settings = Settings {
        font_size: FONT_SIZES.1,
        next_lines: MAX_NEXT_LINES,
        roll: Roll::Up,
        smaller_next: false,
        ..Settings::default()
    };
    open_style(&settings, OPEN_LYRICS_WIDTH, false, 1.0).height(true, true)
}
