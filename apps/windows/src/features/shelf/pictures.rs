//! Gambar isi setiap file di rak, seperti di File Explorer. Dibuat di thread lain, karena bisa lama.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use windows::core::{HSTRING, init_sta};

use crate::features::music::artwork::Picture;
use crate::utils::apps;

pub struct Pictures {
    /// `None` selama masih dibuat, atau bila tidak bisa dibuat.
    known: RefCell<HashMap<PathBuf, Option<Rc<Picture>>>>,
    /// File yang diminta, dan sisi gambarnya dalam piksel.
    wanted: Sender<(PathBuf, i32)>,
    drawn: Receiver<(PathBuf, Picture)>,
}

impl Pictures {
    pub fn start() -> Self {
        let (wanted, requests) = mpsc::channel::<(PathBuf, i32)>();
        let (done, drawn) = mpsc::channel();
        thread::spawn(move || {
            let Ok(_apartment) = init_sta() else {
                return;
            };
            for (path, side) in requests {
                let picture = apps::thumbnail(&HSTRING::from(&*path), side);
                // Penerimanya hanya berhenti bersama aplikasi ini.
                let _ = picture.map(|picture| done.send((path, picture)));
            }
        });
        Self {
            known: RefCell::default(),
            wanted,
            drawn,
        }
    }

    /// Gambar isi file bila sudah jadi. Bila belum, mulai dibuat dengan sisi `side` piksel.
    pub fn get(&self, path: &Path, side: i32) -> Option<Rc<Picture>> {
        let mut known = self.known.borrow_mut();
        let ready = self.drawn.try_iter();
        known.extend(ready.map(|(path, picture)| (path, Some(Rc::new(picture)))));
        if let Some(picture) = known.get(path) {
            return picture.clone();
        }
        known.insert(path.to_path_buf(), None);
        // Gagal hanya bila thread-nya tidak bisa dimulai, dan ikon penggantinya tetap tampil.
        let _ = self.wanted.send((path.to_path_buf(), side));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::pictures::bmp;
    use std::fs;
    use std::time::{Duration, Instant};

    fn wait_for(pictures: &Pictures, path: &Path) -> Rc<Picture> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(picture) = pictures.get(path, 56) {
                return picture;
            }
            assert!(Instant::now() < deadline, "gambarnya tidak pernah jadi");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_picture_shows_its_content_and_other_files_their_icon() {
        let dir = tempfile::tempdir().unwrap();
        let (photo, note) = (dir.path().join("foto.bmp"), dir.path().join("今天.txt"));
        fs::write(&photo, bmp(&[[20, 40, 220, 255]; 64 * 32], 64)).unwrap();
        fs::write(&note, "isi").unwrap();
        let pictures = Pictures::start();
        let photo = wait_for(&pictures, &photo);
        assert!(photo.width > photo.height, "bentuknya dipertahankan");
        let middle = (photo.height / 2 * photo.width + photo.width / 2) as usize * 4;
        let [blue, _, red, alpha] = photo.pixels[middle..middle + 4] else {
            unreachable!()
        };
        assert!(red > 180 && blue < 80 && alpha == 255, "merah");
        let note = wait_for(&pictures, &note);
        assert!(
            note.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] == 255)
        );
    }
}
