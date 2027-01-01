//! Pengendali aplikasi: menerima semua action, menyimpan pengaturan, dan menggerakkan notch.

mod menu;
mod watch;

pub use menu::main_menu;

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationActivationPolicy,
    NSApplicationDelegate, NSApplicationTerminateReply, NSButton, NSColorWell, NSControl, NSEvent,
    NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSPopUpButton, NSSlider, NSSquareStatusItemLength,
    NSStatusBar, NSStatusItem, NSWindow, NSWindowDelegate, NSWorkspace,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSString, NSTimer, NSURL, ns_string,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::components::scrubber::Scrubber;
use crate::features::hud::levels::Kind;
use crate::features::hud::media_keys::{self, MediaKeys};
use crate::features::lyrics::editor::Editor;
use crate::features::lyrics::overlay::Overlay;
use crate::features::music::{self, Command, Playback};
use crate::features::shelf::view::{Store, service_names};
use crate::features::update::swap::{self, Quiet};
use crate::features::update::{self, Bundle, Status, Updater, Version};
use crate::notch::geometry::Tab;
use crate::notch::{Notch, displays};
use crate::settings::shortcuts::{Recorder, Shortcuts};
use crate::settings::window::{self, Facts, Preferences, Section};
use crate::settings::{
    Choice, Color, Control, Language, Meaning, Number, Preview, Settings, Toggle,
};
use crate::utils::spaces::{self, LockScreen, Spaces};
use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::music::sync;
use notch_tail_core::strings::AUTHOR_URL;

/// Jarak antar pengecekan baris lirik dan kursor.
pub const TICK_SECONDS: f64 = 0.05;
const OFFSET_STEP_MS: i64 = 100;
/// Contoh volume di HUD saat tampilannya diatur.
const SAMPLE_LEVEL: f32 = 0.6;
/// Tombol mundur dan maju.
const SKIP_MS: i64 = 15_000;
/// Izin Accessibility bisa diberikan atau dicabut kapan saja.
const KEYS_INTERVAL: Duration = Duration::from_secs(1);
const FULLSCREEN_INTERVAL: Duration = Duration::from_millis(500);
/// Layar kunci menghilang perlahan, dan notch menunggunya supaya tidak berkedip.
const UNLOCK_DELAY: Duration = Duration::from_millis(150);
/// Warna aksen pertama saat pengguna memilih sendiri.
const FIRST_ACCENT: Color = Color(0, 122, 255);

pub struct Ivars {
    /// Satu untuk setiap layar yang menampilkannya. Tidak pernah kosong.
    notches: RefCell<Vec<Rc<Notch>>>,
    /// Isi rak file di semua notch.
    store: Rc<Store>,
    shortcuts: Shortcuts,
    /// Menyala selama HUD menggantikan milik macOS.
    keys: RefCell<Option<MediaKeys>>,
    keys_checked_at: Cell<Option<Instant>>,
    spaces: Option<Spaces>,
    /// Layar yang sedang dipenuhi aplikasi.
    fullscreen: RefCell<Vec<spaces::Fullscreen>>,
    fullscreen_checked_at: Cell<Option<Instant>>,
    lock_screen: OnceCell<Option<LockScreen>>,
    /// Notch sedang tampil di layar kunci.
    on_lock_screen: Cell<bool>,
    unlocked_at: Cell<Option<Instant>>,
    preferences: OnceCell<Preferences>,
    editor: RefCell<Option<Retained<Editor>>>,
    /// Lirik yang dilepas dari notch.
    overlay: Overlay,
    status_item: Retained<NSStatusItem>,
    settings: RefCell<Settings>,
    settings_path: PathBuf,
    sync: Arc<Mutex<sync::State>>,
    /// Dikirim ke pemutar oleh thread background.
    commands: Sender<Command>,
    /// Tempat lirik dan artinya disimpan.
    cache_dir: PathBuf,
    updater: Updater,
    quiet: RefCell<Quiet>,
    /// Aplikasinya dibuka lagi setelah keluar, dengan versi yang baru dipasang.
    reopens: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject boleh di-subclass, dan Controller tidak mengimplementasikan Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct Controller;

