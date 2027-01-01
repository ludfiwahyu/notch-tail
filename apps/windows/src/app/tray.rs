//! Ikon di tray, dan menunya. Menu yang sama terbuka dari notch.

use notch_tail_core::features::update::{self, Status};
use notch_tail_core::strings::LANGUAGE_NAMES;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::settings::{Language, Settings};
use crate::utils::window::ICON;

/// Pesan dari ikon di tray.
pub const CALLBACK: u32 = WM_APP + 1;
/// Dikirim saat ikonnya dipilih dengan keyboard.
const KEY_SELECT: u32 = NIN_SELECT | 1;
/// Judul yang lebih panjang membuat menunya selebar layar.
const LONGEST_TEXT: usize = 60;

pub struct Tray {
    window: HWND,
    icon: HICON,
    /// Dikirim Windows setelah taskbar dibuat, juga setelah Explorer dibuka ulang.
    pub taskbar_created: u32,
}

impl Tray {
    pub fn new(window: HWND) -> Self {
        // SAFETY: tanpa syarat. Tanpa ikon sendiri, dipakai ikon bawaan Windows.
        let (icon, taskbar_created) = unsafe {
            let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
            let icon = LoadImageW(instance, ICON, IMAGE_ICON, width, height, LR_SHARED)
                .map(|handle| HICON(handle.0))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION));
            let message = RegisterWindowMessageW(w!("TaskbarCreated"));
            (icon.unwrap_or_default(), message)
        };
        let tray = Self {
            window,
            icon,
            taskbar_created,
        };
        tray.show();
        tray
    }

    pub fn show(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = self.icon;
        for (unit, letter) in data.szTip.iter_mut().zip("Notch Tail".encode_utf16()) {
            *unit = letter;
        }
        // SAFETY: `data` terisi lengkap. Gagal berarti taskbar belum ada, dan `taskbar_created`
        // memanggil fungsi ini lagi.
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: gagal berarti ikonnya memang sudah tidak ada.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }
}

/// Tempat menunya dibuka, bila pesan dari ikon tray itu memintanya.
pub fn requested_at(wparam: WPARAM, lparam: LPARAM) -> Option<(i32, i32)> {
    let word = |value: usize| i32::from(value as u16 as i16);
    let event = u32::from(lparam.0 as u16);
    matches!(event, NIN_SELECT | KEY_SELECT | WM_CONTEXTMENU)
        .then(|| (word(wparam.0), word(wparam.0 >> 16)))
}

/// Yang dipilih pengguna di menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    ClosedLyrics,
    Pinyin,
    Sooner,
    Later,
    Refetch,
    Settings,
    Language(Language),
    OpenAtLogin,
    AutoUpdate,
    CheckUpdate,
    Reopen,
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Keterangan, tidak bisa dipilih.
    Note(String),
    Line,
    Entry {
        title: &'static str,
        choice: Choice,
        checked: bool,
        enabled: bool,
    },
    Group(&'static str, Vec<Item>),
}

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
}

pub fn items(facts: Facts) -> Vec<Item> {
    let settings = facts.settings;
    let text = settings.language.strings();
    let entry = |title, choice| Item::Entry {
        title,
        choice,
        checked: false,
        enabled: true,
    };
    let toggle = |title, choice, checked| Item::Entry {
        title,
        choice,
        checked,
        enabled: true,
    };
    let offset = match settings.offset_ms {
        0 => "0".to_string(),
        offset => format!("{offset:+}"),
    };

    let mut items: Vec<Item> = facts.status.into_iter().map(Item::Note).collect();
    items.extend([
        Item::Line,
        toggle(
            text.closed_lyrics,
            Choice::ClosedLyrics,
            settings.closed_lyrics,
        ),
        toggle("Pinyin", Choice::Pinyin, settings.pinyin),
        Item::Line,
        Item::Note(format!("{}: {offset} ms", text.offset)),
        entry(text.sooner, Choice::Sooner),
        entry(text.later, Choice::Later),
    ]);
    if facts.has_song {
        items.extend([Item::Line, entry(text.refetch_lyrics, Choice::Refetch)]);
    }
    let languages = Language::ALL.into_iter().zip(LANGUAGE_NAMES);
    let languages = languages.map(|(language, name)| {
        toggle(
            name,
            Choice::Language(language),
            language == settings.language,
        )
    });
    let update = if matches!(facts.update, Status::Ready(_)) {
        entry(text.update.restart, Choice::Reopen)
    } else {
        let busy = matches!(facts.update, Status::Checking | Status::Downloading(_));
        Item::Entry {
            title: text.update.check,
            choice: Choice::CheckUpdate,
            checked: false,
            enabled: facts.updatable && !busy,
        }
    };
    items.extend([
        Item::Line,
        entry(text.settings, Choice::Settings),
        Item::Group(text.language, languages.collect()),
        toggle(
            text.open_at_login,
            Choice::OpenAtLogin,
            facts.opens_at_login,
        ),
        toggle(
            text.update.automatic,
            Choice::AutoUpdate,
            settings.auto_update,
        ),
        update,
    ]);
    items.extend(facts.update.note(text).map(Item::Note));
    let version = format!("{} {}", text.version, update::version_name());
    items.extend([
        Item::Note(version),
        Item::Line,
        entry(text.close_app, Choice::Quit),
    ]);
    items
}

