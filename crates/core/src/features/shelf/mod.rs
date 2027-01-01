//! Isi rak file: file, tautan, dan teks yang dititipkan ke notch.

pub mod archive;
pub mod conversion;
pub mod menu;
pub mod pdf;
pub mod strip;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Nama teks yang panjang dipotong.
const MAX_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Item {
    File {
        path: PathBuf,
        /// Menemukan file yang sudah dipindah atau diganti namanya.
        bookmark: Vec<u8>,
    },
    Link {
        url: String,
    },
    Text {
        text: String,
    },
}

/// Cara sebuah platform mengikuti file yang dipindah.
#[derive(Clone, Copy)]
pub struct Tracker {
    /// Tanda pengenal file itu. Kosong bila tidak bisa dibuat, dan filenya tetap bisa dipakai
    /// selama tidak dipindah.
    pub mark: fn(&Path) -> Vec<u8>,
    /// Letak file dengan tanda itu sekarang. `None` bila sudah dihapus, juga bila masih ada di tempat
    /// sampah.
    pub find: fn(&[u8]) -> Option<PathBuf>,
}

impl Item {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File { path, .. } => Some(path),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::File { path, .. } => path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            Self::Link { url } => {
                let address = url.split_once("://").map_or(&**url, |(_, address)| address);
                address.trim_end_matches('/').to_string()
            }
            Self::Text { text } => {
                let line = text.trim().lines().next().unwrap_or_default();
                line.chars().take(MAX_NAME).collect()
            }
        }
    }

    /// Teks yang dibawa dari aplikasi lain. Alamat web menjadi tautan, dan teks kosong dilewati.
    pub fn from_text(text: &str) -> Option<Self> {
        let address = text.trim();
        if address.is_empty() {
            return None;
        }
        let is_link = ["http://", "https://"]
            .iter()
            .any(|scheme| address.starts_with(scheme))
            && !address.contains(char::is_whitespace);
        Some(if is_link {
            Self::Link {
                url: address.to_string(),
            }
        } else {
            Self::Text {
                text: text.to_string(),
            }
        })
    }

    /// Mengikuti file yang dipindah. `false` bila filenya sudah tidak ada.
    fn locate(&mut self, tracker: Tracker) -> bool {
        let Self::File { path, bookmark } = self else {
            return true;
        };
        if path.exists() {
            return true;
        }
        if bookmark.is_empty() {
            return false;
        }
        let Some(found) = (tracker.find)(bookmark).filter(|found| found.exists()) else {
            return false;
        };
        *path = found;
        true
    }

    /// Isi yang sama tidak dititipkan dua kali.
    fn is_same(&self, other: &Self) -> bool {
        match (self.path(), other.path()) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self == other,
            _ => false,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    items: Vec<Item>,
}

/// Isi rak, dipakai bersama oleh rak di semua layar. Setiap perubahan langsung disimpan.
pub struct Store {
    path: PathBuf,
    tracker: Tracker,
    items: Vec<(u64, Item)>,
    next_id: u64,
    version: u64,
}

impl Store {
    /// Item yang filenya sudah tidak ada dilewati.
    pub fn load(path: PathBuf, tracker: Tracker) -> Self {
        let text = fs::read_to_string(&path).unwrap_or_default();
        let saved: Saved = toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("{} tidak valid, rak dikosongkan: {error}", path.display());
            Saved::default()
        });
        let found = saved
            .items
            .into_iter()
            .filter_map(|mut item| item.locate(tracker).then_some(item));
        let items: Vec<_> = (0..).zip(found).collect();
        Self {
            path,
            tracker,
            next_id: items.len() as u64,
            items,
            version: 1,
        }
    }

    pub fn items(&self) -> &[(u64, Item)] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Bertambah setiap kali isinya berubah. Tidak pernah nol.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        let found = self.items.iter().find(|(item, _)| *item == id);
        found.map(|(_, item)| item)
    }

    pub fn file(&self, path: PathBuf) -> Item {
        let bookmark = (self.tracker.mark)(&path);
        Item::File { path, bookmark }
    }

    pub fn add(&mut self, new: impl IntoIterator<Item = Item>) {
        for item in new {
            if !self.items.iter().any(|(_, old)| old.is_same(&item)) {
                self.items.push((self.next_id, item));
                self.next_id += 1;
            }
        }
        self.changed();
    }

    pub fn remove(&mut self, ids: &HashSet<u64>) {
        self.items.retain(|(id, _)| !ids.contains(id));
        self.changed();
    }

    /// Filenya diganti namanya lewat rak.
    pub fn rename(&mut self, id: u64, path: PathBuf) {
        let item = self.file(path);
        if let Some((_, old)) = self.items.iter_mut().find(|(old, _)| *old == id) {
            *old = item;
        }
        self.changed();
    }

    /// Mengikuti file yang dipindah, dan membuang yang sudah tidak ada.
    pub fn clean_up(&mut self) {
        let (tracker, before) = (self.tracker, self.items.clone());
        self.items.retain_mut(|(_, item)| item.locate(tracker));
        if self.items != before {
            self.changed();
        }
    }

    fn changed(&mut self) {
        self.version += 1;
        let items = self.items.iter().map(|(_, item)| item.clone()).collect();
        let text = toml::to_string(&Saved { items }).expect("semua item bisa ditulis sebagai TOML");
        let dir = self.path.parent().expect("path file selalu punya folder");
        if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(&self.path, text)) {
            eprintln!("gagal menyimpan {}: {error}", self.path.display());
        }
    }
}

