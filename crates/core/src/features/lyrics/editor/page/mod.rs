//! Isi jendela editor lirik: kolom pencarian, daftar baris liriknya, serta akibat mouse dan keyboard
//! di sana. Jendela yang sempit menampilkan keduanya bergantian.
//!
//! Hanya ketiga kotak teksnya yang dipasang platform, di tempat yang disediakan `field`.

mod drawing;
mod layout;

#[cfg(test)]
mod tests;

use std::mem;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::Shown;
use crate::components::painter::Ruler;
use crate::components::{Key, scroller, title_bar};
use crate::notch::geometry::{Point, Rect, Size};
use crate::strings::Strings;
use crate::utils::animation::{Animated, Curve, SMOOTH};
use layout::{Builder, Card, Layout};

pub const WINDOW: Size = Size::new(960.0, 640.0);
pub const SMALLEST: Size = Size::new(460.0, 470.0);

/// Ruang di atas baris pertama dan di bawah baris terakhir.
const LIST_INSET: f64 = 4.0;
/// Jarak baris yang baru dipilih dari tepi daftarnya, supaya baris di sebelahnya ikut terlihat.
const MARGIN: f64 = 40.0;
/// Baris yang sedang dinyanyikan sedikit di atas tengah daftarnya.
const SUNG_AT: f64 = 0.4;
/// Bagian sebuah baris yang cukup untuk dianggap terlihat.
const SEEN: f64 = 12.0;
/// Lirik yang lama selama gantinya diambil.
const DIMMED: f64 = 0.35;
const FADE: Duration = Duration::from_millis(220);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Title,
    Artist,
    /// Teks baris yang sedang diedit.
    Line,
}

impl Field {
    pub const ALL: [Self; 3] = [Self::Title, Self::Artist, Self::Line];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Close,
    Search,
    /// Memilih hasil pencarian ke sekian.
    Choose(usize),
    PlayPause,
    /// Memutar lagunya dari baris ke sekian.
    PlayFrom(usize),
    /// Memilih baris yang diedit.
    Select(Option<usize>),
    /// Memberi baris yang dipilih waktu lagunya sekarang.
    Stamp,
    /// Menggeser waktu baris yang dipilih saja, dalam milidetik.
    ShiftLine(i64),
    /// Menggeser waktu semua baris, dalam milidetik.
    ShiftAll(i64),
    Add,
    Delete,
    /// Memecah baris yang dipilih di letak kursor teksnya.
    Break(usize),
    /// Menyambung baris yang dipilih ke baris di atasnya.
    Join,
    Undo,
    Redo,
    /// Kembali ke lirik yang tersimpan.
    Revert,
    Paste,
    Copy,
    Refetch,
    Save,
}

/// Yang berbeda di setiap platform.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Platform {
    /// Pintasan keyboard yang ditulis di tombolnya.
    pub stamp: &'static str,
    pub save: &'static str,
    /// Judul jendela dan tombol tutupnya digambar di sini, bukan oleh sistemnya.
    pub title_bar: bool,
}

/// Akibat sebuah tombol keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    /// Tombolnya untuk kotak teks yang sedang dipakai.
    Ignored,
    Handled,
    Does(Action),
}

/// Bagian yang terlihat di jendela yang sempit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Lyrics,
    Search,
}

/// Perhentian tombol Tab.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stop {
    Tab(Tab),
    Field(Field),
    Results,
    /// Daftar liriknya, selama tidak ada baris yang diedit.
    Lines,
    Button(Action),
}

/// Bagian di bawah kursor.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Close,
    Tab(Tab),
    Field(Field),
    Button(Action),
    Result(usize),
    ResultsBar,
    /// Waktu sebuah baris, yang memutar lagunya dari sana.
    Time(usize),
    Line(usize),
    /// Bagian lain kartu baris yang sedang diedit.
    Card,
    LinesBar,
    /// Kembali ke baris yang sedang dinyanyikan.
    Follow,
}

/// Titik asalnya di kiri atas jendela.
pub struct Page {
    ruler: Rc<dyn Ruler>,
    text: &'static Strings,
    platform: Platform,
    size: Size,
    tab: Tab,
    shown: Shown,
    layout: Layout,
    /// Baris yang sedang diedit.
    card: Option<Card>,
    /// Tepi atas setiap baris di dalam daftarnya, lalu tepi bawah yang terakhir.
    tops: Vec<f64>,

