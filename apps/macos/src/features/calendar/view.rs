//! Kalender di samping pemutar: roda tanggal dan daftar acara.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSColor, NSEvent, NSFont, NSFontWeightLight,
    NSFontWeightRegular, NSFontWeightSemibold, NSImage, NSScrollElasticity, NSScrollView,
    NSTextAlignment, NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CAGradientLayer;

use crate::components::button::IconButton;
use crate::features::calendar::{self, Access, Agenda, Event, Kind, List, Request};
use crate::settings::{Color, Settings, accent_color};
use crate::utils::animation::change;
use crate::utils::drawing::medium;
use crate::utils::drawing::{Paragraph, image, rounded_fill, symbol, text_size};
use notch_tail_core::strings::Strings;

const PAST_DAYS: usize = 7;
const DAYS: usize = PAST_DAYS + 1 + 14;
/// Satu tanggal di roda.
const DAY: NSSize = NSSize::new(28.0, 48.0);
const DAY_CIRCLE: f64 = 20.0;
/// Tepi roda yang memudar.
const FADE: f64 = 20.0;
const HEADER_HEIGHT: f64 = 50.0;
const HEADER_GAP: f64 = 8.0;
/// Roda bergerak ke tanggal terdekat setelah diam selama ini.
const SETTLE_DELAY: Duration = Duration::from_millis(150);
const SCROLL_DURATION: Duration = Duration::from_millis(250);
/// Jarak isi baris dari tepi atas dan bawahnya.
const ROW_PADDING: f64 = 5.0;
const ROW_GAP: f64 = 7.0;
const BAR_WIDTH: f64 = 3.0;
const TOGGLE: f64 = 14.0;
/// Acara yang sudah lewat, dan pengingat yang sudah selesai.
const PAST_ALPHA: f64 = 0.6;
const COMPLETED_ALPHA: f64 = 0.4;