/// Item yang dipilih di rak satu layar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection(HashSet<u64>);

impl Selection {
    /// `add` berarti item lain tetap terpilih, dan item yang sudah terpilih dilepas.
    pub fn select(&mut self, id: u64, add: bool) {
        if add {
            if !self.0.remove(&id) {
                self.0.insert(id);
            }
        } else if !self.0.contains(&id) {
            // Item yang sudah terpilih tetap terpilih bersama yang lain, supaya semuanya bisa dibawa
            // sekaligus.
            self.0 = HashSet::from([id]);
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains(&self, id: u64) -> bool {
        self.0.contains(&id)
    }

    pub fn ids(&self) -> &HashSet<u64> {
        &self.0
    }

    /// Melepas item yang sudah tidak ada di rak.
    pub fn follow(&mut self, store: &Store) {
        self.0.retain(|id| store.get(*id).is_some());
    }

    /// Item yang terpilih, menurut urutannya di rak.
    pub fn items(&self, store: &Store) -> Vec<Item> {
        let items = store.items().iter();
        let chosen = items.filter(|(id, _)| self.contains(*id));
        chosen.map(|(_, item)| item.clone()).collect()
    }

    pub fn paths(&self, store: &Store) -> Vec<PathBuf> {
        let items = self.items(store);
        let paths = items.iter().filter_map(Item::path);
        paths.map(Path::to_path_buf).collect()
    }
}

/// Nama untuk file baru di `dir`, dengan angka bila namanya sudah terpakai.
pub fn free_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let numbered = |number| match number {
        1 => dir.join(format!("{name}.{extension}")),
        _ => dir.join(format!("{name} {number}.{extension}")),
    };
    let mut paths = (1..).map(numbered);
    let free = paths.find(|path| !path.exists());
    free.expect("angkanya tidak pernah habis")
}

/// File hasil olahan, di samping file aslinya.
pub fn beside(path: &Path, extension: &str) -> Option<PathBuf> {
    let name = path.file_stem()?.to_string_lossy();
    Some(free_path(path.parent()?, &name, extension))
}

/// Arsip untuk file-file itu, di folder file pertamanya.
pub fn archive_path(paths: &[PathBuf]) -> Option<PathBuf> {
    match paths {
        [path] => beside(path, "zip"),
        _ => Some(free_path(paths.first()?.parent()?, "Archive", "zip")),
    }
}

/// PDF untuk gambar-gambar itu, di folder gambar pertamanya.
pub fn pdf_path(paths: &[PathBuf]) -> Option<PathBuf> {
    match paths {
        [path] => beside(path, "pdf"),
        _ => Some(free_path(paths.first()?.parent()?, "Images", "pdf")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mengenali file dari isinya, yang cukup untuk folder tes.
    const TRACKER: Tracker = Tracker {
        mark: |path| {
            let dir = path.parent().unwrap().to_str().unwrap().to_string();
            [dir.into_bytes(), vec![0], fs::read(path).unwrap()].concat()
        },
        find: |mark| {
            let split = mark.iter().position(|byte| *byte == 0)?;
            let dir = std::str::from_utf8(&mark[..split]).ok()?;
            let files = fs::read_dir(dir).ok()?.flatten().map(|file| file.path());
            let mut files = files.filter(|path| path.is_file());
            files.find(|path| fs::read(path).is_ok_and(|content| content == mark[split + 1..]))
        },
    };

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn link(url: &str) -> Item {
        Item::Link { url: url.into() }
    }

    fn names(store: &Store) -> Vec<String> {
        store.items().iter().map(|(_, item)| item.name()).collect()
    }

    #[test]
    fn survives_a_round_trip_without_deleted_files() {
        let dir = dir();
        let (kept, deleted) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        fs::write(&kept, "a").unwrap();
        fs::write(&deleted, "b").unwrap();
        let path = dir.path().join("baru").join("shelf.toml");
        let load = || Store::load(path.clone(), TRACKER);
        let mut store = load();
        assert!(store.is_empty());
        let files = [&kept, &deleted].map(|path| store.file(path.clone()));
        store.add(files);
        store.add([
            link("https://example.com/a/"),
            Item::Text {
                text: "satu\ndua".into(),
            },
        ]);
        assert_eq!(load().items(), store.items());
        fs::remove_file(&deleted).unwrap();
        assert_eq!(names(&load()), ["a.txt", "example.com/a", "satu"]);

        fs::write(&path, "bukan toml").unwrap();
        assert!(load().is_empty());
    }

    #[test]
    fn follows_a_renamed_file() {
        let dir = dir();
        let (old, new) = (dir.path().join("lama.txt"), dir.path().join("baru.txt"));
        fs::write(&old, "isi").unwrap();
        let mut store = Store::load(dir.path().join("rak").join("shelf.toml"), TRACKER);
        store.add([store.file(old.clone())]);
        let version = store.version();
        store.clean_up();
        assert_eq!(store.version(), version, "belum ada yang berubah");
        fs::rename(&old, &new).unwrap();
        store.clean_up();
        assert!(store.version() > version);
        assert_eq!(store.get(0).unwrap().path(), Some(&*new));
        fs::remove_file(&new).unwrap();
        store.clean_up();
        assert!(store.is_empty());
    }

    #[test]
    fn the_same_thing_is_kept_once() {
        let dir = dir();
        let mut store = Store::load(dir.path().join("shelf.toml"), TRACKER);
        store.add([link("https://a.id"), link("https://a.id")]);
        store.add([link("https://a.id"), link("https://b.id")]);
        assert_eq!(names(&store), ["a.id", "b.id"]);
        store.remove(&HashSet::from([0]));
        store.add([link("https://a.id")]);
        let ids: Vec<_> = store.items().iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [1, 2], "nomornya tidak dipakai lagi");
    }

    #[test]
    fn names_are_short() {
        assert_eq!(link("https://example.com/a/").name(), "example.com/a");
        let text = Item::Text {
            text: format!("\n  {}\nbaris dua", "x".repeat(100)),
        };
        assert_eq!(text.name(), "x".repeat(MAX_NAME));
        let file = Item::File {
            path: "/tmp/catatan.txt".into(),
            bookmark: Vec::new(),
        };
        assert_eq!(file.name(), "catatan.txt");
    }

    #[test]
    fn copied_addresses_become_links() {
        for (text, is_link) in [
            ("https://example.com/a", true),
            (" http://example.com/a\n", true),
            ("https://example.com lihat ini", false),
            ("example.com", false),
        ] {
            let item = Item::from_text(text).unwrap();
            assert_eq!(matches!(item, Item::Link { .. }), is_link, "{text}");
        }
        assert_eq!(Item::from_text("  \n"), None);
    }

    #[test]
    fn several_items_are_selected_with_a_key() {
        let dir = dir();
        let mut store = Store::load(dir.path().join("shelf.toml"), TRACKER);
        store.add(["https://a.id", "https://b.id", "https://c.id"].map(link));
        let mut selection = Selection::default();
        selection.select(2, false);
        selection.select(0, true);
        let chosen = |selection: &Selection, store: &Store| -> Vec<_> {
            selection.items(store).iter().map(Item::name).collect()
        };
        assert_eq!(chosen(&selection, &store), ["a.id", "c.id"]);
        selection.select(0, false);
        assert_eq!(chosen(&selection, &store).len(), 2, "dibawa sekaligus");
        selection.select(0, true);
        assert_eq!(chosen(&selection, &store), ["c.id"]);
        selection.select(1, false);
        assert_eq!(chosen(&selection, &store), ["b.id"]);
        store.remove(&HashSet::from([1]));
        selection.follow(&store);
        assert_eq!(selection, Selection::default());
    }

    #[test]
    fn new_files_never_replace_old_ones() {
        let dir = dir();
        let note = dir.path().join("catatan.txt");
        let first = archive_path(std::slice::from_ref(&note)).unwrap();
        assert_eq!(first, dir.path().join("catatan.zip"));
        fs::write(&first, "").unwrap();
        let second = archive_path(std::slice::from_ref(&note)).unwrap();
        assert_eq!(second, dir.path().join("catatan 2.zip"));
        let both = [note.clone(), first];
        assert_eq!(archive_path(&both).unwrap(), dir.path().join("Archive.zip"));
        assert_eq!(pdf_path(&both).unwrap(), dir.path().join("Images.pdf"));
        assert_eq!(pdf_path(&[note]).unwrap(), dir.path().join("catatan.pdf"));
        assert_eq!(archive_path(&[]), None);
    }
}