    impl Controller {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            let ivars = self.ivars();
            let now = Instant::now();
            self.follow_shortcuts();
            let keys_changed = self.follow_keys(now);
            self.follow_fullscreen(now);
            self.follow_lock_screen(now);
            let notches = ivars.notches.borrow().clone();
            let icon = self.menu_icon();
            let preferences = ivars.preferences.get();
            let preview = preferences.and_then(Preferences::preview);
            let shows_lyrics = preferences.is_some_and(Preferences::shows_lyrics);
            let mut lists_changed = false;
            {
                let state = ivars.sync.lock().unwrap();
                let settings = ivars.settings.borrow();
                for (index, notch) in notches.iter().enumerate() {
                    let hidden = notch
                        .display()
                        .is_some_and(|display| self.is_hidden(&display, &state, &settings));
                    // Lirik yang melayang tidak ada di notch, jadi notch-nya tidak perlu terbuka.
                    let preview = if shows_lyrics && settings.overlay {
                        Some(Preview::Closed)
                    } else {
                        preview
                    };
                    let preview = preview.filter(|_| index == 0);
                    notch.update(&state, &settings, preview, hidden, icon);
                    lists_changed |= settings.calendar && notch.calendar.follow();
                }
                let overlay = &ivars.overlay;
                let hidden = overlay
                    .display()
                    .is_some_and(|display| self.is_hidden(&display, &state, &settings));
                overlay.update(&state, &settings, shows_lyrics, hidden);
            }
            self.follow_editor();
            self.follow_update(now);
            if keys_changed || lists_changed {
                self.refill_preferences();
            }
        }

        #[unsafe(method(playPause:))]
        fn play_pause(&self, _sender: &AnyObject) {
            self.send(Command::PlayPause);
        }

        #[unsafe(method(nextSong:))]
        fn next_song(&self, _sender: &AnyObject) {
            self.send(Command::Next);
        }

        #[unsafe(method(previousSong:))]
        fn previous_song(&self, _sender: &AnyObject) {
            self.send(Command::Previous);
        }

        #[unsafe(method(toggleShuffle:))]
        fn toggle_shuffle(&self, _sender: &AnyObject) {
            self.send_for_song(|song| Command::Shuffle(!song.shuffling));
        }

        #[unsafe(method(toggleRepeat:))]
        fn toggle_repeat(&self, _sender: &AnyObject) {
            self.send_for_song(|song| Command::Repeat(song.next_repeat()));
        }

        #[unsafe(method(toggleFavorite:))]
        fn toggle_favorite(&self, _sender: &AnyObject) {
            let song = |state: &sync::State| state.playback().and_then(|song| song.favorite);
            let favorite = song(&self.ivars().sync.lock().unwrap());
            if let Some(favorite) = favorite {
                self.send(Command::Favorite(!favorite));
            }
        }

        #[unsafe(method(seek:))]
        fn seek(&self, scrubber: &Scrubber) {
            self.seek_to(scrubber.value());
        }

        #[unsafe(method(skipBack:))]
        fn skip_back(&self, _sender: &AnyObject) {
            self.skip(-SKIP_MS);
        }

        #[unsafe(method(skipForward:))]
        fn skip_forward(&self, _sender: &AnyObject) {
            self.skip(SKIP_MS);
        }

        #[unsafe(method(toggleVolume:))]
        fn toggle_volume(&self, _sender: &AnyObject) {
            self.notch().toggle_volume();
        }

        #[unsafe(method(changeVolume:))]
        fn change_volume(&self, slider: &Scrubber) {
            let percent = slider.value();
            self.ivars().sync.lock().unwrap().set_volume(percent);
            self.send(Command::Volume(percent));
        }

        #[unsafe(method(openPlayer:))]
        fn open_player(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            let playing = |state: &sync::State| state.playback().map(|song| song.app.clone());
            let app = playing(&ivars.sync.lock().unwrap());
            let source = ivars.settings.borrow().source;
            if let Some(app) = app.or_else(|| music::bundle_id(source).map(str::to_string)) {
                open_app(&app);
            }
        }

        #[unsafe(method(showPlayer:))]
        fn show_player(&self, _sender: &AnyObject) {
            self.notch().set_tab(Tab::Player);
        }

