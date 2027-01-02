//! Isi jendela pengaturan: sidebar, bagian yang dipilih, dan akibat mouse serta keyboard di sana. Tidak
//! memanggil Windows selain untuk menggambar.

use std::time::{Duration, Instant};

use notch_tail_core::components::picker::{self, Outcome, Picker};
use notch_tail_core::components::scroller;
use notch_tail_core::components::title_bar::{self, HEIGHT as TITLE_BAR};
use notch_tail_core::notch::geometry::{Point, Rect, Size};
use notch_tail_core::strings::Strings;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{IDC_HAND, IDC_SIZENWSE};
use windows::core::{PCWSTR, Result};

use super::form::{Page, TEXT, Tools, Touch, slider_value};
use super::list::{List, Released};
use crate::components::button::icons;
use crate::components::{card, key};
use crate::features::music::Tab;
use crate::settings::board::{Board, Grip};
use crate::settings::page::{Control, Facts, Form, Request, Section};
use crate::settings::shortcuts::{self, Recorded, Stroke};
use crate::settings::{Chord, PLATFORM, Preview, Settings};
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{Canvas, Font, Writer};
use crate::utils::palette::{Palette, Theme};

const MARGIN: f64 = 24.0;
const SIDEBAR_WIDTH: f64 = 200.0;
const SIDEBAR_MARGIN: f64 = 10.0;
const SIDEBAR_ROW: f64 = 30.0;
const SIDEBAR_TITLE: f64 = 26.0;
/// Jarak isi bagian dari title bar.
const PAGE_TOP: f64 = 8.0;
/// Jarak pemilih warna dari kontrolnya, dan dari tepi jendela.
const POPUP_GAP: f64 = 6.0;
const POPUP_MARGIN: f64 = 8.0;
/// Jarak gulir untuk satu panah keyboard.
const LINE: f64 = 40.0;

const SECTION_TITLE: Font = Font::Bold(15.0);
const HEADING: Font = Font::Bold(11.0);

const SCROLLING: Curve = Curve::Ease(Duration::from_millis(160));
const SLIDING: Curve = Curve::Ease(Duration::from_millis(160));

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Close,
    Section(Section),
    /// Kontrol di baris ke sekian.
    Control(usize),
    Scroller,
}

/// Bagian yang menerima tombol keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Sidebar,
    Control(usize),
}

/// Pemilih warna yang sedang terbuka.
struct Palettes {
    /// Baris pemilik warnanya.
    row: usize,
    picker: Picker,
    area: Rect,
}

impl Palettes {
    fn local(&self, point: Point) -> Point {
        Point::new(point.x - self.area.x, point.y - self.area.y)
    }
}

pub struct View {
    writer: Writer,
    palette: Palette,
    size: Size,
    /// Piksel per poin.
    pixels: f64,
    section: Section,
    settings: Settings,
    facts: Facts,
    page: Page,
    scroll: Animated<f64>,
    /// Gulungan sidebar, di jendela yang terlalu pendek untuk semua bagiannya.
    sidebar_scroll: Animated<f64>,
    mouse: Option<Point>,
    /// Yang sedang ditekan dengan mouse.
    held: Option<Target>,
    /// Bagian kisi yang sedang diseret.
    grip: Option<Grip>,
    focus: Focus,
    /// Fokusnya hanya terlihat selama pengguna memakai keyboard.
    shows_focus: bool,
    list: Option<List>,
    colors: Option<Palettes>,
    /// Saklar yang baru diubah, dan letak kenopnya.
    sliding: Option<(usize, Animated<f64>)>,
    preview: Option<Preview>,
    /// Baris pintasan yang sedang menunggu kombinasi tombol.
    recording: Option<(usize, Chord)>,
}

impl View {
    pub fn new(theme: Theme, size: Size, now: Instant) -> Result<Self> {
        Ok(Self {
            writer: Writer::new()?,
            palette: Palette::new(theme),
            size,
            pixels: 1.0,
            section: Section::General,
            settings: Settings::default(),
            facts: Facts::new(&PLATFORM),
            page: Page::default(),
            scroll: Animated::new(0.0, now),
            sidebar_scroll: Animated::new(0.0, now),
            mouse: None,
            held: None,
            grip: None,
            focus: Focus::Sidebar,
            shows_focus: false,
            list: None,
            colors: None,
            sliding: None,
            preview: None,
            recording: None,
        })
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.palette = Palette::new(theme);
    }

    pub fn resize(&mut self, size: Size, pixels: f64, now: Instant) -> Result<()> {
        if (self.size, self.pixels) == (size, pixels) {
            return Ok(());
        }
        (self.size, self.pixels) = (size, pixels);
        self.close_popups();
        self.reveal(self.section, Curve::Jump, now);
        self.arrange(now)
    }

