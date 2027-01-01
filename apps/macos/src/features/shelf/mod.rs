//! Isi rak file: file, tautan, dan teks yang dititipkan ke notch.

pub mod conversion;
pub mod images;
pub mod quick_look;
pub mod view;

use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;

use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSString, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};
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

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    items: Vec<Item>,
}

/// Item yang filenya sudah tidak ada dilewati.
pub fn load(path: &Path) -> Vec<Item> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let saved: Saved = toml::from_str(&text).unwrap_or_else(|error| {
        eprintln!("{} tidak valid, rak dikosongkan: {error}", path.display());
        Saved::default()
    });
    saved
        .items
        .into_iter()
        .filter_map(|mut item| item.locate().then_some(item))
        .collect()
}

pub fn save(path: &Path, items: Vec<Item>) {
    let text = toml::to_string(&Saved { items }).expect("semua item bisa ditulis sebagai TOML");
    let dir = path.parent().expect("path file selalu punya folder");
    if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(path, text)) {
        eprintln!("gagal menyimpan {}: {error}", path.display());
    }
}

impl Item {
    pub fn file(path: PathBuf) -> Self {
        let bookmark = file_url(&path)
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::empty(),
                None,
                None,
            );
        Self::File {
            path,
            // Tanpa bookmark file tetap bisa dipakai selama tidak dipindah.
            bookmark: bookmark.map_or(Vec::new(), |data| data.to_vec()),
        }
    }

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

    /// Mengikuti file yang dipindah. `false` bila filenya sudah tidak ada.
    pub fn locate(&mut self) -> bool {
        let Self::File { path, bookmark } = self else {
            return true;
        };
        if path.exists() {
            return true;
        }
        if bookmark.is_empty() {
            return false;
        }
        // SAFETY: pointer kosong berarti tidak perlu tahu apakah bookmark-nya usang.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &NSData::with_bytes(bookmark),
                NSURLBookmarkResolutionOptions::WithoutUI
                    | NSURLBookmarkResolutionOptions::WithoutMounting,
                None,
                ptr::null_mut(),
            )
        };
        let found = url.ok().and_then(|url| url.path());
        let Some(found) = found.map(|found| PathBuf::from(found.to_string())) else {
            return false;
        };
        // Bookmark bisa menunjuk ke Trash.
        if !found.exists() || found.components().any(|part| part.as_os_str() == ".Trash") {
            return false;
        }
        *path = found;
        true
    }

    /// Isi yang sama tidak dititipkan dua kali.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self.path(), other.path()) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self == other,
            _ => false,
        }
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

pub fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("notch-tail-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn survives_a_round_trip_without_deleted_files() {
        let dir = dir("shelf");
        let (kept, deleted) = (dir.join("a.txt"), dir.join("b.txt"));
        fs::write(&kept, "a").unwrap();
        fs::write(&deleted, "b").unwrap();
        let link = Item::Link {
            url: "https://example.com/a/".into(),
        };
        let text = Item::Text {
            text: "satu\ndua".into(),
        };
        let items = vec![
            Item::file(kept.clone()),
            Item::file(deleted.clone()),
            link,
            text,
        ];
        let path = dir.join("shelf.toml");
        assert!(load(&path).is_empty());
        save(&path, items.clone());
        assert_eq!(load(&path), items);
        fs::remove_file(&deleted).unwrap();
        let left = load(&path);
        assert_eq!(left.len(), 3);
        assert!(left.iter().all(|item| item.path() != Some(&*deleted)));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn follows_a_renamed_file() {
        let dir = dir("shelf-rename");
        let (old, new) = (dir.join("lama.txt"), dir.join("baru.txt"));
        fs::write(&old, "isi").unwrap();
        let mut item = Item::file(old.clone());
        fs::rename(&old, &new).unwrap();
        assert!(item.locate());
        assert_eq!(item.path().unwrap().canonicalize().unwrap(), new);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_are_short() {
        let name = |item: Item| item.name();
        let link = Item::Link {
            url: "https://example.com/a/".into(),
        };
        assert_eq!(name(link), "example.com/a");
        let text = Item::Text {
            text: format!("\n  {}\nbaris dua", "x".repeat(100)),
        };
        assert_eq!(name(text), "x".repeat(MAX_NAME));
        assert_eq!(name(Item::file("/tmp/catatan.txt".into())), "catatan.txt");
    }
}
