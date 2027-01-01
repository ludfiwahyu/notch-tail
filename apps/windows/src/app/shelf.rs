//! Rak file: yang dititipkan, dibawa keluar, dibagikan, dan menu klik kanannya.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};

use notch_tail_core::app::menu;
use notch_tail_core::features::shelf::strip::Target;

use super::{App, Topic};
use crate::components::popup::Place;
use crate::features::shelf::actions::{self, PLATFORM};
use crate::features::shelf::conversion::{Change, Form};
use crate::features::shelf::menu::{Action, Chosen};
use crate::features::shelf::share::{self, Sharing};
use crate::features::shelf::{Item, archive, data, drag, images};
use crate::notch::Notch;
use crate::utils::{files, window};

/// Nomor kesalahan di `Strings::shelf_failures`.
const NOT_CONVERTED: usize = 1;
const NO_PDF: usize = 2;
const NOT_RENAMED: usize = 3;
const NOT_COMPRESSED: usize = 4;

/// Item yang terpilih saat menunya dibuka.
pub struct Picked {
    ids: HashSet<u64>,
    items: Vec<Item>,
    chosen: Chosen,
}

impl Picked {
    fn paths(&self) -> Vec<PathBuf> {
        let paths = self.items.iter().filter_map(Item::path);
        paths.map(Path::to_path_buf).collect()
    }

    fn images(&self) -> Vec<PathBuf> {
        let mut paths = self.paths();
        paths.retain(|path| images::is_image(path));
        paths
    }
}