        #[unsafe(method(showShelf:))]
        fn show_shelf(&self, _sender: &AnyObject) {
            self.notch().set_tab(Tab::Shelf);
        }

        #[unsafe(method(shareFiles:))]
        fn share_files(&self, _sender: &AnyObject) {
            self.notch().shelf.choose_files();
        }

        #[unsafe(method(chooseDay:))]
        fn choose_day(&self, day: &NSButton) {
            self.notch().calendar.choose_day(day.tag() as usize);
        }

        #[unsafe(method(chooseToday:))]
        fn choose_today(&self, _sender: &AnyObject) {
            self.notch().calendar.choose_today();
        }

        #[unsafe(method(openEvent:))]
        fn open_event(&self, row: &NSButton) {
            if let Some(url) = self.notch().calendar.url(row.tag() as usize) {
                open_url(&url);
            }
        }

        #[unsafe(method(toggleReminder:))]
        fn toggle_reminder(&self, toggle: &NSButton) {
            let index = toggle.tag() as usize;
            self.notch().calendar.toggle_reminder(index);
        }

        // `tag` adalah letak kalendernya di `CalendarView::lists`.
        #[unsafe(method(toggleCalendar:))]
        fn toggle_calendar(&self, switch: &NSControl) {
            let lists = self.first_notch().calendar.lists();
            let Some(list) = lists.get(switch.tag() as usize) else {
                return;
            };
            self.update(|settings| {
                let hidden = &mut settings.hidden_calendars;
                let count = hidden.len();
                hidden.retain(|id| *id != list.id);
                if hidden.len() == count {
                    hidden.push(list.id.clone());
                }
            });
        }

        #[unsafe(method(openCalendarAccess:))]
        fn open_calendar_access(&self, _sender: &AnyObject) {
            open_url(&privacy("Calendars"));
        }

        #[unsafe(method(openReminderAccess:))]
        fn open_reminder_access(&self, _sender: &AnyObject) {
            open_url(&privacy("Reminders"));
        }

        #[unsafe(method(toggleMirror:))]
        fn toggle_mirror(&self, _sender: &AnyObject) {
            self.notch().toggle_mirror();
        }

        #[unsafe(method(tapMirror:))]
        fn tap_mirror(&self, _sender: &AnyObject) {
            if self.notch().mirror.tap() {
                open_url(&privacy("Camera"));
            }
        }

        #[unsafe(method(showBattery:))]
        fn show_battery(&self, _sender: &AnyObject) {
            self.notch().toggle_battery(&self.ivars().settings.borrow());
        }

        #[unsafe(method(openBatterySettings:))]
        fn open_battery_settings(&self, _sender: &AnyObject) {
            self.notch().close_battery();
            open_url("x-apple.systempreferences:com.apple.preference.battery");
        }

        // `tag` pengirimnya adalah letak pengaturan itu di `Toggle::ALL`.
        #[unsafe(method(toggleSetting:))]
        fn toggle_setting(&self, sender: &AnyObject) {
            // SAFETY: pengirimnya selalu NSMenuItem atau NSButton, dan keduanya punya `tag`.
            let tag: isize = unsafe { msg_send![sender, tag] };
            let toggle = Toggle::ALL[tag as usize];
            self.update(|settings| {
                let value = toggle.of(settings);
                *value = !*value;
            });
            self.show_result(toggle.preview());
            if toggle == Toggle::Peek {
                self.first_notch().show_title();
            }
            if toggle.is_for_hud() {
                self.first_notch().show_level(Kind::Volume, SAMPLE_LEVEL);
            }
            if toggle == Toggle::AutoUpdate {
                let automatic = self.ivars().settings.borrow().auto_update;
                self.ivars().updater.set_automatic(automatic);
            }
            // Dialog izinnya hanya muncul saat pengguna menyalakan HUD, bukan setiap aplikasi dibuka.
            if toggle == Toggle::Hud && self.ivars().settings.borrow().hud {
                media_keys::is_permitted(true);
            }
            // Isi bagian-bagian ini bergantung pada pengaturannya.
            if matches!(toggle, Toggle::Calendar | Toggle::Hud | Toggle::AllDisplays) {
                self.refill_preferences();
            }
        }