    /// Gulungan daftar liriknya: yang dituju, dan yang terlihat sekarang.
    aim: f64,
    offset: f64,
    scroll: Animated<f64>,
    /// `offset` berpindah seketika.
    jumps: bool,
    /// Daftarnya mengikuti baris yang sedang dinyanyikan, kecuali selama ada baris yang diedit.
    follows: bool,
    /// Baris yang baru diklik.
    clicked: Option<usize>,
    /// Kepekatan baris-barisnya sekarang.
    faint: f64,
    opacity: Animated<f64>,
    /// Lirik lain baru saja dibuka.
    arrives: bool,

    results_offset: f64,
    mouse: Option<Point>,
    held: Option<Target>,
    focus: Stop,
    /// Fokusnya hanya terlihat selama pengguna memakai keyboard.
    shows_focus: bool,
}

impl Page {
    pub fn new(
        ruler: Rc<dyn Ruler>,
        text: &'static Strings,
        platform: Platform,
        shown: Shown,
        now: Instant,
    ) -> Self {
        let mut page = Self {
            ruler,
            text,
            platform,
            size: WINDOW,
            tab: Tab::Lyrics,
            shown,
            layout: Layout::default(),
            card: None,
            tops: Vec::new(),
            aim: 0.0,
            offset: 0.0,
            scroll: Animated::new(0.0, now),
            jumps: false,
            follows: true,
            clicked: None,
            faint: 1.0,
            opacity: Animated::new(1.0, now),
            arrives: false,
            results_offset: 0.0,
            mouse: None,
            held: None,
            focus: Stop::Lines,
            shows_focus: false,
        };
        page.arrange();
        page
    }

    pub fn resize(&mut self, size: Size) {
        self.size = size;
        self.arrange();
        self.settle();
    }

    /// Mengganti isinya. `true` berarti gambarnya harus diperbarui.
    pub fn show(&mut self, shown: Shown) -> bool {
        if shown == self.shown {
            return false;
        }
        let before = mem::replace(&mut self.shown, shown);
        let now = &self.shown;
        let is_other = before.edition != now.edition;
        let was_selected = before.selected.is_some();
        let has_new_lines = before.verses != now.verses || before.selected != now.selected;
        let has_new_song = before.current != now.current;
        if has_new_lines || before.is_edited != now.is_edited || before.has_song != now.has_song {
            let tops = mem::take(&mut self.tops);
            self.arrange();
            self.keep_place(&before, &tops);
        }
        self.follows |= is_other || was_selected && self.shown.selected.is_none();
        if is_other {
            self.aim = 0.0;
        }
        if self.is_following() && (is_other || has_new_lines || has_new_song) {
            self.follow_song();
        }
        if is_other {
            self.arrives = true;
            self.jump(self.aim - self.offset);
        }
        self.scroll_results(0.0);
        true
    }

    /// Dipanggil sebelum setiap gambar. `true` berarti isinya masih bergerak.
    pub fn advance(&mut self, now: Instant) -> bool {
        let before = (self.offset, self.faint);
        if mem::take(&mut self.jumps) {
            self.scroll = Animated::new(self.offset, now);
        }
        if mem::take(&mut self.arrives) {
            self.opacity = Animated::new(0.0, now);
        }
        self.scroll.go(self.aim, Curve::Spring(SMOOTH), now);
        let opacity = if self.shown.is_fetching { DIMMED } else { 1.0 };
        self.opacity.go(opacity, Curve::Ease(FADE), now);
        (self.offset, self.faint) = (self.scroll.at(now), self.opacity.at(now));
        let is_moving = self.scroll.is_moving(now) || self.opacity.is_moving(now);
        is_moving || before != (self.offset, self.faint)
    }

    // Letak setiap bagian.

