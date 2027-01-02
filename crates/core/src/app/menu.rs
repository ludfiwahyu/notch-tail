//! Isi menu di tray Windows dan di menu bar macOS, menu rak file, serta pertanyaan sebelum lirik
//! hasil edit dibuang atau ditutup.
//! Windows menggambarnya sendiri, macOS mengubahnya menjadi menu AppKit.

use crate::components::painter::Icon;
use crate::components::sheet;
use crate::features::battery::Battery;
use crate::features::shelf::conversion::Change;
use crate::features::shelf::menu::{self as shelf, Action, Chosen, Entry};
use crate::features::update::{self, Status};
use crate::settings::{Language, Settings};
use crate::strings::{LANGUAGE_NAMES, Strings};

/// Yang dipilih pengguna.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    /// Menampilkan pemutar, atau hanya liriknya.
    Player,
    ClosedLyrics,
    Overlay,
    /// Lirik yang melayang bisa diklik dan digeser.
    OverlayClicks,
    Pinyin,
    Sooner,
    Later,
    Edit,
    Refetch,
    /// Lirik hasil edit boleh dibuang.
    Discard,
    /// Perubahan di editor disimpan dulu sebelum ditutup.
    Save,
    DoNotSave,
    Settings,
    /// Pengaturan baterai milik sistem.
    BatterySettings,
    Language(Language),
    /// Aksi untuk item yang terpilih di rak.
    Shelf(Action),
    /// Pilihan saat mengubah format gambar.
    Convert(Change),
    OpenAtLogin,
    AutoUpdate,
    CheckUpdate,
    Reopen,
    Quit,
}

pub type Item = sheet::Item<Choice>;

/// Keadaan yang menentukan isi menu.
pub struct Facts<'a> {
    pub settings: &'a Settings,
    /// Lagu yang sedang diputar serta keadaan liriknya.
    pub status: Vec<String>,
    pub has_song: bool,
    pub opens_at_login: bool,
    pub update: &'a Status,
    /// `false` untuk build lokal, yang tidak pernah memperbarui dirinya.
    pub updatable: bool,
    /// Versi portable, yang hanya diganti oleh pengguna.
    pub portable: bool,
}

pub fn items(facts: Facts) -> Vec<Item> {
    let settings = facts.settings;
    let text = settings.language.strings();
    let entry = |icon, title, choice, enabled| Item::Entry {
        icon,
        title,
        choice,
        enabled,
        closes: true,
    };
    let switch = |icon, title, choice, on| Item::Switch {
        icon,
        title,
        choice,
        on,
    };

    let mut status = facts.status.into_iter();
    let mut items = vec![
        Item::Heading {
            icon: Icon::Music,
            title: status.next().unwrap_or_default(),
            details: status.collect(),
        },
        Item::Line,
        Item::Group(text.groups.shown),
        switch(Icon::Play, text.player, Choice::Player, settings.player),
        switch(
            Icon::Lyrics,
            text.closed_lyrics,
            Choice::ClosedLyrics,
            settings.closed_lyrics,
        ),
        switch(
            Icon::Overlay,
            text.overlay,
            Choice::Overlay,
            settings.overlay,
        ),
    ];
    if settings.overlay {
        items.push(switch(
            Icon::Move,
            text.move_overlay,
            Choice::OverlayClicks,
            settings.overlay_clickable,
        ));
    }
    items.push(switch(
        Icon::Pinyin,
        "Pinyin",
        Choice::Pinyin,
        settings.pinyin,
    ));

    // Tanpa lagu barisnya tetap ada, supaya yang lain tidak bergeser saat lagunya berganti.
    let has_song = facts.has_song;
    items.extend([
        Item::Line,
        Item::Group(text.lyrics),
        entry(Icon::Edit, text.edit_lyrics, Choice::Edit, has_song),
        entry(
            Icon::Refresh,
            text.refetch_lyrics,
            Choice::Refetch,
            has_song,
        ),
        Item::Stepper {
            icon: Icon::Clock,
            title: text.offset,
            value: match settings.offset_ms {
                0 => "0 ms".into(),
                offset => format!("{offset:+} ms"),
            },
            choices: [Choice::Later, Choice::Sooner],
        },
    ]);

    let languages = Language::ALL.into_iter().zip(LANGUAGE_NAMES);
    let is_used = |language: &Language| *language == settings.language;
    let version = format!("{} {}", text.version, update::version_name(facts.portable));
    items.extend([
        Item::Line,
        Item::Group(text.groups.app),
        Item::Options {
            icon: Icon::Globe,
            title: text.language,
            options: languages
                .map(|(language, name)| (name, Choice::Language(language)))
                .collect(),
            selected: Language::ALL.iter().position(is_used).unwrap_or(0),
        },
        switch(
            Icon::Power,
            text.open_at_login,
            Choice::OpenAtLogin,
            facts.opens_at_login,
        ),
    ]);
    if !facts.portable {
        items.extend([
            switch(
                Icon::Sync,
                text.update.automatic,
                Choice::AutoUpdate,
                settings.auto_update,
            ),
            update_entry(text, facts.update, facts.updatable),
        ]);
    }
    items.extend([
        Item::Note(match facts.update.note(text) {
            Some(note) => format!("{version} · {note}"),
            None => version,
        }),
        Item::Line,
        entry(Icon::Settings, text.settings, Choice::Settings, true),
        entry(Icon::Close, text.close_app, Choice::Quit, true),
    ]);
    items
}

