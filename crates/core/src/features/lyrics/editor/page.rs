//! Isi jendela editor lirik untuk platform yang menggambarnya sendiri: kolom pencarian di kiri, teks
//! liriknya di kanan, serta akibat mouse dan keyboard di sana.
//!
//! Hanya ketiga kotak teksnya yang dipasang platform, di tempat yang disediakan `field`.

use super::{Row, SHIFTS_MS, Shown};
use crate::components::button::{self, Face, Look};
use crate::components::painter::{Icon, Painter, Ruler};
use crate::components::{Key, scroller, title_bar};
use crate::notch::geometry::{Point, Rect, Size};
use crate::strings::Strings;
use crate::utils::drawing::{Font, Limit, Paint};
use crate::utils::palette::Palette;

pub const WINDOW: Size = Size::new(900.0, 560.0);
pub const SMALLEST: Size = Size::new(880.0, 420.0);

/// Lebar kolom pencarian, dan jarak isinya dari tepi.
const SIDE: f64 = 312.0;
const SIDE_MARGIN: f64 = 16.0;
const MARGIN: f64 = 20.0;
const SPACING: f64 = 8.0;
/// Jarak isi dari title bar.
const TOP: f64 = 4.0;
/// Tinggi nama kolom, dan kotak teksnya.
const CAPTION: f64 = 19.0;
const FIELD: f64 = 30.0;
/// Jarak teks dari tepi kotaknya, ke samping dan ke atas.
const INSET: (f64, f64) = (8.0, 6.0);
const BUTTON: f64 = 28.0;
const RESULT: f64 = 42.0;
/// Jarak tulisan dari tepi barisnya.
const RESULT_INSET: f64 = 10.0;
const PLAY_WIDTH: f64 = 36.0;
const POSITION_WIDTH: f64 = 52.0;
const RADIUS: f64 = 6.0;

const TITLE: Font = Font::Bold(13.0);
const TEXT: Font = Font::Regular(13.0);
const DETAIL: Font = Font::Regular(11.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Title,
    Artist,
    Lyrics,
}

impl Field {
    pub const ALL: [Self; 3] = [Self::Title, Self::Artist, Self::Lyrics];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Close,
    Search,
    /// Memilih hasil pencarian ke sekian.
    Choose(usize),
    PlayPause,
    PlayLine,
    Stamp,
    /// Menggeser semua waktu, dalam milidetik.
    Shift(i64),
    Refetch,
    Save,
}

/// Pintasan keyboard yang ditulis di tombolnya.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hints {
    pub stamp: &'static str,
    pub save: &'static str,
}

/// Akibat sebuah tombol keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    /// Tombolnya untuk kotak teks yang sedang dipakai.
    Ignored,
    Handled,
    Does(Action),
}

/// Perhentian tombol Tab.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Field(Field),
    Results,
    Button(Action),
}

/// Bagian di bawah kursor.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Close,
    Field(Field),
    Button(Action),
    Result(usize),
    Scroller,
}

struct Button {
    action: Action,
    area: Rect,
    title: &'static str,
    hint: &'static str,
}

/// Titik asalnya di kiri atas jendela.
pub struct Page {
    text: &'static Strings,
    hints: Hints,
    size: Size,
    buttons: Vec<Button>,
    /// Keterangan di depan tombol geser, dan letaknya.
    labels: Vec<(&'static str, Point)>,
    shown: Shown,
    scroll: f64,
    mouse: Option<Point>,
    held: Option<Target>,
    focus: Stop,
    /// Fokusnya hanya terlihat selama pengguna memakai keyboard.
    shows_focus: bool,
}

impl Page {
    pub fn new(ruler: &impl Ruler, text: &'static Strings, hints: Hints, shown: Shown) -> Self {
        let mut page = Self {
            text,
            hints,
            size: WINDOW,
            buttons: Vec::new(),
            labels: Vec::new(),
            shown,
            scroll: 0.0,
            mouse: None,
            held: None,
            focus: Stop::Field(Field::Lyrics),
            shows_focus: false,
        };
        page.arrange(ruler);
        page
    }