    /// Keadaan notch yang harus diperlihatkan sekarang.
    pub fn preview(&self) -> Option<Preview> {
        self.preview
    }

    /// Bagian yang sedang tampil.
    pub fn section(&self) -> Section {
        self.section
    }

    pub fn title(&self) -> &'static str {
        self.text().settings_title
    }

    fn text(&self) -> &'static Strings {
        self.settings.language.strings()
    }

    /// Jendelanya akan tampil lagi, di bagian yang terakhir dibuka.
    pub fn reopen(&mut self) {
        self.release_all();
        self.preview = self.section.preview();
    }

    /// Jendelanya kehilangan mouse dan keyboard.
    pub fn release_all(&mut self) {
        self.close_popups();
        self.held = None;
        self.grip = None;
        self.mouse = None;
    }

    fn close_popups(&mut self) {
        self.list = None;
        self.colors = None;
        self.recording = None;
    }

    /// Baris pintasan yang sedang menunggu kombinasi tombol.
    pub fn recording(&self) -> Option<usize> {
        self.recording.as_ref().map(|(row, _)| *row)
    }

    /// Satu tombol ditekan atau dilepas selama pintasannya direkam.
    pub fn record(&mut self, stroke: Stroke) -> Option<Request> {
        let (index, chord) = self.recording.as_mut()?;
        let row = &self.page.rows.get(*index)?.row;
        let request = if matches!(row.control, Control::Chord(_)) {
            match shortcuts::collect(chord, stroke) {
                Recorded::Waiting => return None,
                Recorded::Cancelled => None,
                Recorded::Done(chord) => row.held(chord),
            }
        } else {
            match shortcuts::record(stroke) {
                Recorded::Waiting => return None,
                Recorded::Cancelled => None,
                Recorded::Done(shortcut) => row.recorded(shortcut),
            }
        };
        self.recording = None;
        request
    }

    /// Daerah daftar pilihan atau pemilih warna yang sedang terbuka.
    fn popup_area(&self) -> Option<Rect> {
        let list = self.list.as_ref().map(|list| list.area);
        list.or_else(|| self.colors.as_ref().map(|colors| colors.area))
    }

    /// Tab YouTube yang ditawarkan sudah tidak sama dengan `tabs`. Selama sebuah daftar terbuka
    /// isinya dibiarkan, supaya pilihannya tidak berpindah di bawah kursor.
    pub fn has_old_tabs(&self, tabs: &[Tab]) -> bool {
        self.list.is_none() && self.facts.tabs != tabs
    }

    /// Menyamakan isinya dengan pengaturan.
    pub fn refresh(
        &mut self,
        settings: &Settings,
        facts: Option<Facts>,
        now: Instant,
    ) -> Result<()> {
        self.settings = settings.clone();
        if let Some(facts) = facts {
            // Daftar font hanya dibaca sekali, karena harus membuka semua file font.
            let families = self.facts.families.clone();
            self.facts = Facts { families, ..facts };
        }
        self.arrange(now)
    }

    fn arrange(&mut self, now: Instant) -> Result<()> {
        if self.section == Section::Lyrics && self.facts.families.is_empty() {
            self.facts.families = self.writer.families()?.into();
        }
        let form = Form::new(self.section, &self.settings, &self.facts);
        let width = self.size.width - SIDEBAR_WIDTH - 2.0 * MARGIN;
        let left = SIDEBAR_WIDTH + MARGIN;
        let page = Page::new(&self.writer, form, left, width)?;
        let old = std::mem::replace(&mut self.page, page);
        // Yang dipilih di daftarnya adalah nomor, yang sekarang bisa berarti pilihan lain.
        let row = |list: &List| self.page.rows.get(list.row);
        let list = self.list.take();
        self.list = list
            .filter(|list| row(list).is_some_and(|placed| list.belongs_to(&placed.row.control)));
        self.slide_switches(&old, now);
        let scroll = self.scroll.target().min(self.most_scroll());
        if scroll != self.scroll.target() {
            self.scroll.go(scroll, Curve::Jump, now);
        }
        if let Focus::Control(index) = self.focus
            && !self.is_usable(index)
        {
            self.focus = Focus::Sidebar;
        }
        Ok(())
    }

    /// Kenop saklar yang berubah bergeser ke letaknya yang baru.
    fn slide_switches(&mut self, old: &Page, now: Instant) {
        let position = |page: &Page, index: usize| match page.rows.get(index)?.row.control {
            Control::Switch(on, _) | Control::Login(on) => Some(if on { 1.0 } else { 0.0 }),
            _ => None,
        };
        if old.rows.len() != self.page.rows.len() {
            self.sliding = None;
            return;
        }
        for index in 0..old.rows.len() {
            let (Some(from), Some(to)) = (position(old, index), position(&self.page, index)) else {
                continue;
            };
            if from != to {
                let mut knob = Animated::new(from, now);
                knob.go(to, SLIDING, now);
                self.sliding = Some((index, knob));
            }
        }
    }

    fn is_usable(&self, index: usize) -> bool {
        let placed = self.page.rows.get(index);
        placed.is_some_and(|placed| placed.row.is_usable())
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let sliding = self.sliding.as_ref();
        self.scroll.is_moving(now)
            || self.sidebar_scroll.is_moving(now)
            || sliding.is_some_and(|(_, knob)| knob.is_moving(now))
    }

    // Letak setiap bagian.

    /// Baris sidebar, dari atas ke bawah, di letaknya sekarang.
    fn sidebar(&self, now: Instant) -> impl Iterator<Item = (Section, Rect)> {
        let scroll = (self.sidebar_scroll.at(now) * self.pixels).round() / self.pixels;
        self.sections().map(move |(section, row)| {
            let y = row.y + TITLE_BAR - scroll;
            (section, Rect { y, ..row })
        })
    }

    /// Tempat baris sidebar yang terlihat.
    fn sidebar_viewport(&self) -> Rect {
        Rect::new(0.0, TITLE_BAR, SIDEBAR_WIDTH, self.size.height - TITLE_BAR)
    }

    fn most_sidebar_scroll(&self) -> f64 {
        let bottom = self.sections().last().map(|(_, row)| row.y + row.height);
        scroller::most(
            self.sidebar_viewport(),
            bottom.unwrap_or(0.0) + SIDEBAR_MARGIN,
        )
    }

    /// Setiap bagian, dan barisnya dihitung dari bagian paling atas.
    fn sections(&self) -> impl Iterator<Item = (Section, Rect)> {
        let text = self.text();
        let mut y = 0.0;
        PLATFORM.sections().map(move |section| {
            if section.heading(&PLATFORM, text).is_some() {
                y += SIDEBAR_TITLE;
            }
            let width = SIDEBAR_WIDTH - 2.0 * SIDEBAR_MARGIN;
            let row = Rect::new(SIDEBAR_MARGIN, y, width, SIDEBAR_ROW - 2.0);
            y += SIDEBAR_ROW;
            (section, row)
        })
    }

    fn close_button(&self) -> Rect {
        title_bar::close_button(self.size.width)
    }

    /// Tempat isi bagian yang terlihat.
    fn viewport(&self) -> Rect {
        Rect::new(
            SIDEBAR_WIDTH,
            TITLE_BAR,
            self.size.width - SIDEBAR_WIDTH,
            self.size.height - TITLE_BAR,
        )
    }

    /// Tinggi seluruh isi bagiannya.
    fn whole(&self) -> f64 {
        PAGE_TOP + self.page.height + MARGIN
    }

    fn most_scroll(&self) -> f64 {
        scroller::most(self.viewport(), self.whole())
    }

    /// Letak titik asal halaman di jendela, dibulatkan ke piksel supaya semuanya bergeser bersama.
    fn page_top(&self, now: Instant) -> f64 {
        let scroll = (self.scroll.at(now) * self.pixels).round() / self.pixels;
        TITLE_BAR + PAGE_TOP - scroll
    }

    /// Batang gulir, bila isinya tidak muat.
    fn scroller(&self, now: Instant) -> Option<Rect> {
        scroller::bar(self.viewport(), self.whole(), self.scroll.at(now))
    }

    fn target_at(&self, point: Point, now: Instant) -> Option<Target> {
        if self.close_button().contains(point) {
            return Some(Target::Close);
        }
        if self.sidebar_viewport().contains(point) {
            let mut rows = self.sidebar(now);
            let found = rows.find(|(_, row)| row.contains(point));
            return found.map(|(section, _)| Target::Section(section));
        }
        if !self.viewport().contains(point) {
            return None;
        }
        if point.x >= self.size.width - scroller::WIDTH && self.most_scroll() > 0.0 {
            return Some(Target::Scroller);
        }
        let point = Point::new(point.x, point.y - self.page_top(now));
        self.page.control_at(point).map(Target::Control)
    }

    /// Menyeret titik ini memindahkan jendelanya.
    pub fn is_title_bar(&self, point: Point, now: Instant) -> bool {
        point.y < TITLE_BAR
            && self.target_at(point, now).is_none()
            && !self.popup_area().is_some_and(|area| area.contains(point))
    }

    /// Gambar kursornya di atas tautan dan kisi.
    pub fn cursor(&self, now: Instant) -> Option<PCWSTR> {
        let mouse = self.mouse.filter(|_| self.popup_area().is_none())?;
        let Target::Control(index) = self.target_at(mouse, now)? else {
            return None;
        };
        match self.page.rows[index].row.control {
            Control::Link(_) => Some(IDC_HAND),
            Control::Board(_) => self.grip_at(index, mouse, now).map(|_| IDC_SIZENWSE),
            _ => None,
        }
    }

    /// Bagian kisi di baris itu yang berada di `point`.
    fn grip_at(&self, index: usize, point: Point, now: Instant) -> Option<Grip> {
        let (board, point) = self.board(index, point, now)?;
        board.grip_at(point)
    }

    /// Kisi di baris itu, dan letak `point` di halamannya.
    fn board(&self, index: usize, point: Point, now: Instant) -> Option<(Board, Point)> {
        let placed = self.page.rows.get(index)?;
        let Control::Board(sizes) = placed.row.control else {
            return None;
        };
        let point = Point::new(point.x, point.y - self.page_top(now));
        Some((Board::new(sizes, placed.control), point))
    }

    // Mouse.

    pub fn press(&mut self, point: Point, now: Instant) -> Result<Option<Request>> {
        self.mouse = Some(point);
        self.shows_focus = false;
        if let Some(area) = self.popup_area() {
            // Klik di luar daftar atau pemilihnya hanya menutupnya.
            if !area.contains(point) {
                self.close_popups();
            }
            return Ok(self.pick_color(|picker, local| picker.press(local), point));
        }
        self.recording = None;
        self.held = self.target_at(point, now);
        match self.held {
            Some(Target::Section(section)) => {
                self.focus = Focus::Sidebar;
                self.show_section(section, now)?;
            }
            Some(Target::Control(index)) if self.board(index, point, now).is_some() => {
                self.grip = self.grip_at(index, point, now);
            }
            Some(Target::Control(index)) => {
                self.focus = Focus::Control(index);
                if matches!(self.page.rows[index].row.control, Control::Popup { .. }) {
                    self.held = None;
                    self.open_list(index, Some(point), now);
                }
            }
            _ => {}
        }
        Ok(self.drag(point, now))
    }

    pub fn moved(&mut self, point: Point, now: Instant) -> Option<Request> {
        self.mouse = Some(point);
        if let Some(list) = &mut self.list {
            list.moved(point);
            return None;
        }
        if self.colors.is_some() {
            return self.pick_color(Picker::moved, point);
        }
        self.drag(point, now)
    }

    /// Mouse di pemilih warna.
    fn pick_color(
        &mut self,
        act: impl FnOnce(&mut Picker, Point) -> Outcome,
        point: Point,
    ) -> Option<Request> {
        let colors = self.colors.as_mut()?;
        let local = colors.local(point);
        let outcome = act(&mut colors.picker, local);
        self.change_color(outcome)
    }

    pub fn left(&mut self) {
        self.mouse = None;
    }

    pub fn release(&mut self, point: Point, now: Instant) -> Option<Request> {
        if let Some(list) = &mut self.list {
            let row = list.row;
            return match list.released(point) {
                Released::StaysOpen => None,
                Released::Closes => {
                    self.list = None;
                    None
                }
                Released::Chooses(index) => self.choose(row, index),
            };
        }
        if let Some(colors) = &mut self.colors {
            colors.picker.release();
            return None;
        }
        self.grip = None;
        let held = self.held.take()?;
        if self.target_at(point, now) != Some(held) {
            return None;
        }
        match held {
            Target::Close => Some(Request::Close),
            Target::Control(index) => self.activate(index, now),
            Target::Section(_) | Target::Scroller => None,
        }
    }

    /// Slider, kisi, atau batang gulir yang sedang ditekan mengikuti kursor.
    fn drag(&mut self, point: Point, now: Instant) -> Option<Request> {
        match self.held? {
            Target::Scroller => {
                let scroll = scroller::dragged(self.viewport(), self.whole(), point.y);
                self.scroll.go(scroll, Curve::Jump, now);
                None
            }
            Target::Control(index) => {
                let placed = &self.page.rows[index];
                if let Some(grip) = self.grip {
                    let (board, point) = self.board(index, point, now)?;
                    let request = placed.row.sized(board.dragged(grip, point));
                    self.show_result(index);
                    return request;
                }
                let Control::Slider(number, _) = placed.row.control else {
                    return None;
                };
                self.slide_to(index, slider_value(placed.control, number, point.x))
            }
            Target::Close | Target::Section(_) => None,
        }
    }

    /// `change` positif menggulir ke bawah, dalam poin.
    pub fn wheel(&mut self, change: f64, now: Instant) {
        if let Some(list) = &mut self.list {
            list.scroll_by(change);
            if let Some(mouse) = self.mouse {
                list.moved(mouse);
            }
            return;
        }
        if self.colors.is_some() {
            return;
        }
        // Trackpad mengirim banyak geseran kecil, yang sudah halus dengan sendirinya.
        let curve = SCROLLING.when(change.abs() >= LINE);
        // Di atas sidebar yang semua barisnya terlihat, yang digulir tetap isi bagiannya.
        let over_sidebar = self.mouse.is_some_and(|mouse| mouse.x < SIDEBAR_WIDTH);
        if over_sidebar && self.most_sidebar_scroll() > 0.0 {
            self.scroll_sidebar(self.sidebar_scroll.target() + change, curve, now);
            return;
        }
        self.scroll_to(self.scroll.target() + change, curve, now);
    }

    fn scroll_sidebar(&mut self, scroll: f64, curve: Curve, now: Instant) {
        let scroll = scroll.clamp(0.0, self.most_sidebar_scroll());
        if scroll != self.sidebar_scroll.target() {
            self.sidebar_scroll.go(scroll, curve, now);
        }
    }

    /// Baris bagian itu terlihat di sidebar, beserta judul kelompoknya.
    fn reveal(&mut self, section: Section, curve: Curve, now: Instant) {
        let Some((_, row)) = self.sections().find(|(found, _)| *found == section) else {
            return;
        };
        let bottom = row.y + row.height + SIDEBAR_MARGIN;
        let (above, below) = (
            row.y - SIDEBAR_TITLE,
            bottom - self.sidebar_viewport().height,
        );
        let scroll = self.sidebar_scroll.target().max(below).min(above);
        self.scroll_sidebar(scroll, curve, now);
    }

    fn scroll_to(&mut self, scroll: f64, curve: Curve, now: Instant) {
        let scroll = scroll.clamp(0.0, self.most_scroll());
        if scroll != self.scroll.target() {
            self.scroll.go(scroll, curve, now);
        }
    }

    // Keyboard.

    pub fn key(&mut self, key: VIRTUAL_KEY, shift: bool, now: Instant) -> Result<Option<Request>> {
        if let Some(colors) = &mut self.colors {
            let outcome = self::key(key, shift).map(|key| colors.picker.key(key));
            return Ok(outcome.and_then(|outcome| self.change_color(outcome)));
        }
        if let Some(list) = &mut self.list {
            match key {
                VK_UP => list.step(-1),
                VK_DOWN => list.step(1),
                VK_PRIOR => list.step(-10),
                VK_NEXT => list.step(10),
                VK_HOME => list.step(isize::MIN),
                VK_END => list.step(isize::MAX),
                VK_ESCAPE | VK_TAB => self.list = None,
                // Bagian dari nama yang sedang diketik, yang diurus `letter`.
                VK_SPACE if list.is_typing(now) => {}
                VK_RETURN | VK_SPACE => {
                    let row = list.row;
                    return Ok(match list.highlighted {
                        Some(index) => self.choose(row, index),
                        None => None,
                    });
                }
                _ => {}
            }
            return Ok(None);
        }
        let height = self.viewport().height - LINE;
        let target = self.scroll.target();
        match key {
            VK_ESCAPE => return Ok(Some(Request::Close)),
            VK_TAB => self.move_focus(shift, now),
            VK_PRIOR => self.scroll_to(target - height, SCROLLING, now),
            VK_NEXT => self.scroll_to(target + height, SCROLLING, now),
            VK_HOME => self.scroll_to(0.0, SCROLLING, now),
            VK_END => self.scroll_to(f64::MAX, SCROLLING, now),
            _ => {
                return match self.focus {
                    Focus::Sidebar => self.sidebar_key(key, now),
                    Focus::Control(index) => Ok(self.control_key(index, key, now)),
                };
            }
        }
        Ok(None)
    }

    /// Huruf yang diketik saat daftar pilihan atau pemilih warna terbuka.
    pub fn letter(&mut self, letter: char, now: Instant) -> Option<Request> {
        if self.colors.is_some() {
            return self.write(letter.encode_utf8(&mut [0; 4]));
        }
        if let Some(list) = self.list.as_mut().filter(|_| !letter.is_control()) {
            // Di luar sebuah nama, spasi sudah memilih lewat `key`.
            if letter != ' ' || list.is_typing(now) {
                list.find(letter, now);
            }
        }
        None
    }

    /// Kode warna yang diketik atau ditempel.
    pub fn write(&mut self, text: &str) -> Option<Request> {
        let outcome = self.colors.as_mut()?.picker.write(text);
        self.change_color(outcome)
    }

    fn sidebar_key(&mut self, key: VIRTUAL_KEY, now: Instant) -> Result<Option<Request>> {
        let all: Vec<Section> = PLATFORM.sections().collect();
        let index = all.iter().position(|section| *section == self.section);
        let index = index.unwrap_or(0);
        let next = match key {
            VK_UP => index.saturating_sub(1),
            VK_DOWN => (index + 1).min(all.len() - 1),
            _ => return Ok(None),
        };
        self.shows_focus = true;
        if next != index {
            self.show_section(all[next], now)?;
            self.reveal(all[next], SCROLLING, now);
        }
        Ok(None)
    }

    fn control_key(&mut self, index: usize, key: VIRTUAL_KEY, now: Instant) -> Option<Request> {
        self.shows_focus = true;
        let steps = match key {
            VK_LEFT => -1.0,
            VK_RIGHT => 1.0,
            _ => 0.0,
        };
        match &self.page.rows.get(index)?.row.control {
            Control::Slider(number, value) if steps != 0.0 => {
                let (_, _, step) = number.range();
                self.slide_to(index, value + steps * step)
            }
            Control::Popup { .. } if matches!(key, VK_UP | VK_DOWN) => {
                self.open_list(index, None, now);
                None
            }
            _ => match key {
                VK_SPACE | VK_RETURN => self.activate(index, now),
                VK_UP => {
                    self.scroll_to(self.scroll.target() - LINE, SCROLLING, now);
                    None
                }
                VK_DOWN => {
                    self.scroll_to(self.scroll.target() + LINE, SCROLLING, now);
                    None
                }
                _ => None,
            },
        }
    }

    /// Ke kontrol berikutnya, lalu kembali ke sidebar.
    fn move_focus(&mut self, backward: bool, now: Instant) {
        let rows = self.page.rows.iter().enumerate();
        let usable = rows.filter(|(_, placed)| placed.row.takes_keys());
        let usable = usable.map(|(index, _)| index);
        let mut stops = vec![Focus::Sidebar];
        stops.extend(usable.map(Focus::Control));
        let current = stops.iter().position(|stop| *stop == self.focus);
        let current = current.unwrap_or(0);
        let step = if backward { stops.len() - 1 } else { 1 };
        self.focus = stops[(current + step) % stops.len()];
        self.shows_focus = true;
        if let Focus::Control(index) = self.focus {
            // Barisnya terlihat seluruhnya, dengan sedikit jarak.
            let Rect { y, height, .. } = self.page.rows[index].control;
            let middle = PAGE_TOP + y + height / 2.0;
            let (above, below) = (middle - LINE, middle + LINE - self.viewport().height);
            let scroll = self.scroll.target();
            self.scroll_to(scroll.max(below).min(above), SCROLLING, now);
        }
    }

    // Akibatnya.

    fn show_section(&mut self, section: Section, now: Instant) -> Result<()> {
        self.preview = section.preview();
        if section == self.section {
            return Ok(());
        }
        self.section = section;
        self.page = Page::default();
        self.scroll = Animated::new(0.0, now);
        self.arrange(now)
    }

    fn open_list(&mut self, index: usize, pressed_at: Option<Point>, now: Instant) {
        let placed = &self.page.rows[index];
        let Control::Popup {
            items, selected, ..
        } = &placed.row.control
        else {
            return;
        };
        let control = Rect {
            y: placed.control.y + self.page_top(now),
            ..placed.control
        };
        let choices = (items.clone(), *selected);
        self.list = Some(List::new(index, choices, control, self.size, pressed_at));
    }

    /// Di bawah kontrolnya, atau di atasnya bila tidak muat.
    fn open_colors(&mut self, row: usize, now: Instant) {
        let placed = &self.page.rows[row];
        let Control::Color(color, _) = placed.row.control else {
            return;
        };
        let Rect {
            x,
            y,
            width,
            height,
        } = placed.control;
        let y = y + self.page_top(now);
        let lowest = self.size.height - POPUP_MARGIN - picker::SIZE.height;
        let below = y + height + POPUP_GAP;
        let top = if below <= lowest {
            below
        } else {
            y - POPUP_GAP - picker::SIZE.height
        };
        let area = Rect::new(
            x + width - picker::SIZE.width,
            top.clamp(POPUP_MARGIN, lowest),
            picker::SIZE.width,
            picker::SIZE.height,
        );
        self.colors = Some(Palettes {
            row,
            picker: Picker::new(color),
            area,
        });
    }

    fn change_color(&mut self, outcome: Outcome) -> Option<Request> {
        let row = self.colors.as_ref()?.row;
        if outcome.closes {
            self.colors = None;
        }
        let request = self.page.rows.get(row)?.row.colored(outcome.color?);
        self.show_result(row);
        request
    }

    /// Memilih satu isi popup di baris itu.
    fn choose(&mut self, row: usize, index: usize) -> Option<Request> {
        self.list = None;
        let request = self.page.rows.get(row)?.row.chosen(index);
        self.show_result(row);
        request
    }

    fn slide_to(&mut self, row: usize, value: f64) -> Option<Request> {
        let request = self.page.rows.get(row)?.row.slid(value);
        self.show_result(row);
        request
    }

    fn activate(&mut self, index: usize, now: Instant) -> Option<Request> {
        let row = &self.page.rows.get(index)?.row;
        let request = row.pressed();
        match row.control {
            Control::Shortcut(..) | Control::Chord(_) => {
                self.recording = Some((index, Chord::default()));
                return None;
            }
            Control::Popup { .. } => self.open_list(index, None, now),
            Control::Color(..) => self.open_colors(index, now),
            _ if request.is_none() => return None,
            _ => {}
        }
        if !matches!(self.page.rows[index].row.control, Control::Popup { .. }) {
            self.show_result(index);
        }
        request
    }

    /// Notch memperlihatkan hasil pengaturan di baris itu.
    fn show_result(&mut self, row: usize) {
        let placed = self.page.rows.get(row);
        if let Some(preview) = placed.and_then(|placed| placed.row.preview) {
            self.preview = Some(preview);
        }
    }

    // Gambarnya.

    pub fn draw(
        &self,
        canvas: &Canvas,
        app_icon: Option<&ID2D1Bitmap1>,
        now: Instant,
    ) -> Result<()> {
        let palette = &self.palette;
        let tools = &Tools {
            canvas,
            writer: &self.writer,
            palette,
            app_icon,
        };
        let Size { width, height } = self.size;
        canvas.rounded(Rect::new(0.0, 0.0, width, height), 0.0, palette.page);
        self.draw_sidebar(tools, now)?;
        let title = self
            .writer
            .line(self.section.title(self.text()), SECTION_TITLE)?;
        let y = (TITLE_BAR - title.size.height) / 2.0;
        canvas.write(&title, Point::new(SIDEBAR_WIDTH + MARGIN, y), palette.label);

        let target = self.mouse.and_then(|mouse| self.target_at(mouse, now));
        let target = target.filter(|_| self.popup_area().is_none());
        let hovered_grip = match (target, self.mouse) {
            (Some(Target::Control(index)), Some(mouse)) => self.grip_at(index, mouse, now),
            _ => None,
        };
        let viewport = self.viewport();
        canvas.within(viewport, |canvas| {
            let origin = Point::new(0.0, self.page_top(now));
            canvas.scaled(origin, 1.0, |_| {
                let touch = Touch {
                    hovered: match target {
                        Some(Target::Control(index)) => Some(index),
                        _ => None,
                    },
                    focused: match self.focus {
                        Focus::Control(index) if self.shows_focus => Some(index),
                        _ => None,
                    },
                    sliding: self
                        .sliding
                        .as_ref()
                        .map(|(index, knob)| (*index, knob.at(now))),
                    recording: self
                        .recording()
                        .map(|index| (index, self.text().press_keys)),
                    part: self.grip.or(hovered_grip).map(|grip| grip.part),
                };
                self.page.draw(tools, touch)
            })
        })?;
        if self.scroll.at(now) > 0.0 {
            let line = Rect::new(viewport.x, viewport.y, viewport.width, 1.0);
            canvas.rounded(line, 0.0, palette.line);
        }
        if let Some(bar) = self.scroller(now) {
            let held = self.held == Some(Target::Scroller) || target == Some(Target::Scroller);
            scroller::draw(&tools.brush(), palette, bar, held);
        }

        let (close, is_closing) = (self.close_button(), target == Some(Target::Close));
        title_bar::draw_close(&tools.brush(), palette, close, is_closing);
        if let Some(list) = &self.list {
            list.draw(tools)?;
        }
        if let Some(Palettes { picker, area, .. }) = &self.colors {
            card::shadow(canvas, *area, 1.0)?;
            card::fill(canvas, palette, *area);
            picker.draw(&tools.brush(), palette, Point::new(area.x, area.y));
        }
        Ok(())
    }

    fn draw_sidebar(&self, tools: &Tools, now: Instant) -> Result<()> {
        let &Tools {
            canvas, palette, ..
        } = tools;
        let height = self.size.height;
        canvas.rounded(
            Rect::new(0.0, 0.0, SIDEBAR_WIDTH, height),
            0.0,
            palette.sidebar,
        );
        canvas.rounded(
            Rect::new(SIDEBAR_WIDTH - 1.0, 0.0, 1.0, height),
            0.0,
            palette.line,
        );
        canvas.within(self.sidebar_viewport(), |_| self.draw_sections(tools, now))
    }

    fn draw_sections(&self, tools: &Tools, now: Instant) -> Result<()> {
        let &Tools {
            canvas, palette, ..
        } = tools;
        let text = self.text();
        let hovered = self.mouse.and_then(|mouse| self.target_at(mouse, now));
        for (section, row) in self.sidebar(now) {
            if let Some(heading) = section.heading(&PLATFORM, text) {
                let heading = self.writer.line(heading, HEADING)?;
                let y = row.y - heading.size.height - 3.0;
                canvas.write(&heading, Point::new(row.x + 8.0, y), palette.secondary);
            }
            let radius = 6.0;
            let paint = if section == self.section {
                canvas.rounded(row, radius, palette.accent);
                palette.on_accent
            } else {
                if hovered == Some(Target::Section(section)) && self.popup_area().is_none() {
                    canvas.rounded(row, radius, palette.hovered);
                }
                palette.label
            };
            let icon = Rect::new(row.x + 6.0, row.y, 24.0, row.height);
            tools.icon(glyph(section), 14.0, icon, paint)?;
            let title = self.writer.line(section.title(text), TEXT)?;
            let y = row.y + (row.height - title.size.height) / 2.0;
            canvas.write(&title, Point::new(row.x + 36.0, y), paint);
            if section == self.section && self.shows_focus && self.focus == Focus::Sidebar {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = row;
                let ring = Rect::new(x - 3.0, y - 3.0, width + 6.0, height + 6.0);
                canvas.bordered(ring, radius + 3.0, 2.0, palette.label);
            }
        }
        Ok(())
    }
}