fn update_entry(text: &Strings, update: &Status, updatable: bool) -> Item {
    if matches!(update, Status::Ready(_)) {
        return Item::Entry {
            icon: Icon::Restart,
            title: text.update.restart,
            choice: Choice::Reopen,
            enabled: true,
            closes: true,
        };
    }
    let busy = matches!(update, Status::Checking | Status::Downloading(_));
    Item::Entry {
        icon: Icon::Download,
        title: text.update.check,
        choice: Choice::CheckUpdate,
        enabled: updatable && !busy,
        // Hasilnya langsung terlihat di bawahnya.
        closes: false,
    }
}

/// Lirik lagu ini pernah diedit, dan akan hilang bila diambil ulang.
pub fn discard_question(text: &Strings) -> Vec<Item> {
    vec![
        Item::Heading {
            icon: Icon::Warning,
            title: text.refetch_title.into(),
            details: vec![text.refetch_warning.into()],
        },
        Item::Buttons(vec![
            (text.fetch_again, Some(Choice::Discard)),
            (text.cancel, None),
        ]),
    ]
}

/// Editor lirik akan ditutup selagi ada perubahan yang belum disimpan.
pub fn unsaved_question(text: &Strings) -> Vec<Item> {
    vec![
        Item::Heading {
            icon: Icon::Edit,
            title: text.unsaved.into(),
            details: Vec::new(),
        },
        Item::Buttons(vec![
            (text.save, Some(Choice::Save)),
            (text.do_not_save, Some(Choice::DoNotSave)),
            (text.cancel, None),
        ]),
    ]
}

/// Menu klik kanan item di rak. Aksi untuk gambar tidak punya submenu sendiri di sini.
pub fn shelf(chosen: Chosen, platform: &shelf::Platform, text: &Strings) -> Vec<Item> {
    let entry = |action: Action| Item::Entry {
        icon: action.icon(),
        title: action.title(platform, text),
        choice: Choice::Shelf(action),
        enabled: true,
        closes: true,
    };
    let entries = shelf::entries(chosen, platform).into_iter();
    let items = entries.flat_map(|found| match found {
        Entry::Action(action) => vec![entry(action)],
        Entry::Images(actions) => actions.into_iter().map(entry).collect(),
        Entry::Line => vec![Item::Line],
    });
    items.collect()
}

/// Sebuah aksi gagal dijalankan.
pub fn failure(message: &str) -> Vec<Item> {
    vec![
        Item::Heading {
            icon: Icon::Warning,
            title: message.into(),
            details: Vec::new(),
        },
        Item::Buttons(vec![("OK", None)]),
    ]
}

