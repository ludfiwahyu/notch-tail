//! Menu di menu bar. Isinya sama dengan menu di Windows, dan disusun di `core`.

use notch_tail_core::app::menu::{self, Choice, Item};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSControlStateValueOn, NSMenu, NSMenuItem};
use objc2_foundation::{NSString, ns_string};

use super::{Controller, opens_at_login};
use crate::features::update::Version;
use crate::settings::{Language, Toggle};

impl Controller {
    pub(super) fn fill_menu(&self, menu: &NSMenu) {
        let ivars = self.ivars();
        let settings = ivars.settings.borrow();
        let text = settings.language.strings();
        let items = {
            let state = ivars.sync.lock().unwrap();
            menu::items(menu::Facts {
                settings: &settings,
                status: state.status(text),
                has_song: state.playback().is_some(),
                opens_at_login: opens_at_login(),
                update: &ivars.updater.status(),
                updatable: Version::current().is_some(),
                portable: ivars.folders.is_portable,
            })
        };
        menu.removeAllItems();
        for item in &items {
            self.add(menu, item);
        }
    }

    fn add(&self, menu: &NSMenu, item: &Item) {
        let mtm = self.mtm();
        match item {
            Item::Heading { title, details, .. } => {
                add_inactive_item(menu, title);
                for detail in details {
                    add_inactive_item(menu, detail);
                }
            }
            Item::Line => menu.addItem(&NSMenuItem::separatorItem(mtm)),
            Item::Group(title) => {
                let title = NSString::from_str(title);
                menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&title, mtm));
            }
            Item::Note(note) => add_inactive_item(menu, note),
            Item::Entry {
                title,
                enabled: false,
                ..
            } => add_inactive_item(menu, title),
            Item::Entry { title, choice, .. } => {
                self.add_item(menu, title, *choice, false);
            }
            Item::Switch {
                title, choice, on, ..
            } => {
                self.add_item(menu, title, *choice, *on);
            }
            Item::Stepper {
                title,
                value,
                choices,
                ..
            } => {
                let title = NSString::from_str(&format!("{title}: {value}"));
                menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&title, mtm));
                let text = self.ivars().settings.borrow().language.strings();
                // Yang menambah di atas, seperti susunan panah.
                for (title, choice) in [text.sooner, text.later].iter().zip(choices.iter().rev()) {
                    self.add_item(menu, title, *choice, false);
                }
            }
            Item::Options {
                title,
                options,
                selected,
                ..
            } => {
                let submenu = NSMenu::new(mtm);
                for (index, (title, choice)) in options.iter().enumerate() {
                    self.add_item(&submenu, title, *choice, index == *selected);
                }
                let item = NSMenuItem::new(mtm);
                item.setTitle(&NSString::from_str(title));
                item.setSubmenu(Some(&submenu));
                menu.addItem(&item);
            }
            // Pertanyaan tampil sebagai NSAlert, tidak di menu.
            Item::Buttons(_) => {}
        }
    }

    fn add_item(&self, menu: &NSMenu, title: &str, choice: Choice, checked: bool) {
        let (action, tag) = action(choice);
        let key = match choice {
            Choice::Settings => ns_string!(","),
            Choice::Quit => ns_string!("q"),
            _ => ns_string!(""),
        };
        // SAFETY: semua action yang dipakai ada di Controller dan menerima NSMenuItem, kecuali
        // `terminate:` yang tanpa target sampai ke NSApplication.
        let item = unsafe {
            let title = NSString::from_str(title);
            let item = menu.addItemWithTitle_action_keyEquivalent(&title, Some(action), key);
            if choice != Choice::Quit {
                item.setTarget(Some(self));
            }
            item
        };
        item.setTag(tag);
        if checked {
            item.setState(NSControlStateValueOn);
        }
    }
}

/// Yang dijalankan sebuah pilihan, beserta `tag`-nya.
fn action(choice: Choice) -> (Sel, isize) {
    let toggle = |toggle: Toggle| (sel!(toggleSetting:), toggle as isize);
    match choice {
        Choice::Player => toggle(Toggle::Player),
        Choice::ClosedLyrics => toggle(Toggle::ClosedLyrics),
        Choice::Overlay => toggle(Toggle::Overlay),
        Choice::OverlayClicks => toggle(Toggle::OverlayClicks),
        Choice::Pinyin => toggle(Toggle::Pinyin),
        Choice::AutoUpdate => toggle(Toggle::AutoUpdate),
        Choice::Sooner => (sel!(showSooner:), 0),
        Choice::Later => (sel!(showLater:), 0),
        Choice::Edit => (sel!(editLyrics:), 0),
        // Pertanyaannya diurus `refetchLyrics:`.
        Choice::Refetch | Choice::Discard => (sel!(refetchLyrics:), 0),
        // Pertanyaannya memakai NSAlert, yang jawabannya dibaca editornya sendiri.
        Choice::Save | Choice::DoNotSave => (sel!(editLyrics:), 0),
        Choice::Settings => (sel!(openSettings:), 0),
        Choice::BatterySettings => (sel!(openBatterySettings:), 0),
        Choice::Language(language) => {
            let index = Language::ALL.iter().position(|other| *other == language);
            (sel!(useLanguage:), index.unwrap_or(0) as isize)
        }
        // Rak punya menu sendiri, dan ubah format punya dialog sendiri.
        Choice::Shelf(_) | Choice::Convert(_) => unreachable!("tidak ada di menu ini"),
        Choice::OpenAtLogin => (sel!(toggleLogin:), 0),
        Choice::CheckUpdate => (sel!(checkUpdate:), 0),
        Choice::Reopen => (sel!(reopen:), 0),
        Choice::Quit => (sel!(terminate:), 0),
    }
}

/// Item tanpa action, untuk keterangan.
fn add_inactive_item(menu: &NSMenu, title: &str) {
    // SAFETY: tanpa action, jadi tidak ada selector yang harus cocok.
    unsafe {
        menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), None, ns_string!(""))
    };
}

/// Tidak pernah terlihat, karena aplikasi ini tidak tampil di Dock. Tanpa menu ini, pintasan seperti
/// Command-V tidak berfungsi di kolom teks.
pub fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let edit = NSMenu::new(mtm);
    for (title, action, key) in [
        ("Undo", sel!(undo:), "z"),
        ("Redo", sel!(redo:), "Z"),
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
        ("Close", sel!(performClose:), "w"),
    ] {
        let (title, key) = (NSString::from_str(title), NSString::from_str(key));
        // SAFETY: action standar AppKit, diterima oleh kolom teks atau jendela yang aktif.
        unsafe { edit.addItemWithTitle_action_keyEquivalent(&title, Some(action), &key) };
    }
    let menu = NSMenu::new(mtm);
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&edit));
    menu.addItem(&item);
    menu
}