/// Tanggal yang dipilih, awal hari ini, bahasa, dan warna aksen di roda.
type Days = (usize, f64, &'static str, Option<Color>);

/// Yang menentukan isi daftar acara.
#[derive(PartialEq)]
struct Shown {
    version: u64,
    day: usize,
    settings: Settings,
    width: f64,
    /// Acara yang lewat meredup, jadi daftarnya digambar ulang setiap menit.
    minute: i64,
}

pub struct CalendarView {
    root: Retained<NSView>,
    month: Retained<IconButton>,
    /// Membatasi roda dan memudarkan tepinya.
    wheel_window: Retained<NSView>,
    fade: Retained<CAGradientLayer>,
    wheel: Retained<NSScrollView>,
    days: Vec<Retained<IconButton>>,
    list: Retained<NSScrollView>,
    rows: Retained<NSView>,
    /// Tampil bila tidak ada acara, atau izinnya belum diberikan.
    empty: Retained<IconButton>,

    source: OnceCell<(Arc<Mutex<Agenda>>, Sender<Request>)>,
    events: RefCell<Vec<Event>>,
    lists: RefCell<Vec<List>>,
    access: Cell<[Access; 2]>,
    selected: Cell<usize>,
    /// Tanggal dan pengaturan yang sedang digambar.
    drawn_days: Cell<Option<Days>>,
    shown: RefCell<Option<Shown>>,
    /// Roda sedang digerakkan oleh aplikasi ini sampai saat itu.
    moving_until: Cell<Option<Instant>>,
    /// Letak roda, dan sejak kapan.
    wheel_at: Cell<(f64, Instant)>,
}

impl CalendarView {
    pub fn new(parent: &NSView) -> Self {
        let mtm = parent.mtm();
        let root = NSView::new(mtm);
        root.setHidden(true);
        parent.addSubview(&root);
        let month = IconButton::new(&root, sel!(chooseToday:));
        let wheel_window = NSView::new(mtm);
        wheel_window.setWantsLayer(true);
        root.addSubview(&wheel_window);
        let fade = CAGradientLayer::new();
        let (clear, solid) = (NSColor::clearColor(), NSColor::blackColor());
        let colors = [&clear, &solid, &solid, &clear].map(|color| color.CGColor());
        // SAFETY: `colors` memang berisi CGColor, dan mask hanya dipakai oleh layer ini.
        unsafe {
            fade.setColors(Some(&NSArray::from_slice(
                &colors.each_ref().map(|color| (**color).as_ref()),
            )));
            if let Some(layer) = wheel_window.layer() {
                layer.setMask(Some(&fade));
            }
        }
        fade.setStartPoint(NSPoint::new(0.0, 0.5));
        fade.setEndPoint(NSPoint::new(1.0, 0.5));
        let wheel = scroll_view(&wheel_window);
        wheel.setVerticalScrollElasticity(NSScrollElasticity::None);
        let strip = NSView::new(mtm);
        wheel.setDocumentView(Some(&strip));
        let days = (0..DAYS as isize)
            .map(|index| {
                let day = IconButton::new(&strip, sel!(chooseDay:));
                day.setTag(index);
                day
            })
            .collect();
        let list = scroll_view(&root);
        list.setHorizontalScrollElasticity(NSScrollElasticity::None);
        let rows = NSView::new(mtm);
        list.setDocumentView(Some(&rows));
        Self {
            month,
            wheel_window,
            fade,
            wheel,
            days,
            list,
            rows,
            empty: IconButton::new(&root, sel!(openCalendarAccess:)),
            root,
            source: OnceCell::new(),
            events: RefCell::default(),
            lists: RefCell::default(),
            access: Cell::default(),
            selected: Cell::new(PAST_DAYS),
            drawn_days: Cell::default(),
            shown: RefCell::default(),
            moving_until: Cell::default(),
            wheel_at: Cell::new((0.0, Instant::now())),
        }
    }

    pub fn hide(&self) {
        self.root.setHidden(true);
    }

    /// Kembali ke hari ini. Dipanggil saat notch terbuka.
    pub fn open(&self) {
        self.selected.set(PAST_DAYS);
        self.scroll_to_day(false);
        self.request();
    }

    pub fn choose_day(&self, index: usize) {
        if self.selected.replace(index) != index {
            self.request();
        }
        self.scroll_to_day(true);
    }

    pub fn choose_today(&self) {
        self.choose_day(PAST_DAYS);
    }

    /// Alamat acara itu di aplikasi Kalender atau Pengingat.
    pub fn url(&self, index: usize) -> Option<String> {
        let events = self.events.borrow();
        events.get(index).map(|event| event.url.clone())
    }

    pub fn toggle_reminder(&self, index: usize) {
        let mut events = self.events.borrow_mut();
        let (Some(event), Some((_, requests))) = (events.get_mut(index), self.source.get()) else {
            return;
        };
        if let Kind::Reminder { completed } = &mut event.kind {
            *completed = !*completed;
            let _ = requests.send(Request::Complete {
                id: event.id.clone(),
                completed: *completed,
            });
        }
    }

    pub fn lists(&self) -> Vec<List> {
        self.lists.borrow().clone()
    }

    pub fn access(&self) -> [Access; 2] {
        self.access.get()
    }

    /// Membaca kalender. Izinnya diminta di sini untuk pertama kali, jadi hanya bila pengguna
    /// menyalakan kalender. Mengembalikan `true` bila daftar kalender atau izinnya berubah.
    pub fn follow(&self) -> bool {
        if self.source.get().is_none() {
            let _ = self.source.set(calendar::start());
            self.request();
        }
        let (agenda, _) = self.source.get().expect("baru saja diisi");
        let agenda = agenda.lock().unwrap();
        let access = self.access.replace(agenda.access) != agenda.access;
        let lists = *self.lists.borrow() != agenda.lists;
        if lists {
            self.lists.replace(agenda.lists.clone());
        }
        access || lists
    }

    fn request(&self) {
        if let Some((_, requests)) = self.source.get() {
            let day = calendar::day(now(), self.selected.get() as isize - PAST_DAYS as isize);
            // Penerimanya hanya berhenti bersama aplikasi ini.
            let _ = requests.send(Request::Show(day));
        }
    }

    /// Dipanggil tiap tick selama kalendernya tampil.
    pub fn show(&self, frame: NSRect, settings: &Settings, text: &'static Strings) {
        self.root.setHidden(false);
        if self.root.frame() != frame {
            self.root.setFrame(frame);
            self.drawn_days.take();
        }
        let today = calendar::day(now(), 0).start;
        self.show_days(today, settings, text);
        self.follow_wheel();
        self.show_events(settings, text);
    }

    fn show_days(&self, today: f64, settings: &Settings, text: &'static Strings) {
        let selected = self.selected.get();
        let drawn = Some((selected, today, text.locale, settings.accent));
        let old = self.drawn_days.replace(drawn);
        if old == drawn {
            return;
        }
        if old.is_some_and(|old| old.1 != today) {
            // Tengah malam lewat selama notch terbuka.
            self.request();
        }
        let time = |index: usize| {
            let offset = index as isize - PAST_DAYS as isize;
            calendar::day(today, offset).start
        };
        let month = month_image(time(selected), text);
        let NSSize { width, height } = self.root.frame().size;
        let top = height - HEADER_HEIGHT;
        self.month.setFrame(NSRect::new(
            NSPoint::new(0.0, height - month.size().height),
            month.size(),
        ));
        self.month.setImage(Some(&month));
        self.month
            .set_label(&calendar::format_date(time(selected), "MMMMy", text.locale));

        let left = month.size().width + HEADER_GAP;
        let size = NSSize::new(width - left, HEADER_HEIGHT);
        let bounds = NSRect::new(NSPoint::ZERO, size);
        let resized = self.wheel_window.frame().size != size;
        self.wheel_window
            .setFrame(NSRect::new(NSPoint::new(left, top), size));
        change(None, || {
            self.fade.setFrame(bounds);
            let edge = FADE / size.width;
            let stops = [0.0, edge, 1.0 - edge, 1.0].map(objc2_foundation::NSNumber::new_f64);
            self.fade
                .setLocations(Some(&NSArray::from_retained_slice(&stops)));
        });
        self.wheel.setFrame(bounds);
        self.list
            .setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(width, top)));
        self.empty.setFrame(self.list.frame());

        // Ruang di kedua ujung, supaya tanggal pertama dan terakhir bisa berada di tengah.
        let margin = (size.width - DAY.width) / 2.0;
        if let Some(strip) = self.wheel.documentView() {
            let length = DAYS as f64 * DAY.width + 2.0 * margin;
            strip.setFrameSize(NSSize::new(length, size.height));
        }
        let same = (today, text.locale, settings.accent);
        let redraw_all = old.is_none_or(|old| (old.1, old.2, old.3) != same);
        let accent = accent_color(settings);
        for (index, day) in self.days.iter().enumerate() {
            let x = margin + index as f64 * DAY.width;
            day.setFrame(NSRect::new(NSPoint::new(x, size.height - DAY.height), DAY));
            let changed = old.is_some_and(|old| old.0 == index) || index == selected;
            if redraw_all || changed {
                let time = time(index);
                let marks = (index == PAST_DAYS, index == selected);
                let picture = day_image(time, marks, &accent, text);
                day.setImage(Some(&picture));
                day.set_label(&calendar::format_date(time, "EEEEdMMMM", text.locale));
            }
        }
        if resized {
            self.scroll_to_day(false);
        }
    }

    /// Memilih tanggal yang digulir ke tengah roda.
    fn follow_wheel(&self) {
        let now = Instant::now();
        let x = self.wheel.documentVisibleRect().origin.x;
        let (old, since) = self.wheel_at.get();
        if old != x {
            self.wheel_at.set((x, now));
        }
        if self.moving_until.get().is_some_and(|until| now < until) {
            return;
        }
        self.moving_until.take();
        let index = ((x / DAY.width).round().max(0.0) as usize).min(DAYS - 1);
        if self.selected.replace(index) != index {
            self.request();
        }
        let resting = old == x && now - since >= SETTLE_DELAY;
        if resting && x != index as f64 * DAY.width && NSEvent::pressedMouseButtons() == 0 {
            self.scroll_to_day(true);
        }
    }

    fn scroll_to_day(&self, animated: bool) {
        let target = NSPoint::new(self.selected.get() as f64 * DAY.width, 0.0);
        let clip = self.wheel.contentView();
        if animated {
            NSAnimationContext::beginGrouping();
            NSAnimationContext::currentContext().setDuration(SCROLL_DURATION.as_secs_f64());
            clip.animator().setBoundsOrigin(target);
            NSAnimationContext::endGrouping();
        } else {
            clip.setBoundsOrigin(target);
        }
        let wait = if animated {
            2 * SCROLL_DURATION
        } else {
            Duration::ZERO
        };
        self.moving_until.set(Some(Instant::now() + wait));
    }

    fn show_events(&self, settings: &Settings, text: &'static Strings) {
        let Some((agenda, _)) = self.source.get() else {
            return;
        };
        let agenda = agenda.lock().unwrap();
        let now = now();
        let day = self.selected.get();
        let shown = Shown {
            version: agenda.version,
            day,
            settings: settings.clone(),
            width: self.root.frame().size.width,
            minute: (now / 60.0) as i64,
        };
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        // Isi hari yang baru dipilih belum tentu sudah sampai.
        let offset = day as isize - PAST_DAYS as isize;
        if agenda.version == 0 || agenda.day != calendar::day(now, offset).start {
            return;
        }
        let events: Vec<_> = agenda
            .events
            .iter()
            .filter(|event| event.is_shown(settings))
            .cloned()
            .collect();
        drop(agenda);
        let is_new = {
            let old = self.shown.borrow();
            *self.events.borrow() != events || old.as_ref().is_none_or(|old| old.day != day)
        };
        self.shown.replace(Some(shown));
        self.fill(&events, now, settings, text);
        if is_new && settings.scroll_to_next {
            self.scroll_to_event(calendar::most_relevant(&events, now).unwrap_or(0));
        } else if is_new {
            self.scroll_to_event(0);
        }
        self.events.replace(events);
    }

    fn fill(&self, events: &[Event], now: f64, settings: &Settings, text: &'static Strings) {
        for row in self.rows.subviews().iter() {
            row.removeFromSuperview();
        }
        let NSSize { width, height } = self.list.frame().size;
        self.list.setHidden(events.is_empty());
        self.empty.setHidden(!events.is_empty());
        if events.is_empty() {
            let denied = self.access.get()[0] == Access::Denied;
            let title = if denied {
                text.calendar_denied
            } else {
                text.no_events[usize::from(self.selected.get() != PAST_DAYS)]
            };
            let (icon, note) = if denied {
                ("calendar.badge.exclamationmark", text.open_system_settings)
            } else {
                ("calendar.badge.checkmark", text.free_time)
            };
            // Tombol yang dimatikan digambar redup, jadi yang dilepas hanya action-nya.
            // SAFETY: delegate aplikasi punya action ini.
            unsafe {
                self.empty
                    .setAction(denied.then_some(sel!(openCalendarAccess:)));
            }
            self.empty
                .setImage(Some(&empty_image(icon, title, note, width)));
            self.empty.set_label(title);
            return;
        }

        let is_today = self.selected.get() == PAST_DAYS;
        let rows: Vec<_> = events
            .iter()
            .map(|event| Row::new(event, width, now, is_today, settings, text))
            .collect();
        let total: f64 = rows.iter().map(|row| row.height).sum();
        // Titik asal view ini di kiri bawah, jadi baris pertama berada di puncaknya.
        let mut top = total.max(height);
        self.rows.setFrameSize(NSSize::new(width, top));
        for (index, (row, event)) in rows.iter().zip(events).enumerate() {
            top -= row.height;
            let button = IconButton::new(&self.rows, sel!(openEvent:));
            button.setTag(index as isize);
            button.setFrame(NSRect::new(
                NSPoint::new(row.left, top),
                NSSize::new(width - row.left, row.height),
            ));
            button.setImage(Some(&row.draw(index > 0)));
            button.set_label(&format!("{}, {}", event.title, row.times.join(" ")));
            if let Kind::Reminder { completed } = event.kind {
                let toggle = IconButton::new(&self.rows, sel!(toggleReminder:));
                toggle.setTag(index as isize);
                toggle.setFrame(NSRect::new(
                    NSPoint::new(0.0, top),
                    NSSize::new(TOGGLE, row.height),
                ));
                toggle.setImage(Some(&toggle_image(&row.color, completed)));
                toggle.set_label(text.complete[usize::from(completed)]);
            }
        }
    }

    /// Menaruh acara itu di puncak daftar.
    fn scroll_to_event(&self, index: usize) {
        let buttons = self.rows.subviews();
        let row = buttons
            .iter()
            .filter(|view| view.frame().size.width > TOGGLE)
            .nth(index);
        let Some(row) = row else {
            return;
        };
        let frame = row.frame();
        let top = frame.origin.y + frame.size.height;
        let y = (top - self.list.frame().size.height).max(0.0);
        self.list
            .contentView()
            .setBoundsOrigin(NSPoint::new(0.0, y));
    }
}