        /// Lirik diseret keluar dari notch, atau sedang melayang dan diseret ke tempat lain.
        #[unsafe(method(dragLyrics:))]
        fn drag_lyrics(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            if !ivars.settings.borrow().overlay {
                self.update(|settings| settings.overlay = true);
            }
            let mouse = NSEvent::mouseLocation();
            ivars.overlay.drag(mouse, self.takes_lyrics(mouse));
        }

        /// Dilepas di dekat notch, liriknya kembali ke notch.
        #[unsafe(method(dropLyrics:))]
        fn drop_lyrics(&self, _sender: &AnyObject) {
            let returned = self.takes_lyrics(NSEvent::mouseLocation());
            let top = self.ivars().overlay.drop();
            self.update(|settings| {
                if returned {
                    settings.overlay = false;
                } else {
                    settings.overlay_position = Some([top.x, top.y]);
                }
            });
        }

        // `tag` adalah letaknya di `Choice::ALL`.
        #[unsafe(method(chooseOption:))]
        fn choose_option(&self, popup: &NSPopUpButton) {
            let choice = Choice::ALL[popup.tag() as usize];
            let index = popup.indexOfSelectedItem() as usize;
            self.update(|settings| choice.set(settings, index));
            self.show_result(choice.preview());
            match choice {
                Choice::PeekStyle => self.first_notch().show_title(),
                Choice::HudStyle => {
                    self.first_notch().show_level(Kind::Volume, SAMPLE_LEVEL);
                }
                // Baris di bawahnya bergantung pada pilihannya.
                Choice::NotchHeight | Choice::PlainHeight | Choice::Source => {
                    self.refill_preferences();
                }
                _ => {}
            }
        }

        // `tag` adalah letaknya di `Number::ALL`.
        #[unsafe(method(changeNumber:))]
        fn change_number(&self, slider: &NSSlider) {
            let number = Number::ALL[slider.tag() as usize];
            let (_, _, step) = number.range();
            let value = (slider.doubleValue() / step).round() * step;
            self.update(|settings| *number.of(settings) = value);
            self.show_result(number.preview());
        }

        // Pilihan pertama berarti otomatis.
        #[unsafe(method(chooseDisplay:))]
        fn choose_display(&self, popup: &NSPopUpButton) {
            let index = popup.indexOfSelectedItem() as usize;
            let displays = displays::list(self.mtm());
            let id = index.checked_sub(1).and_then(|index| displays.get(index));
            let id = id.map(|(id, _)| id.clone());
            self.update(|settings| settings.display = id);
        }

        #[unsafe(method(chooseService:))]
        fn choose_service(&self, popup: &NSPopUpButton) {
            let mut services = service_names();
            let service = services.swap_remove(popup.indexOfSelectedItem() as usize);
            self.update(|settings| settings.share_service = service);
        }

        #[unsafe(method(chooseAccent:))]
        fn choose_accent(&self, popup: &NSPopUpButton) {
            let custom = popup.indexOfSelectedItem() == 1;
            self.update(|settings| settings.accent = custom.then_some(FIRST_ACCENT));
            self.refill_preferences();
        }

