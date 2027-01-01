//! Rak file: file, tautan, dan teks yang dititipkan ke notch.

pub mod conversion;
pub mod images;
pub mod quick_look;
pub mod view;

use std::path::{Path, PathBuf};
use std::ptr;

use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSString, NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions,
};

pub use notch_tail_core::features::shelf::*;

/// Mengikuti file lewat bookmark milik macOS.
pub const TRACKER: Tracker = Tracker { mark, find };

fn mark(path: &Path) -> Vec<u8> {
    let bookmark = file_url(path)
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::empty(),
            None,
            None,
        );
    bookmark.map_or(Vec::new(), |data| data.to_vec())
}

fn find(bookmark: &[u8]) -> Option<PathBuf> {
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
    let found = PathBuf::from(url.ok()?.path()?.to_string());
    // Bookmark bisa menunjuk ke Trash.
    let is_deleted = found.components().any(|part| part.as_os_str() == ".Trash");
    (!is_deleted).then_some(found)
}

pub fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn follows_a_renamed_file() {
        let name = format!("notch-tail-shelf-rename-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let (old, new) = (dir.join("lama.txt"), dir.join("baru.txt"));
        fs::write(&old, "isi").unwrap();
        let bookmark = mark(&old);
        fs::rename(&old, &new).unwrap();
        assert_eq!(find(&bookmark).unwrap().canonicalize().unwrap(), new);
        fs::remove_dir_all(&dir).unwrap();
    }
}