/// Rincian baterai, yang terbuka saat baterainya diklik.
pub fn battery(battery: Battery, text: &Strings) -> Vec<Item> {
    let details = battery.details(text).into_iter();
    vec![
        Item::Heading {
            icon: Icon::Battery,
            title: battery.title(text),
            details: details.map(|(_, detail)| detail).collect(),
        },
        Item::Line,
        Item::Entry {
            icon: Icon::Settings,
            title: text.battery_settings,
            choice: Choice::BatterySettings,
            enabled: true,
            closes: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::update::Version;

    fn menu(update: &Status, has_song: bool, updatable: bool) -> Vec<Item> {
        items(Facts {
            settings: &Settings::default(),
            status: vec!["Lagu".into(), "Lirik".into()],
            has_song,
            opens_at_login: false,
            update,
            updatable,
            portable: false,
        })
    }

    /// Semua pilihan, dan apakah bisa dipilih sekarang.
    fn choices(items: &[Item]) -> Vec<(Choice, bool)> {
        let choices = items.iter().flat_map(|item| match item {
            Item::Entry {
                choice, enabled, ..
            } => vec![(*choice, *enabled)],
            Item::Switch { choice, .. } => vec![(*choice, true)],
            Item::Stepper { choices, .. } => choices.map(|choice| (choice, true)).into(),
            Item::Options { options, .. } => {
                options.iter().map(|(_, choice)| (*choice, true)).collect()
            }
            Item::Buttons(buttons) => buttons
                .iter()
                .filter_map(|(_, choice)| Some(((*choice)?, true)))
                .collect(),
            Item::Heading { .. } | Item::Line | Item::Group(_) | Item::Note(_) => Vec::new(),
        });
        choices.collect()
    }

    #[test]
    fn every_choice_is_offered_once() {
        let found = choices(&menu(&Status::Idle, true, true));
        for (index, choice) in found.iter().enumerate() {
            assert!(!found[..index].contains(choice), "{choice:?} dua kali");
        }
        assert_eq!(found.len(), 15, "{found:?}");
    }

    /// Setelah judulnya, setiap kelompok punya nama kecuali yang terakhir, dan tidak ada yang kosong.
    #[test]
    fn every_group_has_a_name_and_rows() {
        let items = menu(&Status::Idle, true, true);
        let groups: Vec<_> = items.split(|item| *item == Item::Line).collect();
        let (last, named) = groups[1..].split_last().unwrap();
        let text = Language::Indonesian.strings();
        let names = [text.groups.shown, text.lyrics, text.groups.app];
        assert_eq!(named.len(), names.len());
        for (group, name) in named.iter().zip(names) {
            assert_eq!(group[0], Item::Group(name));
            assert!(choices(group).len() > 1, "{name}");
        }
        let last: Vec<_> = choices(last)
            .into_iter()
            .map(|(choice, _)| choice)
            .collect();
        assert_eq!(last, [Choice::Settings, Choice::Quit]);
    }

    #[test]
    fn floating_lyrics_can_be_made_movable_from_the_menu() {
        for overlay in [true, false] {
            let settings = Settings {
                overlay,
                ..Settings::default()
            };
            let items = items(Facts {
                settings: &settings,
                status: Vec::new(),
                has_song: true,
                opens_at_login: false,
                update: &Status::Idle,
                updatable: true,
                portable: false,
            });
            let found = items.iter().find_map(|item| match item {
                Item::Switch {
                    choice: Choice::OverlayClicks,
                    on,
                    ..
                } => Some(*on),
                _ => None,
            });
            assert_eq!(found, overlay.then_some(false), "mati sejak awal");
        }
    }

    #[test]
    fn the_app_can_always_be_closed_from_the_last_entry() {
        for (status, has_song) in [(Status::Idle, false), (Status::Checking, true)] {
            let items = menu(&status, has_song, false);
            let Some(Item::Entry {
                title,
                choice: Choice::Quit,
                enabled: true,
                closes: true,
                ..
            }) = items.last()
            else {
                panic!("{:?}", items.last());
            };
            assert_eq!(*title, "Tutup Notch Tail");
        }
    }

    #[test]
    fn lyrics_can_only_be_changed_during_a_song() {
        for has_song in [true, false] {
            let found = choices(&menu(&Status::Idle, has_song, true));
            for choice in [Choice::Edit, Choice::Refetch] {
                assert!(found.contains(&(choice, has_song)), "{choice:?}");
            }
        }
    }

    #[test]
    fn the_update_entry_follows_the_update() {
        let version = Version(0, 2, 0);
        let entry = |status: Status, updatable| {
            let found = choices(&menu(&status, false, updatable));
            let mut found = found
                .into_iter()
                .filter(|(choice, _)| matches!(choice, Choice::CheckUpdate | Choice::Reopen));
            let entry = found.next().unwrap();
            assert_eq!(found.next(), None);
            entry
        };
        assert_eq!(entry(Status::Idle, true), (Choice::CheckUpdate, true));
        assert_eq!(entry(Status::Idle, false), (Choice::CheckUpdate, false));
        assert_eq!(
            entry(Status::Downloading(version), true),
            (Choice::CheckUpdate, false)
        );
        assert_eq!(entry(Status::Ready(version), true), (Choice::Reopen, true));
    }

    /// Versi portable hanya diganti oleh pengguna.
    #[test]
    fn a_portable_app_says_so_and_offers_no_updates() {
        let menu = |portable| {
            items(Facts {
                settings: &Settings::default(),
                status: Vec::new(),
                has_song: false,
                opens_at_login: false,
                update: &Status::Idle,
                updatable: !portable,
                portable,
            })
        };
        let version = |items: &[Item]| {
            items.iter().rev().find_map(|item| match item {
                Item::Note(note) => Some(note.clone()),
                _ => None,
            })
        };
        let updates = |items: &[Item]| {
            let updates = |(choice, _): &(Choice, bool)| {
                matches!(choice, Choice::AutoUpdate | Choice::CheckUpdate)
            };
            choices(items).iter().filter(|found| updates(found)).count()
        };
        let (usual, portable) = (menu(false), menu(true));
        assert!(!version(&usual).unwrap().contains("portable"));
        assert!(version(&portable).unwrap().contains("portable"));
        assert_eq!((updates(&usual), updates(&portable)), (2, 0));
    }

    #[test]
    fn a_question_can_always_be_cancelled() {
        for language in Language::ALL {
            let text = language.strings();
            for question in [discard_question(text), unsaved_question(text)] {
                let Some(Item::Buttons(buttons)) = question.last() else {
                    panic!("{question:?}");
                };
                assert_eq!(buttons.last(), Some(&(text.cancel, None)));
            }
        }
    }

    #[test]
    fn a_picture_in_the_shelf_offers_every_action_once() {
        let picture = Chosen {
            items: 1,
            files: 1,
            images: 1,
            opens: true,
        };
        let text = Language::Indonesian.strings();
        let platform = shelf::Platform {
            missing: &[Action::Preview],
            explorer: true,
        };
        let items = shelf(picture, &platform, text);
        let found = choices(&items);
        assert_eq!(found.len(), 12);
        for (index, choice) in found.iter().enumerate() {
            assert!(!found[..index].contains(choice), "{choice:?} dua kali");
        }
        assert!(!found.contains(&(Choice::Shelf(Action::Preview), true)));
        let explorer = |item: &Item| matches!(item, Item::Entry { title, .. } if *title == text.show_in_explorer);
        assert!(items.iter().any(explorer));
    }

    #[test]
    fn the_offset_is_written_with_its_sign() {
        let value = |offset_ms| {
            let settings = Settings {
                offset_ms,
                ..Settings::default()
            };
            let items = items(Facts {
                settings: &settings,
                status: Vec::new(),
                has_song: false,
                opens_at_login: false,
                update: &Status::Idle,
                updatable: false,
                portable: false,
            });
            items.into_iter().find_map(|item| match item {
                Item::Stepper { value, .. } => Some(value),
                _ => None,
            })
        };
        assert_eq!(value(0).as_deref(), Some("0 ms"));
        assert_eq!(value(300).as_deref(), Some("+300 ms"));
        assert_eq!(value(-100).as_deref(), Some("-100 ms"));
    }
}