        #[unsafe(method(changeAccent:))]
        fn change_accent(&self, well: &NSColorWell) {
            self.update(|settings| settings.accent = Some(window::color_of(well)));
        }

        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _sender: &AnyObject) {
            // SAFETY: tanpa syarat.
            let result = unsafe {
                let service = SMAppService::mainAppService();
                if opens_at_login() {
                    service.unregisterAndReturnError()
                } else {
                    service.registerAndReturnError()
                }
            };
            if let Err(error) = result {
                eprintln!("buka saat login gagal diubah: {error}");
            }
            self.refill_preferences();
        }

        #[unsafe(method(openAuthor:))]
        fn open_author(&self, _sender: &AnyObject) {
            open_url(AUTHOR_URL);
        }

        #[unsafe(method(openAccessibilityAccess:))]
        fn open_accessibility_access(&self, _sender: &AnyObject) {
            open_url(&privacy("Accessibility"));
        }

        // Pintasan yang lama dilepas dulu, supaya kombinasi yang sama bisa direkam lagi.
        #[unsafe(method(recordShortcut:))]
        fn record_shortcut(&self, recorder: &Recorder) {
            self.ivars().shortcuts.set(self.mtm(), &[]);
            recorder.start();
        }

        // `tag` adalah letaknya di `ShortcutAction::ALL`.
        #[unsafe(method(changeShortcut:))]
        fn change_shortcut(&self, recorder: &Recorder) {
            let index = recorder.tag() as usize;
            self.update(|settings| settings.shortcuts[index] = recorder.shortcut());
        }

        /// Slider di HUD digeser.
        #[unsafe(method(changeLevel:))]
        fn change_level(&self, _slider: &Scrubber) {
            if let Some((kind, level)) = self.notch().hud.drag()
                && let Some(keys) = &*self.ivars().keys.borrow()
            {
                keys.set(kind, level);
            }
        }

        #[unsafe(method(screenLocked:))]
        fn screen_locked(&self, _notification: &NSNotification) {
            let ivars = self.ivars();
            ivars.unlocked_at.take();
            if !ivars.settings.borrow().lock_screen || ivars.on_lock_screen.get() {
                return;
            }
            if let Some(lock_screen) = ivars.lock_screen.get_or_init(LockScreen::new) {
                for notch in &*ivars.notches.borrow() {
                    lock_screen.add(notch.window_number());
                }
                ivars.on_lock_screen.set(true);
            }
        }

        #[unsafe(method(screenUnlocked:))]
        fn screen_unlocked(&self, _notification: &NSNotification) {
            self.ivars().unlocked_at.set(Some(Instant::now()));
        }

        // `tag` adalah letak tombolnya di pemutar.
        #[unsafe(method(chooseControl:))]
        fn choose_control(&self, popup: &NSPopUpButton) {
            let control = Control::ALL[popup.indexOfSelectedItem() as usize];
            self.update(|settings| settings.controls[popup.tag() as usize] = control);
        }

        #[unsafe(method(chooseSection:))]
        fn choose_section(&self, button: &NSButton) {
            if let Some(preferences) = self.ivars().preferences.get() {
                preferences.set_section(Section::ALL[button.tag() as usize]);
                self.fill_preferences(preferences);
            }
        }

        #[unsafe(method(showSooner:))]
        fn show_sooner(&self, _item: &NSMenuItem) {
            self.update(|settings| settings.offset_ms += OFFSET_STEP_MS);
        }

        #[unsafe(method(showLater:))]
        fn show_later(&self, _item: &NSMenuItem) {
            self.update(|settings| settings.offset_ms -= OFFSET_STEP_MS);
        }

        #[unsafe(method(editLyrics:))]
        fn edit_lyrics(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            if self.editor().is_none() {
                // Dibuat lagi setiap kali dibuka, supaya bahasanya sesuai pengaturan.
                ivars.editor.replace(Some(Editor::new(
                    self.mtm(),
                    ProtocolObject::from_ref(self),
                    ivars.settings.borrow().language.strings(),
                    Arc::clone(&ivars.sync),
                    ivars.commands.clone(),
                    ivars.cache_dir.clone(),
                )));
            }
            let editor = ivars.editor.borrow().clone();
            if let Some(editor) = editor {
                editor.open(self.first_notch().lowest());
            }
        }

        #[unsafe(method(refetchLyrics:))]
        fn refetch_lyrics(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            let id = |state: &sync::State| state.playback().map(|song| song.track.id.clone());
            let Some(track_id) = id(&ivars.sync.lock().unwrap()) else {
                return;
            };
            let editor = self.editor().filter(|editor| editor.is_editing(&track_id));
            let saved = lrc::saved(&ivars.cache_dir, &track_id);
            let was_edited = saved.is_some_and(|lrc| lrc::origin(&lrc).is_none());
            let has_changes = editor.as_ref().is_some_and(|editor| editor.has_changes());
            if (was_edited || has_changes) && !self.may_discard_lyrics() {
                return;
            }
            if let Err(error) = lrc::forget(&ivars.cache_dir, &track_id) {
                eprintln!("gagal menghapus lirik: {error}");
            }
            if let Some(editor) = editor {
                editor.discard();
            }
            let mut state = ivars.sync.lock().unwrap();
            // Lagunya bisa berganti selama peringatannya terbuka.
            if id(&state) == Some(track_id) {
                state.reload();
            }
        }

        #[unsafe(method(checkUpdate:))]
        fn check_update(&self, _sender: &AnyObject) {
            self.ivars().updater.check_now();
        }

        #[unsafe(method(reopen:))]
        fn reopen(&self, _sender: &AnyObject) {
            self.open_new_version();
        }

        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            let preferences = ivars
                .preferences
                .get_or_init(|| Preferences::new(self.mtm(), ProtocolObject::from_ref(self)));
            self.fill_preferences(preferences);
            preferences.open(self.first_notch().lowest());
        }

        #[unsafe(method(changeTextColor:))]
        fn change_text_color(&self, well: &NSColorWell) {
            self.update(|settings| settings.text_color = window::color_of(well));
        }

        #[unsafe(method(changePinyinColor:))]
        fn change_pinyin_color(&self, well: &NSColorWell) {
            self.update(|settings| settings.pinyin_color = window::color_of(well));
        }

        #[unsafe(method(changeMeaningColor:))]
        fn change_meaning_color(&self, well: &NSColorWell) {
            self.update(|settings| settings.meaning_color = window::color_of(well));
        }

        #[unsafe(method(chooseNextLines:))]
        fn choose_next_lines(&self, popup: &NSPopUpButton) {
            self.update(|settings| settings.next_lines = popup.indexOfSelectedItem() as usize);
        }

        #[unsafe(method(chooseMeaning:))]
        fn choose_meaning(&self, popup: &NSPopUpButton) {
            let meaning = Meaning::ALL[popup.indexOfSelectedItem() as usize];
            self.update(|settings| settings.meaning = meaning);
        }

        #[unsafe(method(chooseLanguage:))]
        fn choose_language(&self, popup: &NSPopUpButton) {
            self.set_language(popup.indexOfSelectedItem());
        }

        // `tag` adalah letaknya di `Language::ALL`.
        #[unsafe(method(useLanguage:))]
        fn use_language(&self, item: &NSMenuItem) {
            self.set_language(item.tag());
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSApplicationDelegate for Controller {
        // Bila diset sebelum launching selesai, binary tanpa bundle (`cargo run`) merebut fokus.
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            NSApplication::sharedApplication(self.mtm())
                .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }

        // Monitor dipasang atau dilepas, atau resolusinya berubah.
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn did_change_screen_parameters(&self, _notification: &NSNotification) {
            self.arrange_displays();
            self.refill_preferences();
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            if self.editor().is_none_or(|editor| editor.may_close()) {
                NSApplicationTerminateReply::TerminateNow
            } else {
                self.ivars().reopens.set(false);
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            if self.ivars().reopens.get()
                && let Some(app) = Bundle::running()
                && let Err(error) = app.open_after_exit()
            {
                eprintln!("versi baru gagal dibuka: {error}");
            }
        }
    }

    unsafe impl NSWindowDelegate for Controller {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, window: &NSWindow) -> bool {
            let editor = self.editor().filter(|editor| editor.owns(window));
            editor.is_none_or(|editor| editor.may_close())
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            // Jendela yang sedang ditutup masih terhitung terbuka.
            let settings = self.ivars().preferences.get();
            let both = settings.is_some_and(Preferences::is_open) && self.editor().is_some();
            window::did_close(self.mtm(), !both);
        }
    }

    unsafe impl NSMenuDelegate for Controller {
        // Menu diisi tepat sebelum terbuka, supaya status liriknya terbaru.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill_menu(menu);
        }
    }
);