    fn builder(&self) -> Builder<'_> {
        Builder {
            ruler: &*self.ruler,
            text: self.text,
            platform: self.platform,
            buttons: Vec::new(),
        }
    }

    fn arrange(&mut self) {
        self.layout = self.builder().layout(self.size, self.tab, &self.shown);
        let Shown {
            verses, selected, ..
        } = &self.shown;
        let width = layout::line_width(self.viewport());
        let chosen = selected.filter(|_| self.layout.lyrics.is_some());
        let card = chosen.and_then(|index| {
            let verse = verses.get(index)?;
            Some(self.builder().card(width, index, verse))
        });
        let mut bottom = LIST_INSET;
        let mut tops = vec![bottom];
        for (index, verse) in verses.iter().enumerate() {
            bottom += match &card {
                Some(card) if chosen == Some(index) => card.height,
                _ => layout::height(verse),
            };
            tops.push(bottom);
        }
        (self.card, self.tops) = (card, tops);
        self.fix_focus();
    }

    /// Letak tombol itu, bila sedang ada.
    pub fn button(&self, action: Action) -> Option<Rect> {
        let is = |button: &&layout::Button| button.action == action;
        if let Some(button) = self.layout.buttons.iter().find(is) {
            return Some(button.area);
        }
        let button = self.card.as_ref()?.buttons.iter().find(is)?;
        Some(layout::moved(button.area, self.card_origin()?))
    }

    fn close_button(&self) -> Option<Rect> {
        let width = self.size.width;
        let is_ours = self.platform.title_bar;
        is_ours.then(|| title_bar::close_button(width))
    }

    fn tabs(&self) -> Option<[Rect; 2]> {
        self.layout.tabs
    }

    /// Kotak di sekeliling teksnya, bila sedang ada.
    fn frame(&self, field: Field) -> Option<Rect> {
        let search = self.layout.search.as_ref();
        match field {
            Field::Title => Some(search?.frames[0]),
            Field::Artist => Some(search?.frames[1]),
            Field::Line => {
                let frame = self.card.as_ref()?.frame;
                Some(layout::moved(frame, self.card_origin()?))
            }
        }
    }

    /// Tempat teksnya, setinggi kotak di sekelilingnya. Selama `None`, kotak teksnya disembunyikan
    /// tanpa kehilangan keyboard-nya, dan teks barisnya digambar di sini.
    pub fn field(&self, field: Field) -> Option<Rect> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.frame(field)?;
        let list = self.viewport();
        let is_inside = y >= list.y && y + height <= list.y + list.height;
        if field == Field::Line && (self.aim != self.offset || !is_inside) {
            return None;
        }
        let side = layout::TEXT_INSET;
        Some(Rect::new(x + side, y, width - 2.0 * side, height))
    }

    /// Tepi kiri teks di semua baris, termasuk yang sedang diedit.
    pub fn text_left(&self) -> f64 {
        self.viewport().x + layout::TIME + layout::TEXT_INSET
    }

    /// Daftar liriknya. Kosong selama tidak terlihat.
    fn viewport(&self) -> Rect {
        let lyrics = self.layout.lyrics.as_ref();
        lyrics.map_or(Rect::default(), |lyrics| lyrics.list)
    }

    /// Letak baris itu di jendela, termasuk yang sedang di luar daftarnya.
    pub fn line(&self, index: usize) -> Rect {
        let list = self.viewport();
        let (top, bottom) = (self.tops[index], self.tops[index + 1]);
        let y = list.y + top - self.offset;
        Rect::new(list.x, y, layout::line_width(list), bottom - top)
    }

    fn card_origin(&self) -> Option<Point> {
        let Rect { x, y, .. } = self.line(self.shown.selected?);
        Some(Point::new(x, y))
    }

    fn lines_height(&self) -> f64 {
        self.tops.last().copied().unwrap_or_default() + LIST_INSET
    }

    fn lines_bar(&self) -> Option<Rect> {
        scroller::bar(self.viewport(), self.lines_height(), self.offset)
    }

    /// Tempat baris hasilnya, di dalam garis tepi. Kosong selama tidak terlihat.
    fn results(&self) -> Rect {
        let search = self.layout.search.as_ref();
        search.map_or(Rect::default(), |search| {
            let Rect {
                x,
                y,
                width,
                height,
            } = search.results;
            Rect::new(x + 1.0, y + 1.0, width - 2.0, height - 2.0)
        })
    }

    fn results_height(&self) -> f64 {
        self.shown.results.len() as f64 * layout::RESULT
    }

    fn results_bar(&self) -> Option<Rect> {
        scroller::bar(self.results(), self.results_height(), self.results_offset)
    }

    fn result_at(&self, point: Point) -> Option<usize> {
        let list = self.results();
        let index = (point.y - list.y + self.results_offset) / layout::RESULT;
        let index = index as usize;
        (list.contains(point) && index < self.shown.results.len()).then_some(index)
    }

    // Gulungan daftar liriknya.

    fn clamped(&self, offset: f64) -> f64 {
        let list = self.viewport();
        // Selama tidak terlihat, tempatnya dipertahankan.
        if list.height == 0.0 {
            return offset;
        }
        offset.clamp(0.0, scroller::most(list, self.lines_height()))
    }

    /// Berpindah sejauh `change` seketika, dan tujuannya ikut berpindah.
    fn jump(&mut self, change: f64) {
        self.offset = self.clamped(self.offset + change);
        self.jumps = true;
    }

    /// Baris yang sedang dipakai tidak berpindah walaupun yang di atasnya berubah tinggi.
    fn keep_place(&mut self, before: &Shown, tops: &[f64]) {
        let clicked = self.clicked.take();
        let selected = self.shown.selected;
        let anchor = clicked.or(match (before.selected, selected) {
            (Some(before), Some(now)) => Some(before.min(now)),
            (before, now) => before.or(now),
        });
        let anchor = anchor.unwrap_or_else(|| {
            let above = tops.partition_point(|top| *top <= self.offset);
            above.saturating_sub(1)
        });
        if let (Some(before), Some(now)) = (tops.get(anchor), self.tops.get(anchor)) {
            let change = now - before;
            self.aim = self.clamped(self.aim + change);
            self.jump(change);
        }
        let text = |shown: &Shown| {
            let verse = shown.verses.get(shown.selected?)?;
            Some((verse.text.clone(), verse.pinyin.is_some()))
        };
        if let Some(index) = selected
            && (before.selected != selected || text(before) != text(&self.shown))
        {
            self.reveal(index, if clicked.is_some() { 0.0 } else { MARGIN });
        }
    }

    /// Menggulir secukupnya sampai seluruh baris itu terlihat.
    fn reveal(&mut self, index: usize, margin: f64) {
        let (top, bottom) = (self.tops[index], self.tops[index + 1]);
        let height = self.viewport().height;
        let margin = ((height - bottom + top) / 2.0).clamp(0.0, margin);
        let (least, most) = (bottom + margin - height, top - margin);
        self.aim = self.clamped(self.aim.max(least).min(most));
    }

    fn is_following(&self) -> bool {
        self.follows && self.shown.selected.is_none()
    }

    fn follow_song(&mut self) {
        if let Some(index) = self.shown.current {
            let (top, bottom) = (self.tops[index], self.tops[index + 1]);
            let room = self.viewport().height - (bottom - top);
            self.aim = self.clamped(top - room * SUNG_AT);
        }
    }

    /// Ukuran atau bagian yang terlihat berganti.
    fn settle(&mut self) {
        self.aim = self.clamped(self.aim);
        if let Some(index) = self.shown.selected {
            self.reveal(index, MARGIN);
        } else if self.is_following() {
            self.follow_song();
        }
        self.jump(self.aim - self.offset);
        self.scroll_results(0.0);
    }

    /// Tombol untuk kembali ke baris yang sedang dinyanyikan, selama barisnya tidak terlihat.
    fn follow_button(&self) -> Option<Rect> {
        let line = self.line(self.shown.current?);
        let lyrics = self.layout.lyrics.as_ref()?;
        let list = lyrics.list;
        let is_visible =
            line.y + line.height > list.y + SEEN && line.y + SEEN < list.y + list.height;
        (!is_visible && !self.is_following()).then_some(lyrics.follow)
    }

    fn scroll_results(&mut self, change: f64) {
        let most = scroller::most(self.results(), self.results_height());
        if self.results().height > 0.0 {
            self.results_offset = (self.results_offset + change).clamp(0.0, most);
        }
    }

    // Yang bisa dipakai.

    /// Tombolnya ada gunanya sekarang.
    pub fn is_enabled(&self, action: Action) -> bool {
        let Shown {
            verses,
            has_song,
            is_current,
            is_edited,
            ..
        } = &self.shown;
        let selected = self.shown.selected.and_then(|index| verses.get(index));
        match action {
            Action::Close | Action::Choose(_) | Action::Select(_) => true,
            Action::Search | Action::Add | Action::Paste => *has_song,
            Action::PlayPause | Action::PlayFrom(_) | Action::Refetch => *is_current,
            Action::Stamp => *is_current && selected.is_some(),
            Action::ShiftLine(_) => selected.is_some_and(|verse| verse.time.is_some()),
            Action::ShiftAll(_) => verses.iter().any(|verse| verse.time.is_some()),
            Action::Delete | Action::Break(_) | Action::Join => selected.is_some(),
            Action::Undo => self.shown.can_undo,
            Action::Redo => self.shown.can_redo,
            Action::Revert | Action::Save => *is_edited,
            Action::Copy => !verses.is_empty(),
        }
    }

    fn target_at(&self, point: Point) -> Option<Target> {
        let over = |area: Option<Rect>| area.is_some_and(|area| area.contains(point));
        if over(self.close_button()) {
            return Some(Target::Close);
        }
        if let Some([lyrics, search]) = self.tabs() {
            let tabs = [(lyrics, Tab::Lyrics), (search, Tab::Search)];
            let mut tabs = tabs.into_iter();
            if let Some((_, tab)) = tabs.find(|(area, _)| area.contains(point)) {
                return Some(Target::Tab(tab));
            }
        }
        let button = |buttons: &[layout::Button], point| {
            let mut buttons = buttons.iter();
            let button = buttons.find(|button| button.area.contains(point));
            button.map(|button| Target::Button(button.action))
        };
        if let Some(button) = button(&self.layout.buttons, point) {
            return Some(button);
        }
        let mut boxes = [Field::Title, Field::Artist].into_iter();
        if let Some(field) = boxes.find(|field| over(self.frame(*field))) {
            return Some(Target::Field(field));
        }
        if self.results().contains(point) {
            let over_bar = self.results_bar().is_some_and(|bar| point.x >= bar.x);
            if over_bar {
                return Some(Target::ResultsBar);
            }
            return self.result_at(point).map(Target::Result);
        }

        let list = self.viewport();
        if !list.contains(point) {
            return None;
        }
        if over(self.follow_button()) {
            return Some(Target::Follow);
        }
        if self.lines_bar().is_some_and(|bar| point.x >= bar.x) {
            return Some(Target::LinesBar);
        }
        let y = point.y - list.y + self.offset;
        let index = self.tops.partition_point(|top| *top <= y).checked_sub(1)?;
        if index >= self.shown.verses.len() {
            return None;
        }
        let over_time = point.x < list.x + layout::TIME;
        if let Some(card) = self
            .card
            .as_ref()
            .filter(|_| self.shown.selected == Some(index))
        {
            let origin = self.card_origin()?;
            if let Some(button) = button(&card.buttons, point - origin) {
                return Some(button);
            }
            if over(self.frame(Field::Line)) {
                return Some(Target::Field(Field::Line));
            }
            let is_beside = point.y - origin.y < card.frame.y + card.frame.height;
            return Some(if over_time && is_beside {
                Target::Time(index)
            } else {
                Target::Card
            });
        }
        Some(if over_time {
            Target::Time(index)
        } else {
            Target::Line(index)
        })
    }

    /// Menyeret titik ini memindahkan jendelanya.
    pub fn is_title_bar(&self, point: Point) -> bool {
        self.platform.title_bar && point.y < title_bar::HEIGHT && self.target_at(point).is_none()
    }

    // Mouse.

    /// `true` berarti gambarnya berubah.
    pub fn moved(&mut self, point: Point) -> bool {
        let before = self.hovered();
        self.mouse = Some(point);
        match self.held {
            Some(Target::ResultsBar) => {
                let (list, whole) = (self.results(), self.results_height());
                self.results_offset = scroller::dragged(list, whole, point.y);
                true
            }
            Some(Target::LinesBar) => {
                let (list, whole) = (self.viewport(), self.lines_height());
                self.aim = scroller::dragged(list, whole, point.y);
                self.jump(self.aim - self.offset);
                self.follows = false;
                true
            }
            _ => self.hovered() != before,
        }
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
            Some(Target::Line(_) | Target::Card) => self.focus = Stop::Lines,
            // Tombol untuk satu baris, jadi ketikan berikutnya untuk baris itu juga.
            Some(Target::Button(
                Action::Add | Action::Delete | Action::Stamp | Action::ShiftLine(_),
            )) => self.focus = Stop::Lines,
            _ => {}
        }
        self.fix_focus();
        self.moved(point);
    }

    pub fn release(&mut self, point: Point) -> Option<Action> {
        let held = self.held.take()?;
        if self.target_at(point) != Some(held) {
            return None;
        }
        let action = match held {
            Target::Close => Action::Close,
            Target::Button(action) => action,
            Target::Time(index) => Action::PlayFrom(index),
            Target::Result(index) => {
                self.open(Tab::Lyrics);
                Action::Choose(index)
            }
            Target::Line(index) => {
                self.clicked = Some(index);
                Action::Select(Some(index))
            }
            Target::Follow => {
                self.follows = true;
                self.follow_song();
                // Baris yang diedit menahan daftarnya.
                self.shown.selected?;
                Action::Select(None)
            }
            Target::Tab(tab) => {
                self.open(tab);
                return None;
            }
            Target::Field(_) | Target::Card | Target::ResultsBar | Target::LinesBar => return None,
        };
        self.is_enabled(action).then_some(action)
    }

    /// Menggulir daftar di kolom tempat `point`. `change` positif menggulirnya ke bawah.
    pub fn wheel(&mut self, point: Point, change: f64) {
        let lyrics = self.layout.lyrics.as_ref();
        if lyrics.is_some_and(|lyrics| point.x >= lyrics.list.x) {
            self.follows = false;
            self.aim = self.clamped(self.aim + change);
        } else {
            self.scroll_results(change);
        }
    }

    /// Menampilkan bagian itu di jendela yang sempit.
    fn open(&mut self, tab: Tab) {
        if mem::replace(&mut self.tab, tab) == tab {
            return;
        }
        self.focus = match tab {
            Tab::Search => Stop::Field(Field::Title),
            Tab::Lyrics => Stop::Lines,
        };
        self.arrange();
        self.settle();
    }

    // Keyboard.

    /// Kotak teks yang menerima ketikan. `None` berarti keyboard-nya untuk bagian lain.
    pub fn typed_in(&self) -> Option<Field> {
        match self.focus {
            Stop::Field(field) => Some(field),
            _ => None,
        }
    }

    /// Kotak teks itu dipilih dengan mouse, atau oleh platformnya.
    pub fn type_in(&mut self, field: Field) {
        if self.focus != Stop::Field(field) {
            self.focus = Stop::Field(field);
            self.shows_focus = false;
            self.fix_focus();
        }
    }

    pub fn key(&mut self, key: Key) -> Reply {
        match (self.focus, key) {
            (_, Key::Next) => self.step(1),
            (_, Key::Previous) => self.step(-1),
            (Stop::Field(Field::Line), Key::Up | Key::Down | Key::Escape) | (Stop::Lines, _) => {
                return self.walk(key);
            }
            (Stop::Field(Field::Title | Field::Artist), Key::Enter) => {
                return Reply::Does(Action::Search);
            }
            (Stop::Field(_), _) => return Reply::Ignored,
            (Stop::Results, _) => return self.choose(key),
            (Stop::Tab(tab), Key::Enter | Key::Space) => self.open(tab),
            (Stop::Button(action), Key::Enter | Key::Space) => {
                self.shows_focus = true;
                if self.is_enabled(action) {
                    return Reply::Does(action);
                }
            }
            (Stop::Button(_), Key::Escape) => return self.walk(key),
            _ => {}
        }
        Reply::Handled
    }

    /// Panah memilih baris di atas atau di bawah yang sekarang.
    fn walk(&mut self, key: Key) -> Reply {
        let selected = self.shown.selected;
        if key == Key::Space {
            return match self.is_enabled(Action::PlayPause) {
                true => Reply::Does(Action::PlayPause),
                false => Reply::Handled,
            };
        }
        if key == Key::Escape {
            return match selected {
                Some(_) => Reply::Does(Action::Select(None)),
                None => Reply::Handled,
            };
        }
        let Some(last) = self.shown.verses.len().checked_sub(1) else {
            return Reply::Handled;
        };
        let index = match (key, selected) {
            (Key::Up, Some(index)) => index.saturating_sub(1),
            (Key::Down, Some(index)) => (index + 1).min(last),
            (Key::Home, _) => 0,
            (Key::End, _) => last,
            // Mulai dari yang sedang dinyanyikan, atau yang teratas di daftarnya.
            (Key::Up | Key::Down | Key::Enter, None) => self.shown.current.unwrap_or_else(|| {
                let above = self.tops.partition_point(|top| *top < self.offset);
                above.min(last)
            }),
            _ => return Reply::Handled,
        };
        if selected == Some(index) {
            return Reply::Handled;
        }
        Reply::Does(Action::Select(Some(index)))
    }

    /// Panah memilih hasil di atas atau di bawah yang sekarang.
    fn choose(&mut self, key: Key) -> Reply {
        let Some(last) = self.shown.results.len().checked_sub(1) else {
            return Reply::Handled;
        };
        let index = match (key, self.shown.chosen) {
            // Dipilih lagi, misalnya setelah gagal diambil.
            (Key::Enter | Key::Space, Some(index)) => {
                self.open(Tab::Lyrics);
                return Reply::Does(Action::Choose(index));
            }
            (Key::Up, Some(index)) => index.saturating_sub(1),
            (Key::Down, Some(index)) => (index + 1).min(last),
            (Key::Up | Key::Down | Key::Home, _) => 0,
            (Key::End, _) => last,
            _ => return Reply::Handled,
        };
        self.shows_focus = true;
        let (top, height) = (index as f64 * layout::RESULT, self.results().height);
        let least = top + layout::RESULT - height;
        self.results_offset = self.results_offset.max(least).min(top);
        self.scroll_results(0.0);
        Reply::Does(Action::Choose(index))
    }

    fn stops(&self) -> Vec<Stop> {
        let mut stops = Vec::new();
        if self.tabs().is_some() {
            stops.extend([Tab::Lyrics, Tab::Search].map(Stop::Tab));
        }
        let list = self.viewport();
        let mut buttons = self.layout.buttons.iter().peekable();
        if self.layout.search.is_some() {
            stops.extend([Field::Title, Field::Artist].map(Stop::Field));
            let search = buttons.next().map(|button| Stop::Button(button.action));
            stops.extend(search);
            stops.push(Stop::Results);
        }
        if self.layout.lyrics.is_some() {
            while let Some(button) = buttons.next_if(|button| button.area.y < list.y) {
                stops.push(Stop::Button(button.action));
            }
            if let Some(card) = &self.card {
                stops.push(Stop::Field(Field::Line));
                let buttons = card.buttons.iter();
                stops.extend(buttons.map(|button| Stop::Button(button.action)));
            } else {
                stops.push(Stop::Lines);
            }
            stops.extend(buttons.map(|button| Stop::Button(button.action)));
        }
        stops
    }

    fn is_usable(&self, stop: Stop) -> bool {
        match stop {
            Stop::Tab(_) | Stop::Field(_) => true,
            Stop::Results => !self.shown.results.is_empty(),
            Stop::Lines => !self.shown.verses.is_empty(),
            Stop::Button(action) => self.is_enabled(action),
        }
    }

    /// Yang dipilih keyboard harus ada di jendelanya.
    fn fix_focus(&mut self) {
        if self.stops().contains(&self.focus) {
            return;
        }
        self.focus = if self.card.is_some() {
            Stop::Field(Field::Line)
        } else if self.layout.lyrics.is_some() {
            Stop::Lines
        } else {
            Stop::Field(Field::Title)
        };
    }

    /// Ke perhentian berikutnya. Setelah yang terakhir, kembali ke yang pertama.
    fn step(&mut self, change: isize) {
        let stops = self.stops();
        let now = stops.iter().position(|stop| *stop == self.focus);
        let mut index = now.unwrap_or(0) as isize;
        for _ in 0..stops.len() {
            index = (index + change).rem_euclid(stops.len() as isize);
            let stop = stops[index as usize];
            if self.is_usable(stop) {
                self.focus = stop;
                self.shows_focus = true;
                return;
            }
        }
    }
}