    pub fn resize(&mut self, ruler: &impl Ruler, size: Size) {
        self.size = size;
        self.arrange(ruler);
        self.scroll_by(0.0);
    }

    /// Mengembalikan `true` bila gambarnya harus diperbarui.
    pub fn show(&mut self, shown: Shown) -> bool {
        if shown == self.shown {
            return false;
        }
        self.shown = shown;
        self.scroll_by(0.0);
        true
    }

    // Letak setiap bagian.

    fn arrange(&mut self, ruler: &impl Ruler) {
        let text = self.text;
        let bottom = self.size.height - MARGIN - BUTTON;
        let left = SIDE + MARGIN;
        let mut buttons = Vec::new();
        let mut labels = Vec::new();
        let mut put = |action, x, y, width, title, hint| {
            let area = Rect::new(x, y, width, BUTTON);
            buttons.push(Button {
                action,
                area,
                title,
                hint,
            });
            x + width + SPACING
        };
        let wide = |title, hint| Face::Title(title, hint).width(ruler);

        let width = wide(text.search, "");
        let x = SIDE - SIDE_MARGIN - width;
        put(Action::Search, x, search_top(), width, text.search, "");

        // Tombol yang mengikuti lagunya.
        let y = bottom - 2.0 * (BUTTON + SPACING) - SPACING;
        let mut x = put(Action::PlayPause, left, y, PLAY_WIDTH, "", "");
        x += POSITION_WIDTH + SPACING;
        for (action, title, hint) in [
            (Action::PlayLine, text.play_line, ""),
            (Action::Stamp, text.stamp_line, self.hints.stamp),
        ] {
            x = put(action, x, y, wide(title, hint), title, hint);
        }

        let y = bottom - BUTTON - 2.0 * SPACING;
        let mut x = left;
        for (index, shift) in SHIFTS_MS.into_iter().enumerate() {
            if index % 2 == 0 {
                let label = [text.appear_sooner, text.appear_later][index / 2];
                let size = ruler.measure(label, TEXT, Limit::Nothing);
                labels.push((label, Point::new(x, y + (BUTTON - size.height) / 2.0)));
                x += size.width.ceil() + SPACING;
            }
            let title = text.seconds[usize::from(shift.abs() < 500)];
            x = put(Action::Shift(shift), x, y, wide(title, ""), title, "");
            if index == 1 {
                x += MARGIN - SPACING;
            }
        }

        let [refetch, save] = [(text.fetch_again, ""), (text.save, self.hints.save)];
        let width = wide(save.0, save.1);
        let x = self.size.width - MARGIN - width;
        let before = wide(refetch.0, refetch.1);
        let start = x - SPACING - before;
        put(Action::Refetch, start, bottom, before, refetch.0, refetch.1);
        put(Action::Save, x, bottom, width, save.0, save.1);
        (self.buttons, self.labels) = (buttons, labels);
    }

    /// Letak tombol itu. Hasil pencarian bukan tombol.
    pub fn button(&self, action: Action) -> Rect {
        let mut buttons = self.buttons.iter();
        let button = buttons.find(|button| button.action == action);
        button.expect("semua tombol sudah disusun").area
    }

    /// Kotak di sekeliling teksnya.
    fn frame(&self, field: Field) -> Rect {
        let side = SIDE - 2.0 * SIDE_MARGIN;
        match field {
            Field::Title => Rect::new(SIDE_MARGIN, caption_top(0) + CAPTION, side, FIELD),
            Field::Artist => Rect::new(SIDE_MARGIN, caption_top(1) + CAPTION, side, FIELD),
            Field::Lyrics => {
                let y = title_bar::HEIGHT + TOP + CAPTION + 4.0;
                let bottom = self.button(Action::PlayPause).y - SPACING - 4.0;
                let left = SIDE + MARGIN;
                Rect::new(left, y, self.size.width - MARGIN - left, bottom - y)
            }
        }
    }