/// Ikon bagian itu di sidebar.
fn glyph(section: Section) -> char {
    match section {
        Section::General => icons::SETTINGS,
        Section::Appearance => icons::PALETTE,
        Section::Placement => icons::MOVE,
        Section::Behavior => icons::TOUCH,
        Section::Games => icons::GAME,
        Section::Player => icons::PLAYER,
        Section::Lyrics => icons::LYRICS,
        Section::Overlay => icons::OVERLAY,
        Section::Hud => icons::LOUD,
        Section::Battery => icons::BATTERY,
        Section::Shelf => icons::SHELF,
        Section::Calendar => icons::CALENDAR,
        Section::Mirror => icons::CAMERA,
        Section::About => icons::INFO,
    }
}

/// Yang dilihat tes.
#[cfg(test)]
impl View {
    pub fn colors_area(&self) -> Option<Rect> {
        self.colors.as_ref().map(|colors| colors.area)
    }

    pub fn know(&mut self, facts: Facts) {
        self.facts = facts;
    }

    /// Menggulir sidebar sampai bagian itu terlihat, lalu memberi tahu letaknya.
    pub fn section_row(&mut self, section: Section, now: Instant) -> Point {
        self.reveal(section, Curve::Jump, now);
        let row = self.sidebar(now).find(|(found, _)| *found == section);
        let (_, row) = row.expect("semua bagian ada di sidebar");
        Point::new(row.x + 20.0, row.y + 10.0)
    }