fn now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.expect("jam setelah 1970").as_secs_f64()
}

fn scroll_view(parent: &NSView) -> Retained<NSScrollView> {
    let view = NSScrollView::new(parent.mtm());
    view.setDrawsBackground(false);
    parent.addSubview(&view);
    view
}

fn gray() -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(0.65, 1.0)
}

/// Bulan di atas tahun.
fn month_image(time: f64, text: &Strings) -> Retained<NSImage> {
    // SAFETY: konstanta AppKit.
    let (semibold, light) = unsafe { (NSFontWeightSemibold, NSFontWeightLight) };
    let fonts = [semibold, light].map(|weight| NSFont::systemFontOfSize_weight(15.0, weight));
    let words = ["MMM", "y"].map(|template| calendar::format_date(time, template, text.locale));
    let [month, year] = [0, 1].map(|index| text_size(&words[index], &fonts[index]));
    let width = month.width.max(year.width).ceil();
    let size = NSSize::new(width, (month.height + year.height).ceil());
    image(size, || {
        crate::utils::drawing::draw_text(
            &words[0],
            &fonts[0],
            &NSColor::whiteColor(),
            NSPoint::new(0.0, year.height),
        );
        crate::utils::drawing::draw_text(&words[1], &fonts[1], &gray(), NSPoint::ZERO);
    })
}