    /// Tempat kotak teksnya sendiri.
    pub fn field(&self, field: Field) -> Rect {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.frame(field);
        let (side, above) = INSET;
        // Batang gulir liriknya menempel di tepi kanan.
        let right = if field == Field::Lyrics { 2.0 } else { side };
        Rect::new(
            x + side,
            y + above,
            width - side - right,
            height - 2.0 * above,
        )
    }

    fn results(&self) -> Rect {
        let y = search_top() + BUTTON + SPACING + 2.0;
        let bottom = self.size.height - SIDE_MARGIN;
        Rect::new(SIDE_MARGIN, y, SIDE - 2.0 * SIDE_MARGIN, bottom - y)
    }

    /// Tempat baris hasilnya, di dalam garis tepi.
    fn viewport(&self) -> Rect {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.results();
        Rect::new(x + 1.0, y + 1.0, width - 2.0, height - 2.0)
    }

    fn results_height(&self) -> f64 {
        self.shown.results.len() as f64 * RESULT
    }

    fn scroller(&self) -> Option<Rect> {
        scroller::bar(self.viewport(), self.results_height(), self.scroll)
    }

    fn close_button(&self) -> Rect {
        title_bar::close_button(self.size.width)
    }

    /// Tombolnya ada gunanya sekarang.
    pub fn is_enabled(&self, action: Action) -> bool {
        match action {
            Action::PlayPause | Action::PlayLine | Action::Stamp | Action::Refetch => {
                self.shown.is_current
            }
            Action::Save => self.shown.is_edited,
            Action::Close | Action::Search | Action::Choose(_) | Action::Shift(_) => true,
        }
    }

    fn target_at(&self, point: Point) -> Option<Target> {
        if self.close_button().contains(point) {
            return Some(Target::Close);
        }
        let mut fields = Field::ALL.into_iter();
        if let Some(field) = fields.find(|field| self.frame(*field).contains(point)) {
            return Some(Target::Field(field));
        }
        let mut buttons = self.buttons.iter();
        if let Some(button) = buttons.find(|button| button.area.contains(point)) {
            return Some(Target::Button(button.action));
        }
        let viewport = self.viewport();
        if !viewport.contains(point) {
            return None;
        }
        if self.scroller().is_some_and(|bar| point.x >= bar.x) {
            return Some(Target::Scroller);
        }
        let index = ((point.y - viewport.y + self.scroll) / RESULT) as usize;
        (index < self.shown.results.len()).then_some(Target::Result(index))
    }

    /// Menyeret titik ini memindahkan jendelanya.
    pub fn is_title_bar(&self, point: Point) -> bool {
        point.y < title_bar::HEIGHT && self.target_at(point).is_none()
    }

    // Mouse. Semuanya mengembalikan `true` bila gambarnya berubah.

    pub fn moved(&mut self, point: Point) -> bool {
        let before = self.hovered();
        self.mouse = Some(point);
        if self.held == Some(Target::Scroller) {
            let (viewport, whole) = (self.viewport(), self.results_height());
            self.scroll = scroller::dragged(viewport, whole, point.y);
            return true;
        }
        self.hovered() != before
    }

    fn hovered(&self) -> Option<Target> {
        self.mouse.and_then(|mouse| self.target_at(mouse))
    }

    /// Mouse keluar dari jendelanya.
    pub fn left(&mut self) {
        self.mouse = None;
    }

    /// Jendelanya kehilangan mouse dan keyboard.
    pub fn release_all(&mut self) {
        self.mouse = None;
        self.held = None;
    }

    pub fn press(&mut self, point: Point) {
        self.shows_focus = false;
        self.held = self.target_at(point);
        match self.held {
            Some(Target::Field(field)) => self.focus = Stop::Field(field),
            Some(Target::Result(_)) => self.focus = Stop::Results,
            _ => {}
        }
        self.moved(point);
    }

