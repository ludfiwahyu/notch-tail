//! Acara kalender dan pengingat.

pub mod view;

use std::ops::Range;
use std::ptr::NonNull;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::Bool;
use objc2::{AllocAnyThread, Message};
use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_event_kit::{
    EKAuthorizationStatus, EKCalendar, EKEntityType, EKEvent, EKEventStore,
    EKEventStoreChangedNotification, EKReminder,
};
use objc2_foundation::{
    NSArray, NSCalendar, NSCalendarOptions, NSCalendarUnit, NSCharacterSet, NSDate,
    NSDateComponentUndefined, NSDateFormatter, NSDateFormatterStyle, NSError, NSLocale,
    NSNotification, NSNotificationCenter, NSString, NSTimeZone, ns_string,
};

use crate::settings::Settings;

/// Pengingat diambil secara asinkron. Lewat dari ini, acaranya tampil tanpa pengingat.
const REMINDER_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Event,
    Reminder { completed: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    /// Kalender atau daftar pengingat asalnya.
    pub list: String,
    pub title: String,
    pub location: String,
    /// Detik sejak 1970.
    pub start: f64,
    pub end: f64,
    /// Jam mulai dan selesai, sesuai pengaturan jam di macOS.
    pub times: [String; 2],
    pub all_day: bool,
    pub color: [f64; 3],
    pub kind: Kind,
    /// Membukanya di aplikasi Kalender atau Pengingat.
    pub url: String,
}

/// Kalender, atau daftar pengingat.
#[derive(Clone, Debug, PartialEq)]
pub struct List {
    pub id: String,
    pub title: String,
    pub reminders: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Access {
    /// Pengguna belum menjawab.
    #[default]
    Unknown,
    Granted,
    Denied,
}

/// Isi satu hari.
#[derive(Default)]
pub struct Agenda {
    /// Awal hari itu.
    pub day: f64,
    pub events: Vec<Event>,
    pub lists: Vec<List>,
    /// Izin membaca kalender dan pengingat.
    pub access: [Access; 2],
    /// Bertambah setiap kali isinya diperbarui.
    pub version: u64,
}

pub enum Request {
    Show(Range<f64>),
    Complete {
        id: String,
        completed: bool,
    },
    /// Kalendernya berubah di aplikasi lain.
    Refresh,
}

/// Hari yang berjarak `offset` hari dari `now`, dari awal sampai akhirnya.
pub fn day(now: f64, offset: isize) -> Range<f64> {
    let calendar = NSCalendar::currentCalendar();
    let start = |offset| {
        let date = calendar.dateByAddingUnit_value_toDate_options(
            NSCalendarUnit::Day,
            offset,
            &NSDate::dateWithTimeIntervalSince1970(now),
            NSCalendarOptions(0),
        );
        let date = date.expect("tanggal di sekitar hari ini selalu ada");
        calendar.startOfDayForDate(&date).timeIntervalSince1970()
    };
    start(offset)..start(offset + 1)
}

/// Tanggal dalam bentuk `template`, misalnya "MMM", dalam bahasa `locale`.
pub fn format_date(time: f64, template: &str, locale: &str) -> String {
    let formatter = NSDateFormatter::new();
    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(locale));
    formatter.setLocale(Some(&locale));
    formatter.setLocalizedDateFormatFromTemplate(&NSString::from_str(template));
    formatter
        .stringFromDate(&NSDate::dateWithTimeIntervalSince1970(time))
        .to_string()
}

impl Event {
    pub fn is_shown(&self, settings: &Settings) -> bool {
        let done = self.kind == Kind::Reminder { completed: true };
        !(settings.hidden_calendars.contains(&self.list)
            || done && settings.hide_completed
            || self.kind == Kind::Event && self.all_day && settings.hide_all_day)
    }
}

/// Acara yang pertama terlihat: yang sedang atau akan berlangsung, lalu yang seharian, lalu yang
/// terakhir.
pub fn most_relevant(events: &[Event], now: f64) -> Option<usize> {
    let upcoming = events
        .iter()
        .position(|event| !event.all_day && event.end > now);
    upcoming
        .or_else(|| events.iter().position(|event| event.all_day))
        .or_else(|| events.len().checked_sub(1))
}