fn day_image(
    time: f64,
    (today, selected): (bool, bool),
    accent: &NSColor,
    text: &Strings,
) -> Retained<NSImage> {
    let color = |white: f64| {
        if selected {
            NSColor::whiteColor()
        } else {
            NSColor::colorWithWhite_alpha(white, 1.0)
        }
    };
    // SAFETY: konstanta AppKit.
    let small = NSFont::systemFontOfSize_weight(10.0, unsafe { NSFontWeightRegular });
    let body = NSFont::systemFontOfSize_weight(13.0, medium());
    let centered = |text: &str, font: &NSFont, color: &NSColor, middle: f64| {
        let height = text_size(text, font).height;
        Paragraph {
            text,
            font,
            color,
            alignment: NSTextAlignment::Center,
            lines: 1,
        }
        .draw(NSRect::new(
            NSPoint::new(0.0, middle - height / 2.0),
            NSSize::new(DAY.width, height),
        ));
    };
    image(DAY, || {
        if selected {
            let bounds = NSRect::new(NSPoint::ZERO, DAY);
            rounded_fill(bounds, 8.0, &accent.colorWithAlphaComponent(0.25));
        }
        let middle = 4.0 + DAY_CIRCLE / 2.0;
        if today {
            let circle = NSRect::new(
                NSPoint::new((DAY.width - DAY_CIRCLE) / 2.0, 4.0),
                NSSize::new(DAY_CIRCLE, DAY_CIRCLE),
            );
            rounded_fill(circle, DAY_CIRCLE / 2.0, accent);
        }
        let number = calendar::format_date(time, "d", text.locale);
        centered(
            &number,
            &body,
            &color(if today { 0.9 } else { 0.65 }),
            middle,
        );
        let weekday = calendar::format_date(time, "EEE", text.locale);
        centered(&weekday, &small, &color(0.65), DAY.height - 10.0);
    })
}