/// Membuka menu dan menunggu pilihan pengguna. `None` bila menunya ditutup begitu saja.
pub fn ask(window: HWND, (x, y): (i32, i32), items: &[Item]) -> Result<Option<Choice>> {
    let mut choices = Vec::new();
    let menu = Menu::new(items, &mut choices)?;
    // SAFETY: jendela dan menunya ada sampai fungsi ini selesai.
    let id = unsafe {
        // Tanpa fokus, menunya tidak tertutup saat pengguna mengeklik di tempat lain.
        let previous = GetForegroundWindow();
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let id = TrackPopupMenuEx(menu.0, flags.0, x, y, window, None).0;
        if GetForegroundWindow() == window && !previous.is_invalid() {
            let _ = SetForegroundWindow(previous);
        }
        id
    };
    // Nol berarti tidak ada yang dipilih.
    let index = usize::try_from(id).unwrap_or(0).checked_sub(1);
    Ok(index.and_then(|index| choices.get(index).copied()))
}

struct Menu(HMENU);

impl Menu {
    /// Nomor setiap isi menu adalah letaknya di `choices`, dihitung dari satu.
    fn new(items: &[Item], choices: &mut Vec<Choice>) -> Result<Self> {
        // SAFETY: semua teksnya disalin Windows, dan `menu` masih ada selama diisi.
        unsafe {
            let menu = Self(CreatePopupMenu()?);
            for item in items {
                match item {
                    Item::Note(title) => {
                        AppendMenuW(menu.0, MF_STRING | MF_GRAYED, 0, &label(title))?;
                    }
                    Item::Line => AppendMenuW(menu.0, MF_SEPARATOR, 0, None)?,
                    Item::Entry {
                        title,
                        choice,
                        checked,
                        enabled,
                    } => {
                        choices.push(*choice);
                        let mut flags = MF_STRING;
                        if *checked {
                            flags |= MF_CHECKED;
                        }
                        if !enabled {
                            flags |= MF_GRAYED;
                        }
                        AppendMenuW(menu.0, flags, choices.len(), &label(title))?;
                    }
                    Item::Group(title, items) => {
                        let group = Self::new(items, choices)?;
                        AppendMenuW(menu.0, MF_POPUP, group.0.0.addr(), &label(title))?;
                        // Sekarang dihancurkan bersama menu induknya.
                        std::mem::forget(group);
                    }
                }
            }
            Ok(menu)
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: menunya milik struct ini, dan sudah tertutup.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// Di menu Windows, `&` menggarisbawahi huruf sesudahnya dan tab memulai kolom baru.
fn label(text: &str) -> HSTRING {
    let mut short: String = text.chars().take(LONGEST_TEXT).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    HSTRING::from(short.replace('&', "&&").replace('\t', " "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notch_tail_core::features::update::Version;

    fn menu(update: &Status, has_song: bool, updatable: bool) -> Vec<Item> {
        items(Facts {
            settings: &Settings::default(),
            status: vec!["Lagu".into()],
            has_song,
            opens_at_login: false,
            update,
            updatable,
        })
    }

    fn entries(items: &[Item]) -> Vec<(Choice, bool)> {
        let entries = items.iter().flat_map(|item| match item {
            Item::Entry {
                choice, enabled, ..
            } => vec![(*choice, *enabled)],
            Item::Group(_, items) => entries(items),
            Item::Note(_) | Item::Line => Vec::new(),
        });
        entries.collect()
    }

    #[test]
    fn every_menu_item_has_its_own_command() {
        let items = menu(&Status::Idle, true, true);
        let expected: Vec<Choice> = entries(&items).iter().map(|entry| entry.0).collect();
        for (index, choice) in expected.iter().enumerate() {
            assert!(!expected[..index].contains(choice), "{choice:?} dua kali");
        }
        let mut choices = Vec::new();
        let native = Menu::new(&items, &mut choices).unwrap();
        assert_eq!(choices, expected);
        // SAFETY: menunya masih ada.
        let count = unsafe { GetMenuItemCount(Some(native.0)) };
        assert_eq!(count as usize, items.len());
    }

    #[test]
    fn the_app_can_always_be_closed_from_the_last_entry() {
        for (status, has_song) in [(Status::Idle, false), (Status::Checking, true)] {
            let items = menu(&status, has_song, false);
            let Some(Item::Entry {
                title,
                choice: Choice::Quit,
                enabled: true,
                ..
            }) = items.last()
            else {
                panic!("{:?}", items.last());
            };
            assert_eq!(*title, "Tutup Notch Tail");
        }
    }

    #[test]
    fn lyrics_can_only_be_fetched_again_during_a_song() {
        let has_refetch = |has_song| {
            let items = menu(&Status::Idle, has_song, true);
            entries(&items).contains(&(Choice::Refetch, true))
        };
        assert!(has_refetch(true));
        assert!(!has_refetch(false));
    }

    #[test]
    fn the_update_entry_follows_the_update() {
        let version = Version(0, 2, 0);
        let entry = |status: Status, updatable| {
            let found = entries(&menu(&status, false, updatable));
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

    #[test]
    fn titles_are_shown_as_they_are_written() {
        assert_eq!(label("Simon & Garfunkel"), "Simon && Garfunkel");
        assert_eq!(label("a\tb"), "a b");
        let long = "晴".repeat(LONGEST_TEXT + 1);
        let expected = "晴".repeat(LONGEST_TEXT) + "…";
        assert_eq!(label(&long), expected.as_str());
    }

    #[test]
    fn the_tray_icon_opens_the_menu_with_mouse_or_keyboard() {
        let at = |event: u32| {
            let corner = WPARAM((1400 << 16) | 0xfff0);
            requested_at(corner, LPARAM((1 << 16) | event as isize))
        };
        for event in [NIN_SELECT, KEY_SELECT, WM_CONTEXTMENU] {
            assert_eq!(
                at(event),
                Some((-16, 1400)),
                "layar di kiri bernilai negatif"
            );
        }
        assert_eq!(at(WM_MOUSEMOVE), None);
    }
}