impl Controller {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let library = std::env::home_dir()
            .expect("folder home pengguna")
            .join("Library");
        let settings_path = library.join("Application Support/notch-tail/settings.toml");
        let settings = Settings::load(&settings_path);

        let status_item =
            NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        if let Some(button) = status_item.button(mtm) {
            button.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    ns_string!("music.note.list"),
                    Some(ns_string!("Notch Tail")),
                )
                .as_deref(),
            );
        }

        let cache_dir = library.join("Caches/notch-tail");
        let (sync, commands) = sync::start(Arc::new(music::Mac), cache_dir.clone());
        // Build lokal dan binary tanpa bundle tidak pernah memasang pembaruan.
        let bundle = Bundle::running().filter(|_| Version::current().is_some());
        if let Some(bundle) = &bundle {
            swap::clean(bundle.old());
        }
        let current = bundle.is_some().then(Version::current).flatten();
        let installer = Box::new(bundle.unwrap_or_default());
        let updater = update::start(current, installer, settings.auto_update);
        let this = Self::alloc(mtm).set_ivars(Ivars {
            notches: RefCell::default(),
            store: Store::load(settings_path.with_file_name("shelf.toml")),
            shortcuts: Shortcuts::default(),
            keys: RefCell::default(),
            keys_checked_at: Cell::default(),
            spaces: Spaces::new(),
            fullscreen: RefCell::default(),
            fullscreen_checked_at: Cell::default(),
            lock_screen: OnceCell::new(),
            on_lock_screen: Cell::default(),
            unlocked_at: Cell::default(),
            preferences: OnceCell::new(),
            editor: RefCell::default(),
            overlay: Overlay::new(mtm),
            status_item,
            settings: RefCell::new(settings),
            settings_path,
            sync,
            commands,
            cache_dir,
            updater,
            quiet: RefCell::default(),
            reopens: Cell::default(),
        });
        // SAFETY: signature init milik NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        this.ivars().status_item.setMenu(Some(&menu));
        this.apply_settings();
        this.watch_lock_screen();
        this
    }

    /// Notch di layar tempat kursor berada, yaitu yang baru saja dipakai.
    fn notch(&self) -> Rc<Notch> {
        let notches = self.ivars().notches.borrow();
        let used = notches.iter().find(|notch| notch.is_under_cursor());
        Rc::clone(used.unwrap_or(&notches[0]))
    }

    fn first_notch(&self) -> Rc<Notch> {
        Rc::clone(&self.ivars().notches.borrow()[0])
    }

    /// Jarak ikon menu bar dari tepi kanan layarnya, bila ikonnya tampil.
    fn menu_icon(&self) -> Option<f64> {
        let item = &self.ivars().status_item;
        let window = item.button(self.mtm())?.window()?;
        let screen = window.screen()?.frame();
        item.isVisible()
            .then(|| screen.origin.x + screen.size.width - window.frame().origin.x)
    }

    /// Salah satu notch menerima lirik yang dilepas di titik itu.
    fn takes_lyrics(&self, point: NSPoint) -> bool {
        let notches = self.ivars().notches.borrow();
        notches.iter().any(|notch| notch.accepts_lyrics(point))
    }

    /// Menyamakan jumlah dan letak notch dengan layar yang dipilih.
    fn arrange_displays(&self) {
        let ivars = self.ivars();
        let settings = ivars.settings.borrow();
        let places = displays::places(self.mtm(), &settings);
        let mut notches = ivars.notches.borrow_mut();
        // Tanpa layar pun, notch pertama tetap ada untuk pengaturan dan rak file.
        let count = places.len().max(1);
        while notches.len() < count {
            let store = Rc::clone(&ivars.store);
            notches.push(Rc::new(Notch::new(self.mtm(), &settings, store)));
        }
        notches.truncate(count);
        let mut places = places.into_iter();
        for notch in &*notches {
            notch.move_to(places.next());
            notch.configure(&settings);
        }
    }

    fn send(&self, command: Command) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.ivars().commands.send(command);
    }

    fn seek_to(&self, position_ms: i64) {
        self.ivars().sync.lock().unwrap().seek(position_ms);
        self.send(Command::Seek(position_ms));
    }

    fn skip(&self, change_ms: i64) {
        let target = self.ivars().sync.lock().unwrap().playback().map(|song| {
            let position = song.position_ms() + change_ms;
            position.clamp(0, song.track.duration_ms.max(0))
        });
        if let Some(target) = target {
            self.seek_to(target);
        }
    }

    fn send_for_song(&self, command: impl FnOnce(&Playback) -> Command) {
        let command = self.ivars().sync.lock().unwrap().playback().map(command);
        if let Some(command) = command {
            self.send(command);
        }
    }

    /// Notch memakai pengaturan yang baru di tick berikutnya.
    fn update(&self, change: impl FnOnce(&mut Settings)) {
        let ivars = self.ivars();
        {
            let mut settings = ivars.settings.borrow_mut();
            change(&mut settings);
            settings.save(&ivars.settings_path);
        }
        self.apply_settings();
    }

    fn set_language(&self, index: isize) {
        self.update(|settings| settings.language = Language::ALL[index as usize]);
        self.refill_preferences();
    }

    fn apply_settings(&self) {
        let ivars = self.ivars();
        self.arrange_displays();
        let settings = ivars.settings.borrow();
        {
            let mut state = ivars.sync.lock().unwrap();
            state.meaning = settings.meaning.code();
            state.source = settings.source;
        }
        ivars.overlay.configure(&settings);
        ivars.shortcuts.set(self.mtm(), &settings.shortcuts);
        ivars.status_item.setVisible(settings.menu_icon);
        if let Some(preferences) = ivars.preferences.get() {
            preferences.refresh(&settings);
        }
    }

    /// Jendela lirik, bila sedang terbuka.
    fn editor(&self) -> Option<Retained<Editor>> {
        let editor = self.ivars().editor.borrow().clone();
        editor.filter(|editor| editor.is_open())
    }

    fn follow_editor(&self) {
        let Some(editor) = self.editor() else {
            return;
        };
        let (playback, lyrics) = {
            let state = self.ivars().sync.lock().unwrap();
            (state.playback().cloned(), state.lyrics)
        };
        let offset_ms = self.ivars().settings.borrow().offset_ms;
        editor.follow(playback.as_ref(), lyrics, offset_ms);
    }

    /// Membuka versi yang baru dipasang saat tidak ada lagu dan aplikasinya tidak dipakai.
    fn follow_update(&self, now: Instant) {
        let ivars = self.ivars();
        let ready = ivars.settings.borrow().auto_update
            && matches!(ivars.updater.status(), Status::Ready(_));
        let playing = |state: &sync::State| state.playback().is_some_and(|song| song.playing);
        let busy = playing(&ivars.sync.lock().unwrap())
            || ivars.notches.borrow().iter().any(|notch| notch.is_open())
            || ivars.preferences.get().is_some_and(Preferences::is_open)
            || self.editor().is_some();
        if ivars.quiet.borrow_mut().is_due(ready, busy, now) {
            self.open_new_version();
        }
    }

    fn open_new_version(&self) {
        self.ivars().reopens.set(true);
        NSApplication::sharedApplication(self.mtm()).terminate(None);
    }

    fn may_discard_lyrics(&self) -> bool {
        let text = self.ivars().settings.borrow().language.strings();
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(text.refetch_title));
        alert.setInformativeText(&NSString::from_str(text.refetch_warning));
        alert.addButtonWithTitle(&NSString::from_str(text.fetch_again));
        alert.addButtonWithTitle(&NSString::from_str(text.cancel));
        // Peringatannya dibuka dari menu bar, saat aplikasi lain yang aktif.
        #[expect(deprecated)]
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        alert.runModal() == NSAlertFirstButtonReturn
    }

    fn fill_preferences(&self, preferences: &Preferences) {
        let settings = self.ivars().settings.borrow();
        let notch = self.first_notch();
        let facts = Facts {
            lists: notch.calendar.lists(),
            access: notch.calendar.access(),
            displays: displays::list(self.mtm()),
            login: opens_at_login(),
            accessibility: media_keys::is_permitted(false),
        };
        preferences.fill(self, &settings, &facts);
        preferences.refresh(&settings);
    }

    /// Notch memperlihatkan hasil pengaturan yang baru diubah di jendela pengaturan.
    fn show_result(&self, preview: Option<Preview>) {
        if let Some(preferences) = self.ivars().preferences.get() {
            preferences.show_result(preview);
        }
    }

    fn refill_preferences(&self) {
        if let Some(preferences) = self.ivars().preferences.get()
            && preferences.is_open()
        {
            self.fill_preferences(preferences);
        }
    }
}

fn opens_at_login() -> bool {
    // SAFETY: tanpa syarat.
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

fn open_app(id: &str) {
    let workspace = NSWorkspace::sharedWorkspace();
    if let Some(url) = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id)) {
        workspace.openURL(&url);
    }
}

/// Halaman izin itu di System Settings.
fn privacy(page: &str) -> String {
    format!("x-apple.systempreferences:com.apple.preference.security?Privacy_{page}")
}

fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