/// Memulai thread yang memegang EventKit. Izinnya diminta saat itu juga bila belum pernah.
pub fn start() -> (Arc<Mutex<Agenda>>, Sender<Request>) {
    let shared = Arc::new(Mutex::new(Agenda::default()));
    let (sender, requests) = mpsc::channel();
    let changes = sender.clone();
    let agenda = Arc::clone(&shared);
    thread::spawn(move || run(&agenda, &requests, changes));
    (shared, sender)
}

fn run(shared: &Mutex<Agenda>, requests: &Receiver<Request>, changes: Sender<Request>) {
    // SAFETY: store ini hanya dipakai di thread ini, dan blok pengamatnya hanya memakai channel.
    let store = unsafe {
        let store = EKEventStore::new();
        let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = changes.send(Request::Refresh);
        });
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(EKEventStoreChangedNotification),
            Some(&store),
            None,
            &changed,
        );
        store
    };
    ask(&store);
    let mut day = None;
    while let Ok(mut request) = requests.recv() {
        loop {
            match request {
                Request::Show(range) => day = Some(range),
                Request::Complete { id, completed } => complete(&store, &id, completed),
                Request::Refresh => {}
            }
            // Satu perubahan sering dikabarkan berkali-kali, dan roda tanggal melewati banyak hari.
            match requests.try_recv() {
                Ok(next) => request = next,
                Err(_) => break,
            }
        }
        if let Some(day) = &day {
            autoreleasepool(|_| {
                let events = load(&store, day);
                let lists = lists(&store);
                let mut agenda = shared.lock().unwrap();
                *agenda = Agenda {
                    day: day.start,
                    events,
                    lists,
                    access: ENTITIES.map(access),
                    version: agenda.version + 1,
                };
            });
        }
    }
}

const ENTITIES: [EKEntityType; 2] = [EKEntityType::Event, EKEntityType::Reminder];

fn access(entity: EKEntityType) -> Access {
    // SAFETY: tanpa syarat.
    match unsafe { EKEventStore::authorizationStatusForEntityType(entity) } {
        EKAuthorizationStatus::NotDetermined => Access::Unknown,
        EKAuthorizationStatus::FullAccess => Access::Granted,
        _ => Access::Denied,
    }
}

/// Meminta izin yang belum pernah dijawab, dan menunggu jawabannya.
fn ask(store: &EKEventStore) {
    for entity in ENTITIES {
        if access(entity) != Access::Unknown {
            continue;
        }
        let (sender, answer) = mpsc::channel();
        let answered = RcBlock::new(move |_: Bool, _: *mut NSError| {
            let _ = sender.send(());
        });
        // SAFETY: bloknya hanya memakai channel, dan disalin oleh EventKit.
        unsafe {
            let answered = RcBlock::as_ptr(&answered);
            if entity == EKEntityType::Event {
                store.requestFullAccessToEventsWithCompletion(answered);
            } else {
                store.requestFullAccessToRemindersWithCompletion(answered);
            }
        }
        let _ = answer.recv();
        // SAFETY: belum ada objek dari store ini yang disimpan.
        unsafe { store.reset() };
    }
}