    pub fn release(&mut self, point: Point) -> Option<Action> {
        let held = self.held.take()?;
        if self.target_at(point) != Some(held) {
            return None;
        }
        match held {
            Target::Close => Some(Action::Close),
            Target::Button(action) => Some(action).filter(|action| self.is_enabled(*action)),
            Target::Result(index) => Some(Action::Choose(index)),
            Target::Field(_) | Target::Scroller => None,
        }
    }

    /// `change` positif menggulir hasil pencarian ke bawah.
    pub fn wheel(&mut self, change: f64) {
        self.scroll_by(change);
    }

    fn scroll_by(&mut self, change: f64) {
        let most = scroller::most(self.viewport(), self.results_height());
        self.scroll = (self.scroll + change).clamp(0.0, most);
    }

    // Keyboard.

    /// Kotak teks yang menerima ketikan. `None` bila keyboard-nya untuk tombol atau hasil pencarian.
    pub fn typed_in(&self) -> Option<Field> {
        match self.focus {
            Stop::Field(field) => Some(field),
            Stop::Results | Stop::Button(_) => None,
        }
    }

    /// Kotak teks itu dipilih dengan mouse, atau oleh platformnya.
    pub fn type_in(&mut self, field: Field) {
        if self.focus != Stop::Field(field) {
            self.focus = Stop::Field(field);
            self.shows_focus = false;
        }
    }

    pub fn key(&mut self, key: Key) -> Reply {
        match (self.focus, key) {
            (_, Key::Next) => self.step(1),
            (_, Key::Previous) => self.step(-1),
            (Stop::Field(Field::Title | Field::Artist), Key::Enter) => {
                return Reply::Does(Action::Search);
            }
            (Stop::Field(_), _) => return Reply::Ignored,
            (Stop::Button(action), Key::Enter | Key::Space) => {
                self.shows_focus = true;
                if self.is_enabled(action) {
                    return Reply::Does(action);
                }
            }
            (Stop::Results, _) => return self.choose(key),
            _ => {}
        }
        Reply::Handled
    }

    /// Panah memilih hasil di atas atau di bawah yang sekarang.
    fn choose(&mut self, key: Key) -> Reply {
        let Some(last) = self.shown.results.len().checked_sub(1) else {
            return Reply::Handled;
        };
        let index = match (key, self.shown.chosen) {
            // Dipilih lagi, misalnya setelah gagal diambil.
            (Key::Enter | Key::Space, Some(index)) => index,
            (Key::Up, Some(index)) => index.saturating_sub(1),
            (Key::Down, Some(index)) => (index + 1).min(last),
            (Key::Up | Key::Down | Key::Home, _) => 0,
            (Key::End, _) => last,
            _ => return Reply::Handled,
        };
        self.shows_focus = true;
        let (top, height) = (index as f64 * RESULT, self.viewport().height);
        self.scroll = self.scroll.max(top + RESULT - height).min(top);
        self.scroll_by(0.0);
        Reply::Does(Action::Choose(index))
    }

    fn stops(&self) -> Vec<Stop> {
        let buttons = self.buttons.iter();
        let mut stops = vec![Stop::Field(Field::Title), Stop::Field(Field::Artist)];
        for (index, button) in buttons.enumerate() {
            stops.push(Stop::Button(button.action));
            if index == 0 {
                stops.extend([Stop::Results, Stop::Field(Field::Lyrics)]);
            }
        }
        stops
    }

    /// Ke perhentian berikutnya. Setelah yang terakhir, kembali ke yang pertama.
    fn step(&mut self, change: isize) {
        let stops = self.stops();
        let now = stops.iter().position(|stop| *stop == self.focus);
        let mut index = now.unwrap_or(0) as isize;
        loop {
            index = (index + change).rem_euclid(stops.len() as isize);
            let stop = stops[index as usize];
            let is_usable = match stop {
                Stop::Field(_) => true,
                Stop::Results => !self.shown.results.is_empty(),
                Stop::Button(action) => self.is_enabled(action),
            };
            if is_usable {
                self.focus = stop;
                self.shows_focus = true;
                return;
            }
        }
    }