fn empty_image(icon: &str, title: &str, note: &str, width: f64) -> Retained<NSImage> {
    let size = NSSize::new(width, 64.0);
    let fonts = [11.0, 10.0].map(|size| NSFont::systemFontOfSize_weight(size, medium()));
    // SAFETY: konstanta AppKit.
    let icon = symbol(icon, 22.0, unsafe { NSFontWeightRegular }, &gray());
    image(size, || {
        let NSSize {
            width: icon_width,
            height,
        } = icon.size();
        icon.drawInRect(NSRect::new(
            NSPoint::new((width - icon_width) / 2.0, size.height - height),
            icon.size(),
        ));
        let lines = [(title, NSColor::whiteColor(), 16.0), (note, gray(), 0.0)];
        for ((text, color, y), font) in lines.iter().zip(&fonts) {
            Paragraph {
                text,
                font,
                color,
                alignment: NSTextAlignment::Center,
                lines: 1,
            }
            .draw(NSRect::new(NSPoint::new(0.0, *y), NSSize::new(width, 14.0)));
        }
    })
}

fn toggle_image(color: &NSColor, completed: bool) -> Retained<NSImage> {
    image(NSSize::new(TOGGLE, TOGGLE), || {
        let circle = |side: f64| {
            let inset = (TOGGLE - side) / 2.0;
            NSRect::new(NSPoint::new(inset, inset), NSSize::new(side, side))
        };
        rounded_fill(circle(TOGGLE), TOGGLE / 2.0, color);
        rounded_fill(circle(TOGGLE - 4.0), TOGGLE, &NSColor::blackColor());
        if completed {
            rounded_fill(circle(8.0), 4.0, color);
        }
    })
}