fn lists(store: &EKEventStore) -> Vec<List> {
    let granted = ENTITIES
        .into_iter()
        .filter(|entity| access(*entity) == Access::Granted);
    granted
        .flat_map(|entity| {
            // SAFETY: tanpa syarat.
            unsafe { store.calendarsForEntityType(entity) }
                .iter()
                .map(move |list| List {
                    // SAFETY: tanpa syarat.
                    id: unsafe { list.calendarIdentifier() }.to_string(),
                    title: unsafe { list.title() }.to_string(),
                    reminders: entity == EKEntityType::Reminder,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn load(store: &EKEventStore, day: &Range<f64>) -> Vec<Event> {
    let mut events = Vec::new();
    if access(EKEntityType::Event) == Access::Granted {
        // SAFETY: `None` berarti semua kalender.
        unsafe {
            let predicate = store.predicateForEventsWithStartDate_endDate_calendars(
                &NSDate::dateWithTimeIntervalSince1970(day.start),
                &NSDate::dateWithTimeIntervalSince1970(day.end),
                None,
            );
            let found = store.eventsMatchingPredicate(&predicate);
            events.extend(found.iter().filter_map(|event| from_event(&event)));
        }
    }
    if access(EKEntityType::Reminder) == Access::Granted {
        events.extend(reminders(store, day));
    }
    events.sort_by(|a, b| a.start.total_cmp(&b.start));
    events
}

fn reminders(store: &EKEventStore, day: &Range<f64>) -> Vec<Event> {
    let (sender, found) = mpsc::channel();
    let range = day.clone();
    let fetched = RcBlock::new(move |reminders: *mut NSArray<EKReminder>| {
        // SAFETY: EventKit memberi array atau nil, yang hidup selama blok ini berjalan.
        let reminders = unsafe { reminders.as_ref() };
        let events: Vec<_> = reminders
            .into_iter()
            .flat_map(|reminders| reminders.iter())
            .filter_map(|reminder| from_reminder(&reminder))
            .filter(|event| range.contains(&event.start))
            .collect();
        let _ = sender.send(events);
    });
    // SAFETY: `None` berarti semua daftar.
    unsafe {
        let predicate = store.predicateForRemindersInCalendars(None);
        store.fetchRemindersMatchingPredicate_completion(&predicate, &fetched);
    }
    found.recv_timeout(REMINDER_TIMEOUT).unwrap_or_default()
}

fn from_event(event: &EKEvent) -> Option<Event> {
    // SAFETY: semuanya hanya membaca properti acara ini.
    unsafe {
        let list = event.calendar()?;
        let (start, end) = (event.startDate(), event.endDate());
        let calendar = NSCalendar::currentCalendar();
        let is_midnight = |date: &NSDate| *calendar.startOfDayForDate(date) == *date;
        let all_day = event.isAllDay() || is_midnight(&start) && is_midnight(&end) && start != end;
        let id = event.calendarItemIdentifier().to_string();
        let repeats = event.hasRecurrenceRules() || event.isDetached();
        let day = repeats.then(|| occurrence(&start, all_day));
        Some(Event {
            url: format!(
                "ical://ekevent{}/{}?method=show&options=more",
                day.unwrap_or_default(),
                escape(&id)
            ),
            id,
            list: list.calendarIdentifier().to_string(),
            title: event.title().to_string(),
            location: event
                .location()
                .map(|text| text.to_string())
                .unwrap_or_default(),
            start: start.timeIntervalSince1970(),
            end: end.timeIntervalSince1970(),
            times: [clock(&start), clock(&end)],
            all_day,
            color: color(&list),
            kind: Kind::Event,
        })
    }
}

/// Pengingat tanpa tanggal tidak tampil.
fn from_reminder(reminder: &EKReminder) -> Option<Event> {
    // SAFETY: semuanya hanya membaca properti pengingat ini.
    unsafe {
        let list = reminder.calendar()?;
        let due = reminder.dueDateComponents()?;
        let date = NSCalendar::currentCalendar().dateFromComponents(&due)?;
        let start = date.timeIntervalSince1970();
        let id = reminder.calendarItemIdentifier().to_string();
        Some(Event {
            url: format!("x-apple-reminderkit://remcdreminder/{}", escape(&id)),
            id,
            list: list.calendarIdentifier().to_string(),
            title: reminder.title().to_string(),
            location: String::new(),
            start,
            end: day(start, 0).end,
            times: [clock(&date), String::new()],
            all_day: due.hour() == NSDateComponentUndefined,
            color: color(&list),
            kind: Kind::Reminder {
                completed: reminder.isCompleted(),
            },
        })
    }
}

fn complete(store: &EKEventStore, id: &str, completed: bool) {
    // SAFETY: itemnya milik store ini.
    let result = unsafe {
        let item = store.calendarItemWithIdentifier(&NSString::from_str(id));
        let reminder = item.and_then(|item| item.retain().downcast::<EKReminder>().ok());
        let Some(reminder) = reminder else {
            return;
        };
        reminder.setCompleted(completed);
        store.saveReminder_commit_error(&reminder, true)
    };
    if let Err(error) = result {
        eprintln!("gagal mengubah pengingat: {}", error.localizedDescription());
    }
}

fn clock(date: &NSDate) -> String {
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::NoStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter.stringFromDate(date).to_string()
}

/// Tanggal satu kejadian dari acara berulang, untuk alamat di aplikasi Kalender.
fn occurrence(start: &NSDate, all_day: bool) -> String {
    let formatter = NSDateFormatter::new();
    let posix = ns_string!("en_US_POSIX");
    let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), posix);
    formatter.setLocale(Some(&locale));
    formatter.setDateFormat(Some(ns_string!("yyyy-MM-dd'T'HH:mm:ssZ")));
    if !all_day {
        formatter.setTimeZone(Some(&NSTimeZone::timeZoneForSecondsFromGMT(0)));
    }
    format!("/{}", formatter.stringFromDate(start))
}

fn escape(id: &str) -> String {
    let allowed = NSCharacterSet::URLPathAllowedCharacterSet();
    NSString::from_str(id)
        .stringByAddingPercentEncodingWithAllowedCharacters(&allowed)
        .map(|id| id.to_string())
        .unwrap_or_default()
}

fn color(list: &EKCalendar) -> [f64; 3] {
    // SAFETY: tanpa syarat.
    let color: Retained<NSColor> = unsafe { list.color() };
    let Some(color) = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) else {
        return [0.6; 3];
    };
    [
        color.redComponent(),
        color.greenComponent(),
        color.blueComponent(),
    ]
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn event(title: &str, start: f64, end: f64, all_day: bool, kind: Kind) -> Event {
        Event {
            id: title.into(),
            list: "kerja".into(),
            title: title.into(),
            location: String::new(),
            start,
            end,
            times: ["10:00".into(), "11:00".into()],
            all_day,
            color: [1.0, 0.0, 0.0],
            kind,
            url: String::new(),
        }
    }

    #[test]
    fn days_follow_each_other_without_gaps() {
        let now = 1_767_200_000.0;
        assert!(day(now, 0).contains(&now));
        for offset in -7..14 {
            assert_eq!(day(now, offset).end, day(now, offset + 1).start);
        }
    }

    #[test]
    fn opens_at_what_is_happening_next() {
        let all_day = event("libur", 0.0, 100.0, true, Kind::Event);
        let past = event("lewat", 10.0, 20.0, false, Kind::Event);
        let next = event("nanti", 60.0, 70.0, false, Kind::Event);
        let events = [all_day, past, next];
        assert_eq!(most_relevant(&events, 50.0), Some(2));
        assert_eq!(most_relevant(&events, 80.0), Some(0));
        assert_eq!(most_relevant(&events[1..2], 80.0), Some(0));
        assert_eq!(most_relevant(&[], 80.0), None);
    }

    #[test]
    fn settings_hide_events() {
        let done = event("a", 0.0, 1.0, false, Kind::Reminder { completed: true });
        let open = event("b", 0.0, 1.0, true, Kind::Reminder { completed: false });
        let all_day = event("c", 0.0, 1.0, true, Kind::Event);
        let shown =
            |settings: &Settings| [&done, &open, &all_day].map(|event| event.is_shown(settings));
        let mut settings = Settings::default();
        assert_eq!(shown(&settings), [false, true, true]);
        settings.hide_completed = false;
        settings.hide_all_day = true;
        assert_eq!(shown(&settings), [true, true, false]);
        settings.hidden_calendars = vec!["kerja".into()];
        assert_eq!(shown(&settings), [false, false, false]);
    }

    #[test]
    fn links_are_escaped() {
        assert_eq!(escape("A B/C?"), "A%20B/C%3F");
    }
}