    /// Bagian yang dipilih terlihat di sidebar.
    pub fn check_section(&self, now: Instant) {
        let section = self.section;
        let row = self.sidebar(now).find(|(found, _)| *found == section);
        let (_, Rect { y, height, .. }) = row.expect("semua bagian ada di sidebar");
        let inside = y >= TITLE_BAR && y + height <= self.size.height;
        assert!(inside, "{section:?} di {y}");
    }

    pub fn control(&self, title: &str, now: Instant) -> Option<Point> {
        let mut rows = self.page.rows.iter();
        let Rect {
            x,
            y,
            width,
            height,
        } = rows.find(|placed| placed.row.title == title)?.control;
        Some(Point::new(
            x + width / 2.0,
            y + height / 2.0 + self.page_top(now),
        ))
    }

    pub fn check_layout(&self) {
        let right = self.size.width - MARGIN;
        for placed in &self.page.rows {
            let title = placed.title_area();
            let Rect { x, y, width, .. } = placed.control;
            let name = &placed.row.title;
            if matches!(placed.row.control, Control::Board(_)) {
                assert!(title.y + title.height < y, "{name}");
            } else if width > 0.0 && !name.is_empty() {
                assert!(title.x + title.width <= x, "{name}");
            }
            assert!(x + width <= right && x >= SIDEBAR_WIDTH + MARGIN, "{name}");
            assert!(title.x + title.width <= right, "{name}");
        }
        for pair in self.page.rows.windows(2) {
            let (above, below) = (pair[0].title_area(), pair[1].title_area());
            assert!(
                above.y + above.height <= below.y + 0.5,
                "{}",
                pair[1].row.title
            );
        }
    }

    /// Kontrol yang dipilih dengan keyboard terlihat di jendela.
    pub fn check_focus(&self, now: Instant) {
        if let Focus::Control(index) = self.focus {
            let Rect { y, height, .. } = self.page.rows[index].control;
            let y = y + self.page_top(now);
            let name = &self.page.rows[index].row.title;
            assert!(y >= TITLE_BAR && y + height <= self.size.height, "{name}");
        }
    }
}