impl App {
    /// Isi rak yang baru dilepas di notch, yang sudah siap dibagikan, dan hasil aksinya.
    pub(super) fn follow_shelf(&self) {
        let dropped: Vec<_> = {
            let notches = self.notches.borrow();
            notches.iter().filter_map(Notch::take_drop).collect()
        };
        for (target, items) in dropped {
            match target {
                Target::Shelf => self.shelf.store.borrow_mut().add(items),
                Target::Share => self.share(items),
            }
        }
        let ready = self.package.borrow().as_ref().map(Receiver::try_recv);
        match ready {
            Some(Ok(package)) => {
                self.package.take();
                self.open_sharing(package);
            }
            // Thread-nya berhenti karena isinya tidak bisa dibagikan.
            Some(Err(TryRecvError::Disconnected)) => drop(self.package.take()),
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        // Kesalahannya tidak menutup menu yang sedang dipakai.
        if self.modal.get() || self.open_popup_now().is_some() {
            return;
        }
        match self.shelf.works.take() {
            Some(Ok(path)) => self.shelf.store.borrow_mut().add([data::file(path)]),
            Some(Err(failure)) => self.report(failure),
            None => {}
        }
    }

    /// Memberi tahu bahwa sebuah aksi gagal. `failure` adalah nomornya di `Strings::shelf_failures`.
    fn report(&self, failure: usize) {
        let text = self.settings.borrow().language.strings();
        self.open_popup(
            Topic::Failure(text.shelf_failures[failure]),
            self.beside_notch(),
        );
    }

    /// Menyiapkan isinya di thread lain, lalu membuka jendela Bagikan.
    fn share(&self, items: Vec<Item>) {
        if !items.is_empty() {
            self.package.replace(Some(share::prepare(items)));
        }
    }

    fn open_sharing(&self, package: share::Package) {
        let window = self.with_notch(|notch| notch.window());
        // Yang lama dilepas dulu, supaya isinya tidak tertukar.
        self.sharing.take();
        match Sharing::open(window, package) {
            Ok(sharing) => drop(self.sharing.replace(Some(sharing))),
            Err(error) => eprintln!("jendela Bagikan gagal dibuka: {error}"),
        }
    }

    /// Memilih file untuk dibagikan.
    pub(super) fn choose_files(&self) {
        let window = self.with_notch(|notch| notch.window());
        if let Some(Ok(paths)) = self.modal(|| files::choose(window)) {
            self.share(paths.into_iter().map(data::file).collect());
        }
    }

    /// Item yang terpilih dibawa dengan mouse sampai tombolnya dilepas.
    pub(super) fn carry_items(&self) {
        let (window, items, ids, stamp) = self.with_notch(|notch| {
            let ids = notch.selection().ids().clone();
            (notch.window(), notch.selected_items(), ids, notch.stamp())
        });
        let Some(stamp) = stamp.filter(|_| !items.is_empty()) else {
            return;
        };
        let (copy_only, removes) = {
            let settings = self.settings.borrow();
            (settings.copy_on_drag, settings.remove_after_drag)
        };
        self.shelf.carried.replace(items.clone());
        let taken = self.modal(|| drag::carry(window, &items, &stamp, copy_only));
        self.shelf.carried.take();
        let mut store = self.shelf.store.borrow_mut();
        match taken {
            Some(Ok(true)) if removes => store.remove(&ids),
            // File yang dipindah oleh aplikasi tujuan tidak lagi di tempatnya.
            Some(Ok(_)) => store.clean_up(),
            Some(Err(error)) => eprintln!("isi rak gagal dibawa: {error}"),
            None => {}
        }
    }

    /// Klik kanan di notch ke-`index`. `false` bila tidak ada item di bawah kursor.
    pub(super) fn open_shelf_menu(&self, index: usize) -> bool {
        let picked = {
            let mut notches = self.notches.borrow_mut();
            let Some(notch) = notches.get_mut(index).filter(|notch| notch.can_pick()) else {
                return false;
            };
            notch.pick();
            let (ids, items) = (notch.selection().ids().clone(), notch.selected_items());
            Picked {
                chosen: actions::chosen(&items),
                ids,
                items,
            }
        };
        if picked.chosen.images > 0 {
            images::prepare();
        }
        let (x, y) = window::cursor();
        self.open_popup(Topic::Shelf(Rc::new(picked)), Place::Corner(x, y));
        true
    }

    /// Isi menunya, menurut item yang terpilih saat dibuka.
    pub(super) fn shelf_menu(&self, picked: &Picked) -> Vec<menu::Item> {
        let text = self.settings.borrow().language.strings();
        menu::shelf(picked.chosen, &PLATFORM, text)
    }

    /// Aksi yang dipilih di menunya.
    pub(super) fn run(&self, action: Action) {
        let Topic::Shelf(picked) = self.topic.take() else {
            return;
        };
        let (paths, works) = (picked.paths(), &self.shelf.works);
        let result = match action {
            Action::Open => {
                picked.items.iter().for_each(actions::open);
                Ok(())
            }
            Action::OpenWith => {
                let window = self.with_notch(|notch| notch.window());
                let item = picked.items.first();
                let open = || item.map_or(Ok(()), |item| actions::open_with(window, item));
                // Membatalkannya juga terhitung gagal.
                self.modal(open);
                Ok(())
            }
            Action::Reveal => {
                actions::reveal(paths);
                Ok(())
            }
            Action::Share => {
                self.share(picked.items.clone());
                Ok(())
            }
            Action::Convert => {
                self.ask_format(&picked);
                Ok(())
            }
            Action::CreatePdf => {
                let images = picked.images();
                works.start(NO_PDF, move || images::create_pdf(&images));
                Ok(())
            }
            Action::Compress => {
                works.start(NOT_COMPRESSED, move || {
                    archive::compress(&paths, actions::clock)
                });
                Ok(())
            }
            Action::Rename => {
                self.rename(&picked);
                Ok(())
            }
            Action::Copy => actions::copy(&picked.items),
            Action::CopyPaths => actions::copy_paths(&paths),
            Action::Remove => {
                self.shelf.store.borrow_mut().remove(&picked.ids);
                Ok(())
            }
            // Tidak ditawarkan, lihat `PLATFORM`.
            Action::Preview | Action::RemoveBackground => Ok(()),
        };
        if let Err(error) = result {
            eprintln!("{action:?} gagal: {error}");
        }
    }

    /// Mengganti nama filenya lewat jendela simpan milik Windows, yang juga bisa memindahkannya.
    fn rename(&self, picked: &Picked) {
        let (Some(&id), Some(old)) = (picked.ids.iter().next(), picked.paths().pop()) else {
            return;
        };
        let window = self.with_notch(|notch| notch.window());
        let text = self.settings.borrow().language.strings();
        let title = Action::Rename.title(&PLATFORM, text);
        let title = title.trim_end_matches('…');
        let chosen = self.modal(|| files::choose_name(window, &old, title));
        let Some(Ok(new)) = chosen else {
            return;
        };
        if new == old {
            return;
        }
        match fs::rename(&old, &new) {
            Ok(()) => self.shelf.store.borrow_mut().rename(id, new),
            Err(error) => {
                eprintln!("gagal mengganti nama {}: {error}", old.display());
                self.report(NOT_RENAMED);
            }
        }
    }

    /// Menanyakan format baru untuk gambar yang terpilih.
    fn ask_format(&self, picked: &Picked) {
        let Some(path) = picked.images().pop() else {
            return;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let form = Form::new(name.into_owned(), images::formats());
        self.open_popup(Topic::Convert(path, form), self.beside_notch());
    }

    /// Pilihan di pertanyaan itu berubah, atau gambarnya mulai diubah.
    pub(super) fn change_format(&self, change: Change) {
        let mut topic = self.topic.borrow_mut();
        let Topic::Convert(path, form) = &mut *topic else {
            return;
        };
        form.change(change);
        if change == Change::Start {
            let (path, conversion) = (path.clone(), form.conversion);
            let works = &self.shelf.works;
            works.start(NOT_CONVERTED, move || images::convert(&path, conversion));
        }
    }
}
