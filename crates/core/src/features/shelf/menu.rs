//! Menu klik kanan sebuah item di rak.

use crate::components::painter::Icon;
use crate::strings::Strings;

/// Yang bisa dilakukan dengan item yang terpilih.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Open,
    OpenWith,
    /// Tampilkan di Finder atau File Explorer.
    Reveal,
    Preview,
    Share,
    RemoveBackground,
    Convert,
    CreatePdf,
    Compress,
    Rename,
    Copy,
    CopyPaths,
    Remove,
}

/// Yang berbeda di setiap platform.
pub struct Platform {
    /// Yang belum bisa dilakukan di sana.
    pub missing: &'static [Action],
    /// Filenya ditampilkan di File Explorer, bukan di Finder.
    pub explorer: bool,
}

impl Platform {
    /// Platform yang punya semuanya.
    pub const COMPLETE: Self = Self {
        missing: &[],
        explorer: false,
    };
}

impl Action {
    pub fn title(self, platform: &Platform, text: &Strings) -> &'static str {
        let [
            open,
            open_with,
            reveal,
            preview,
            share,
            _,
            remove_background,
            convert,
            create_pdf,
            compress,
            rename,
            copy,
            copy_paths,
            remove,
        ] = text.shelf_menu;
        match self {
            Self::Open => open,
            Self::OpenWith => open_with,
            Self::Reveal if platform.explorer => text.show_in_explorer,
            Self::Reveal => reveal,
            Self::Preview => preview,
            Self::Share => share,
            Self::RemoveBackground => remove_background,
            Self::Convert => convert,
            Self::CreatePdf => create_pdf,
            Self::Compress => compress,
            Self::Rename => rename,
            Self::Copy => copy,
            Self::CopyPaths => copy_paths,
            Self::Remove => remove,
        }
    }
}

impl Action {
    pub fn icon(self) -> Icon {
        match self {
            Self::Open => Icon::Open,
            Self::OpenWith => Icon::OpenWith,
            Self::Reveal => Icon::Folder,
            Self::Preview => Icon::Eye,
            Self::Share => Icon::Share,
            Self::RemoveBackground => Icon::Cutout,
            Self::Convert => Icon::Image,
            Self::CreatePdf => Icon::Pdf,
            Self::Compress => Icon::Archive,
            Self::Rename => Icon::Rename,
            Self::Copy => Icon::Copy,
            Self::CopyPaths => Icon::Link,
            Self::Remove => Icon::Delete,
        }
    }
}

/// Nama kelompok `Entry::Images`.
pub fn images_title(text: &Strings) -> &'static str {
    text.shelf_menu[5]
}

/// Satu baris menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Action(Action),
    /// Aksi untuk gambar, yang boleh dikelompokkan di submenu.
    Images(Vec<Action>),
    Line,
}

/// Item yang terpilih.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chosen {
    pub items: usize,
    pub files: usize,
    pub images: usize,
    /// Ada yang bisa dibuka aplikasi lain. Folder dan teks tidak termasuk.
    pub opens: bool,
}

pub fn entries(chosen: Chosen, platform: &Platform) -> Vec<Entry> {
    let single = chosen.items == 1;
    let has_files = chosen.files > 0;
    let actions = |candidates: &[(Action, bool)]| -> Vec<Action> {
        let offered = candidates.iter();
        let offered =
            offered.filter(|(action, possible)| *possible && !platform.missing.contains(action));
        offered.map(|(action, _)| *action).collect()
    };
    let all = |candidates: &[(Action, bool)]| actions(candidates).into_iter().map(Entry::Action);
    let images = actions(&[
        (Action::RemoveBackground, chosen.images == 1),
        (Action::Convert, chosen.images == 1),
        (Action::CreatePdf, chosen.images > 0),
    ]);
    let mut entries: Vec<_> = all(&[
        (Action::Open, true),
        (Action::OpenWith, chosen.opens),
        (Action::Reveal, has_files),
        (Action::Preview, has_files),
    ])
    .collect();
    entries.push(Entry::Line);
    entries.extend(all(&[(Action::Share, true)]));
    if !images.is_empty() {
        entries.push(Entry::Images(images));
    }
    entries.extend(all(&[
        (Action::Compress, has_files),
        (Action::Rename, has_files && single),
        (Action::Copy, true),
        (Action::CopyPaths, has_files),
    ]));
    entries.push(Entry::Line);
    entries.extend(all(&[(Action::Remove, true)]));
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(chosen: Chosen, platform: &Platform) -> Vec<Action> {
        let entries = entries(chosen, platform).into_iter();
        let actions = entries.flat_map(|entry| match entry {
            Entry::Action(action) => vec![action],
            Entry::Images(actions) => actions,
            Entry::Line => Vec::new(),
        });
        actions.collect()
    }

    #[test]
    fn a_picture_can_do_everything() {
        let picture = Chosen {
            items: 1,
            files: 1,
            images: 1,
            opens: true,
        };
        assert_eq!(offered(picture, &Platform::COMPLETE).len(), 13);
        let platform = Platform {
            missing: &[Action::Preview, Action::RemoveBackground],
            explorer: true,
        };
        let left = offered(picture, &platform);
        assert_eq!(left.len(), 11);
        assert!(platform.missing.iter().all(|action| !left.contains(action)));
    }

    #[test]
    fn notes_have_no_file_actions() {
        let note = Chosen {
            items: 1,
            ..Chosen::default()
        };
        let usual = [Action::Open, Action::Share, Action::Copy, Action::Remove];
        assert_eq!(offered(note, &Platform::COMPLETE), usual);
    }

    #[test]
    fn only_one_item_is_renamed_or_converted() {
        let several = Chosen {
            items: 3,
            files: 3,
            images: 2,
            opens: true,
        };
        let offered = offered(several, &Platform::COMPLETE);
        for action in [Action::Rename, Action::Convert, Action::RemoveBackground] {
            assert!(!offered.contains(&action), "{action:?}");
        }
        assert!(offered.contains(&Action::CreatePdf));
    }
}