    // Gambarnya.

    pub fn draw(&self, painter: &impl Painter, palette: &Palette) {
        let Size { width, height } = self.size;
        let text = self.text;
        painter.rounded(Rect::new(0.0, 0.0, width, height), 0.0, palette.page);
        painter.rounded(Rect::new(0.0, 0.0, SIDE, height), 0.0, palette.sidebar);
        let edge = Rect::new(SIDE - 1.0, 0.0, 1.0, height);
        painter.rounded(edge, 0.0, palette.line);
        let size = painter.measure(text.editor_title, TITLE, Limit::Nothing);
        let at = Point::new(SIDE_MARGIN, (title_bar::HEIGHT - size.height) / 2.0);
        painter.write(text.editor_title, TITLE, Limit::Nothing, at, palette.label);
        let hovered = self.hovered();
        let is_closing = hovered == Some(Target::Close);
        title_bar::draw_close(painter, palette, self.close_button(), is_closing);

        for (index, caption) in [text.song_title, text.artist].into_iter().enumerate() {
            let at = Point::new(SIDE_MARGIN, caption_top(index));
            painter.write(caption, DETAIL, Limit::Nothing, at, palette.secondary);
        }
        for field in Field::ALL {
            self.draw_field(painter, palette, field);
        }
        let search = self.button(Action::Search);
        let room = search.x - SPACING - SIDE_MARGIN;
        let row = Rect::new(SIDE_MARGIN, search.y, room, BUTTON);
        status(painter, &self.shown.search_status, row, palette.secondary);
        self.draw_results(painter, palette, hovered);

        self.draw_song(painter, palette);
        let play = self.button(Action::PlayPause);
        let x = play.x + PLAY_WIDTH + SPACING;
        let position = Rect::new(x, play.y, POSITION_WIDTH, BUTTON);
        painter.write_centered(&self.shown.position, TEXT, position, palette.label);
        for (label, at) in &self.labels {
            painter.write(label, TEXT, Limit::Nothing, *at, palette.label);
        }
        for button in &self.buttons {
            self.draw_button(painter, palette, button, hovered);
        }
        let refetch = self.button(Action::Refetch);
        let left = SIDE + MARGIN;
        let row = Rect::new(left, refetch.y, refetch.x - MARGIN - left, BUTTON);
        status(painter, &self.shown.status, row, palette.secondary);
    }

    fn draw_field(&self, painter: &impl Painter, palette: &Palette, field: Field) {
        let area = self.frame(field);
        painter.rounded(area, RADIUS, palette.field);
        let (width, paint) = if self.focus == Stop::Field(field) {
            (1.5, palette.accent)
        } else {
            (1.0, palette.line)
        };
        painter.bordered(area, RADIUS, width, paint);
    }

    /// Durasinya tetap terbaca bila nama lagunya terlalu panjang.
    fn draw_song(&self, painter: &impl Painter, palette: &Palette) {
        let left = SIDE + MARGIN;
        let Shown { song, duration, .. } = &self.shown;
        let wide = painter.measure(duration, TEXT, Limit::Nothing).width;
        let limit = Limit::Cut(self.size.width - MARGIN - left - wide - SPACING);
        let y = title_bar::HEIGHT + TOP;
        painter.write(song, TITLE, limit, Point::new(left, y), palette.label);
        let x = left + painter.measure(song, TITLE, limit).width + SPACING;
        let at = Point::new(x, y);
        painter.write(duration, TEXT, Limit::Nothing, at, palette.secondary);
    }