/// Satu acara atau pengingat, siap digambar.
struct Row<'a> {
    event: &'a Event,
    times: Vec<&'a str>,
    color: Retained<NSColor>,
    alpha: f64,
    /// Tempat lingkaran pengingat, yang merupakan tombol sendiri.
    left: f64,
    width: f64,
    height: f64,
    title_lines: usize,
    title_font: Retained<NSFont>,
    small: Retained<NSFont>,
}

impl<'a> Row<'a> {
    fn new(
        event: &'a Event,
        width: f64,
        now: f64,
        is_today: bool,
        settings: &Settings,
        text: &'static Strings,
    ) -> Self {
        let [red, green, blue] = event.color;
        let is_reminder = event.kind != Kind::Event;
        let times = if event.all_day {
            vec![text.all_day]
        } else {
            let times = event.times.iter().map(String::as_str);
            times.filter(|time| !time.is_empty()).collect()
        };
        let ended = if is_reminder { event.start } else { event.end } < now;
        let alpha = match event.kind {
            Kind::Reminder { completed: true } => COMPLETED_ALPHA,
            _ if ended && is_today && !event.all_day => PAST_ALPHA,
            _ => 1.0,
        };
        let left = if is_reminder { TOGGLE + ROW_GAP } else { 0.0 };
        let mut row = Self {
            event,
            times,
            color: NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0),
            alpha,
            left,
            width: width - left,
            height: 0.0,
            title_lines: match (settings.full_titles, is_reminder) {
                (true, _) => 0,
                (false, true) => 1,
                (false, false) => 2,
            },
            title_font: NSFont::systemFontOfSize_weight(12.0, medium()),
            small: NSFont::systemFontOfSize_weight(10.0, medium()),
        };
        let place = row.line(&event.location, &row.small, 1).height(f64::MAX);
        let place = if event.location.is_empty() {
            0.0
        } else {
            place
        };
        let title = row.title().height(row.title_width());
        let times = row.times.len() as f64 * row.time_height();
        row.height = (title + place).max(times).ceil() + 2.0 * ROW_PADDING;
        row
    }

    fn line<'b>(&'b self, text: &'b str, font: &'b NSFont, lines: usize) -> Paragraph<'b> {
        Paragraph {
            text,
            font,
            color: &self.color,
            alignment: NSTextAlignment::Left,
            lines,
        }
    }

    fn title(&self) -> Paragraph<'_> {
        self.line(&self.event.title, &self.title_font, self.title_lines)
    }

    fn time_height(&self) -> f64 {
        text_size("0", &self.small).height + 2.0
    }

    fn time_width(&self) -> f64 {
        let widths = self
            .times
            .iter()
            .map(|time| text_size(time, &self.small).width);
        widths.fold(0.0, f64::max).ceil() + 1.0
    }

    /// Letak judul dari kiri.
    fn title_left(&self) -> f64 {
        if self.event.kind == Kind::Event {
            BAR_WIDTH + ROW_GAP
        } else {
            0.0
        }
    }

    fn title_width(&self) -> f64 {
        (self.width - self.title_left() - self.time_width() - ROW_GAP).max(20.0)
    }

    fn draw(&self, separator: bool) -> Retained<NSImage> {
        let size = NSSize::new(self.width, self.height);
        let white = NSColor::colorWithWhite_alpha(1.0, self.alpha);
        let gray = NSColor::colorWithWhite_alpha(0.65, self.alpha);
        let (left, title_width) = (self.title_left(), self.title_width());
        let top = self.height - ROW_PADDING;
        image(size, || {
            if separator {
                let line = NSRect::new(
                    NSPoint::new(0.0, self.height - 1.0),
                    NSSize::new(self.width, 1.0),
                );
                rounded_fill(line, 0.0, &NSColor::colorWithWhite_alpha(0.55, 0.2));
            }
            if self.event.kind == Kind::Event {
                let bar = NSRect::new(
                    NSPoint::new(0.0, ROW_PADDING),
                    NSSize::new(BAR_WIDTH, self.height - 2.0 * ROW_PADDING),
                );
                let color = self.color.colorWithAlphaComponent(self.alpha);
                rounded_fill(bar, BAR_WIDTH / 2.0, &color);
            }
            let title = Paragraph {
                color: &white,
                ..self.title()
            };
            let height = title.height(title_width);
            // Satu baris judul sejajar dengan jam di sampingnya.
            title.draw(NSRect::new(
                NSPoint::new(left, top - height),
                NSSize::new(title_width, height),
            ));
            if !self.event.location.is_empty() {
                let place = Paragraph {
                    color: &gray,
                    ..self.line(&self.event.location, &self.small, 1)
                };
                let place_height = place.height(title_width);
                place.draw(NSRect::new(
                    NSPoint::new(left, top - height - place_height),
                    NSSize::new(title_width, place_height),
                ));
            }
            for (index, time) in self.times.iter().enumerate() {
                let line = self.time_height();
                Paragraph {
                    color: if index == 0 { &white } else { &gray },
                    alignment: NSTextAlignment::Right,
                    ..self.line(time, &self.small, 1)
                }
                .draw(NSRect::new(
                    NSPoint::new(0.0, top - (index as f64 + 1.0) * line),
                    NSSize::new(self.width, line),
                ));
            }
        })
    }
}
