//! Menu di menu bar.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSControlStateValueOn, NSMenu, NSMenuItem};
use objc2_foundation::{NSString, ns_string};

use super::Controller;
use crate::settings::Toggle;
use notch_tail_core::features::music::sync::{Lyrics, Translation};
use notch_tail_core::strings::Strings;

impl Controller {
    /// Lagu yang sedang diputar serta keadaan lirik dan terjemahannya.
    fn status(&self, text: &Strings) -> Vec<String> {
        let state = self.ivars().sync.lock().unwrap();
        if !state.is_permitted() {
            return vec![text.not_permitted.into()];
        }
        let Some(track) = state.playback().map(|song| &song.track) else {
            return vec![text.nothing_playing.into()];
        };
        let lyrics = match state.lyrics {
            Lyrics::Searching => text.searching.into(),
            Lyrics::Offline => text.offline.into(),
            Lyrics::NotFound => text.not_found.into(),
            Lyrics::Found(Some(service)) => format!("{} {service}", text.lyrics_from),
            Lyrics::Found(None) => text.edited_lyrics.into(),
        };
        let translation = match state.translation {
            Translation::Idle => None,
            Translation::Running { done, total } => {
                Some(format!("{} {done}/{total}", text.translating))
            }
            Translation::NotInstalled => Some(text.translation_not_installed.into()),
            Translation::Failed => Some(text.translation_failed.into()),
        };
        let song = format!("{} — {}", track.name, track.artist);
        [song, lyrics].into_iter().chain(translation).collect()
    }

    pub(super) fn fill_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        let settings = self.ivars().settings.borrow();
        let text = settings.language.strings();
        menu.removeAllItems();
        for status in self.status(text) {
            add_inactive_item(menu, &status);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));

        for (title, toggle, on) in [
            (
                text.closed_lyrics,
                Toggle::ClosedLyrics,
                settings.closed_lyrics,
            ),
            (text.overlay, Toggle::Overlay, settings.overlay),
            ("Pinyin", Toggle::Pinyin, settings.pinyin),
        ] {
            self.add_item(menu, title, sel!(toggleSetting:), on)
                .setTag(toggle as isize);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let offset = match settings.offset_ms {
            0 => "0".to_string(),
            offset => format!("{offset:+}"),
        };
        menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
            &NSString::from_str(&format!("{}: {offset} ms", text.offset)),
            mtm,
        ));
        self.add_item(menu, text.sooner, sel!(showSooner:), false);
        self.add_item(menu, text.later, sel!(showLater:), false);
        if self.ivars().sync.lock().unwrap().playback().is_some() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            self.add_item(menu, text.edit_lyrics, sel!(editLyrics:), false);
            self.add_item(menu, text.refetch_lyrics, sel!(refetchLyrics:), false);
        }

        menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.add_item(menu, text.settings, sel!(openSettings:), false)
            .setKeyEquivalent(ns_string!(","));
        // SAFETY: tanpa target, `terminate:` sampai ke NSApplication.
        unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(text.quit),
                Some(sel!(terminate:)),
                ns_string!("q"),
            )
        };
    }

    fn add_item(
        &self,
        menu: &NSMenu,
        title: &str,
        action: Sel,
        checked: bool,
    ) -> Retained<NSMenuItem> {
        // SAFETY: semua action yang dipakai ada di Controller dan menerima NSMenuItem.
        let item = unsafe {
            let item = menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                ns_string!(""),
            );
            item.setTarget(Some(self));
            item
        };
        if checked {
            item.setState(NSControlStateValueOn);
        }
        item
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