    fn draw_button(
        &self,
        painter: &impl Painter,
        palette: &Palette,
        button: &Button,
        hovered: Option<Target>,
    ) {
        let &Button {
            action,
            area,
            title,
            hint,
        } = button;
        let face = match action {
            Action::PlayPause if self.shown.playing => Face::Icon(Icon::Pause, 12.0),
            Action::PlayPause => Face::Icon(Icon::Play, 12.0),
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

    fn draw_results(&self, painter: &impl Painter, palette: &Palette, hovered: Option<Target>) {
        let (area, viewport) = (self.results(), self.viewport());
        painter.rounded(area, RADIUS, palette.field);
        let bar = self.scroller();
        let right = bar.map_or(viewport.x + viewport.width, |bar| bar.x);
        painter.within(viewport, &mut || {
            let first = (self.scroll / RESULT) as usize;
            let count = (viewport.height / RESULT) as usize + 2;
            let rows = self.shown.results.iter().enumerate();
            for (index, row) in rows.skip(first).take(count) {
                let y = viewport.y + index as f64 * RESULT - self.scroll;
                let area = Rect::new(viewport.x, y, right - viewport.x, RESULT);
                let is_hovered = hovered == Some(Target::Result(index));
                self.draw_result(painter, palette, index, row, area, is_hovered);
            }
        });
        painter.bordered(area, RADIUS, 1.0, palette.line);
        if let Some(bar) = bar {
            let held = self.held == Some(Target::Scroller);
            let is_active = held || hovered == Some(Target::Scroller);
            scroller::draw(painter, palette, bar, is_active);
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
        let inside = Rect::new(
            area.x + 3.0,
            area.y + 2.0,
            area.width - 6.0,
            area.height - 4.0,
        );
        let (label, secondary) = if self.shown.chosen == Some(index) {
            painter.rounded(inside, button::RADIUS, palette.accent);
            (palette.on_accent, palette.on_accent.faded(0.75))
        } else {
            if is_hovered {
                painter.rounded(inside, button::RADIUS, palette.hovered);
            }
            (palette.label, palette.secondary)
        };
        let limit = Limit::Cut(area.width - 2.0 * RESULT_INSET);
        let texts = [(title, TEXT, label), (details, DETAIL, secondary)];
        let heights = texts.map(|(text, font, _)| painter.measure(text, font, limit).height);
        let mut y = area.y + (RESULT - heights.iter().sum::<f64>()) / 2.0;
        for ((text, font, paint), height) in texts.into_iter().zip(heights) {
            painter.write(
                text,
                font,
                limit,
                Point::new(area.x + RESULT_INSET, y),
                paint,
            );
            y += height;
        }
    }
}

/// Nama kolom ke-`index` di atas kotak teksnya.
fn caption_top(index: usize) -> f64 {
    title_bar::HEIGHT + TOP + index as f64 * (CAPTION + FIELD + SPACING)
}

/// Baris tombol cari, di bawah kedua kolomnya.
fn search_top() -> f64 {
    caption_top(2) + 2.0
}

/// Kabar yang dilipat menjadi paling banyak dua baris di tengah `area`.
fn status(painter: &impl Painter, text: &str, area: Rect, paint: Paint) {
    let limit = Limit::Wrap(area.width);
    let height = painter.measure(text, DETAIL, limit).height;
    let room = Rect::new(area.x, area.y - 2.0, area.width, area.height + 4.0);
    let y = (area.y + (area.height - height) / 2.0).max(room.y);
    painter.within(room, &mut || {
        painter.write(text, DETAIL, limit, Point::new(area.x, y), paint);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::painter::fake::Sketch;
    use crate::settings::{Color, Language};
    use crate::utils::palette::Theme;

    const HINTS: Hints = Hints {
        stamp: "Ctrl+Enter",
        save: "Ctrl+S",
    };

    fn shown(results: usize) -> Shown {
        let row = |index| Row {
            title: format!("Lagu {index}"),
            details: "3:00, LRCLIB, Artis".into(),
        };
        Shown {
            song: "Judul — Artis".into(),
            duration: "(3:00)".into(),
            status: "Tersimpan. 20 baris".into(),
            search_status: "12 hasil".into(),
            results: (0..results).map(row).collect(),
            chosen: None,
            position: "0:12.3".into(),
            playing: true,
            is_current: true,
            is_edited: true,
        }
    }

    fn page(results: usize) -> Page {
        let text = Language::Indonesian.strings();
        Page::new(&Sketch::default(), text, HINTS, shown(results))
    }

    fn middle(area: Rect) -> Point {
        Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0)
    }

    fn click(page: &mut Page, point: Point) -> Option<Action> {
        page.press(point);
        page.release(point)
    }

    #[test]
    fn nothing_overlaps_even_in_the_smallest_window() {
        for language in Language::ALL {
            let sketch = Sketch::default();
            let mut page = Page::new(&sketch, language.strings(), HINTS, shown(3));
            for size in [WINDOW, SMALLEST] {
                page.resize(&Sketch::default(), size);
                let mut areas: Vec<Rect> = page.buttons.iter().map(|button| button.area).collect();
                areas.extend(Field::ALL.map(|field| page.frame(field)));
                areas.extend([page.results(), page.close_button()]);
                for (index, area) in areas.iter().enumerate() {
                    let (right, bottom) = (area.x + area.width, area.y + area.height);
                    assert!(right <= size.width && bottom <= size.height, "{area:?}");
                    for other in &areas[index + 1..] {
                        let apart = right <= other.x
                            || other.x + other.width <= area.x
                            || bottom <= other.y
                            || other.y + other.height <= area.y;
                        assert!(apart, "{area:?} {other:?}");
                    }
                }
                let lyrics = page.field(Field::Lyrics);
                assert!(lyrics.height > 120.0, "{lyrics:?}");
            }
        }
    }

    #[test]
    fn every_button_answers_to_a_click() {
        let mut page = page(3);
        let all: Vec<(Action, Point)> = page
            .buttons
            .iter()
            .map(|button| (button.action, middle(button.area)))
            .collect();
        assert_eq!(all.len(), 10);
        for (action, point) in &all {
            assert_eq!(click(&mut page, *point), Some(*action));
        }
        let close = middle(page.close_button());
        assert_eq!(click(&mut page, close), Some(Action::Close));
        assert!(!page.is_title_bar(close));
        assert!(page.is_title_bar(Point::new(400.0, 10.0)));

        let mut idle = shown(0);
        (idle.is_current, idle.is_edited) = (false, false);
        assert!(page.show(idle.clone()));
        assert!(!page.show(idle), "tidak ada yang berubah");
        let usable = all
            .iter()
            .filter(|(_, point)| click(&mut page, *point).is_some());
        assert_eq!(usable.count(), 5, "mencari dan menggeser waktu");
    }

    #[test]
    fn a_press_that_ends_elsewhere_does_nothing() {
        let mut page = page(3);
        page.press(middle(page.button(Action::Save)));
        assert_eq!(page.release(middle(page.button(Action::Stamp))), None);
    }

    #[test]
    fn results_are_chosen_where_they_are_drawn() {
        let mut page = page(30);
        let viewport = page.viewport();
        let at = |y| Point::new(viewport.x + 20.0, viewport.y + y);
        assert_eq!(click(&mut page, at(50.0)), Some(Action::Choose(1)));
        page.wheel(RESULT * 2.0);
        assert_eq!(click(&mut page, at(50.0)), Some(Action::Choose(3)));

        let bar = page.scroller().unwrap();
        page.press(middle(bar));
        page.moved(Point::new(0.0, 9_999.0));
        assert_eq!(page.release(Point::new(0.0, 9_999.0)), None);
        let bottom = at(viewport.height - 5.0);
        assert_eq!(click(&mut page, bottom), Some(Action::Choose(29)));

        page.show(shown(2));
        assert_eq!(page.scroll, 0.0, "daftarnya lebih pendek");
        assert_eq!(
            click(&mut page, at(RESULT * 2.5)),
            None,
            "di bawah daftarnya"
        );
    }

    #[test]
    fn tab_visits_everything_usable_and_returns() {
        let mut page = page(3);
        page.type_in(Field::Title);
        let mut visited = Vec::new();
        loop {
            visited.push(page.focus);
            assert_eq!(page.key(Key::Next), Reply::Handled);
            if page.focus == visited[0] {
                break;
            }
        }
        assert_eq!(visited.len(), 14);
        assert_eq!(visited[3], Stop::Results);
        assert_eq!(page.typed_in(), Some(Field::Title));
        page.key(Key::Previous);
        assert_eq!(page.focus, Stop::Button(Action::Save));
        assert_eq!(page.typed_in(), None);
        assert_eq!(page.key(Key::Enter), Reply::Does(Action::Save));

        let mut idle = shown(0);
        (idle.is_current, idle.is_edited) = (false, false);
        page.show(idle);
        assert_eq!(page.key(Key::Enter), Reply::Handled, "sudah tersimpan");
        page.type_in(Field::Artist);
        page.key(Key::Next);
        page.key(Key::Next);
        assert_eq!(page.typed_in(), Some(Field::Lyrics), "tanpa hasil");
        page.key(Key::Next);
        assert_eq!(page.focus, Stop::Button(Action::Shift(-500)));
    }

    #[test]
    fn typing_goes_to_the_text_boxes() {
        let mut page = page(3);
        assert_eq!(page.typed_in(), Some(Field::Lyrics));
        for key in [Key::Enter, Key::Space, Key::Up, Key::Home] {
            assert_eq!(page.key(key), Reply::Ignored);
        }
        page.type_in(Field::Title);
        assert_eq!(page.key(Key::Left), Reply::Ignored);
        assert_eq!(page.key(Key::Enter), Reply::Does(Action::Search));
    }

    #[test]
    fn arrows_choose_results_and_keep_them_visible() {
        let mut page = page(30);
        page.press(Point::new(
            page.viewport().x + 20.0,
            page.viewport().y + 20.0,
        ));
        let mut shown = shown(30);
        for index in [0, 1, 2] {
            let choice = Reply::Does(Action::Choose(index));
            assert_eq!(page.key(Key::Down), choice);
            shown.chosen = Some(index);
            page.show(shown.clone());
        }
        assert_eq!(page.key(Key::Up), Reply::Does(Action::Choose(1)));
        assert_eq!(page.key(Key::End), Reply::Does(Action::Choose(29)));
        let most = scroller::most(page.viewport(), page.results_height());
        assert_eq!(page.scroll, most);
        assert_eq!(page.key(Key::Home), Reply::Does(Action::Choose(0)));
        assert_eq!(page.scroll, 0.0);
    }

    #[test]
    fn enter_and_space_try_the_chosen_result_again() {
        let mut page = page(3);
        let mut shown = shown(3);
        page.type_in(Field::Artist);
        page.key(Key::Next);
        page.key(Key::Next);
        assert_eq!(page.focus, Stop::Results);
        shown.chosen = Some(1);
        page.show(shown);
        for key in [Key::Enter, Key::Space] {
            assert_eq!(page.key(key), Reply::Does(Action::Choose(1)));
        }
    }

    #[test]
    fn long_texts_stay_in_their_places() {
        let mut long = shown(3);
        long.song = "Nama lagu yang sangat panjang ".repeat(6);
        long.status = Language::Indonesian.strings().saved_untimed.into();
        let mut page = page(0);
        page.show(long);
        page.resize(&Sketch::default(), SMALLEST);
        let sketch = Sketch::default();
        let theme = Theme {
            dark: true,
            accent: Color(0, 120, 212),
        };
        page.draw(&sketch, &Palette::new(theme));
        for (text, area, _) in sketch.texts.borrow().iter() {
            let right = area.x + area.width;
            assert!(right <= SMALLEST.width - MARGIN + 0.5, "{text}: {area:?}");
        }
        let texts = sketch.texts.borrow();
        let duration = texts.iter().find(|(text, ..)| text == "(3:00)");
        assert!(duration.is_some(), "durasinya tetap terbaca");
    }
}
