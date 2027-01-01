//! Rak file: file, tautan, dan teks yang dititipkan ke notch.

pub mod actions;
pub mod data;
pub mod drag;
pub mod drop;
pub mod images;
pub mod pictures;
pub mod share;
pub mod view;
pub mod works;

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

pub use notch_tail_core::features::shelf::*;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;
use windows::core::{HSTRING, Owned, Result};

use pictures::Pictures;
use works::Works;

/// Mengikuti file lewat nomornya di drive yang sama.
pub const TRACKER: Tracker = Tracker { mark, find };
/// Panjang nomor drive dan nomor file di awal tanda pengenalnya. Sisanya alamat drive-nya.
const MARK: usize = size_of::<FILE_ID_INFO>();
/// Panjang alamat file paling panjang di Windows.
const LONGEST_PATH: usize = 32_768;

/// Isi rak, dipakai bersama oleh notch di semua layar.
pub struct Shelf {
    pub store: RefCell<Store>,
    pub pictures: Pictures,
    /// Yang sedang dibawa dari rak ke aplikasi lain.
    pub carried: RefCell<Vec<Item>>,
    /// Aksi yang berjalan di thread lain.
    pub works: Works,
}

impl Shelf {
    pub fn load(path: PathBuf) -> Self {
        Self {
            store: RefCell::new(Store::load(path, TRACKER)),
            pictures: Pictures::start(),
            carried: RefCell::default(),
            works: Works::new(),
        }
    }
}

fn mark(path: &Path) -> Vec<u8> {
    let (Ok(file), Ok(drive)) = (open(path), drive(path)) else {
        return Vec::new();
    };
    // Drive lewat jaringan tidak punya nomor file.
    number(&file).map_or(Vec::new(), |number| {
        [&number[..], drive.as_bytes()].concat()
    })
}

fn find(mark: &[u8]) -> Option<PathBuf> {
    let (number, drive) = mark.split_at_checked(MARK)?;
    let number: [u8; MARK] = number.try_into().ok()?;
    let drive = open(Path::new(std::str::from_utf8(drive).ok()?)).ok()?;
    // SAFETY: FILE_ID_INFO hanya berisi angka, jadi setiap nilai byte-nya sah.
    let id: FILE_ID_INFO = unsafe { std::mem::transmute(number) };
    let wanted = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 {
            ExtendedFileId: id.FileId,
        },
    };
    // SAFETY: filenya ditutup oleh Owned, dan panjang `path` ikut dikirim.
    let found = unsafe {
        let file = OpenFileById(
            HANDLE(drive.as_raw_handle()),
            &wanted,
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            FILE_FLAG_BACKUP_SEMANTICS,
        );
        let file = Owned::new(file.ok()?);
        let mut path = vec![0; LONGEST_PATH];
        let length = GetFinalPathNameByHandleW(*file, &mut path, FILE_NAME_NORMALIZED) as usize;
        String::from_utf16(path.get(..length)?).ok()?
    };
    let found = PathBuf::from(found.strip_prefix(r"\\?\").unwrap_or(&found));
    // Drive lain bisa memakai huruf yang sama, dan filenya bisa berada di Recycle Bin.
    let is_same = open(&found).is_ok_and(|file| self::number(&file) == Some(number));
    let is_deleted = found
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"));
    (is_same && !is_deleted).then_some(found)
}

/// Membuka file atau folder tanpa membaca isinya.
fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)
}

/// Nomor drive dan nomor filenya.
fn number(file: &File) -> Option<[u8; MARK]> {
    let mut number = [0; MARK];
    // SAFETY: panjang `number` ikut dikirim.
    let read = unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileIdInfo,
            number.as_mut_ptr().cast(),
            MARK as u32,
        )
    };
    read.ok().map(|()| number)
}

/// Alamat drive tempat file itu berada, misalnya `D:\`.
fn drive(path: &Path) -> Result<String> {
    let mut drive = vec![0; LONGEST_PATH];
    // SAFETY: panjang `drive` ikut dikirim.
    unsafe { GetVolumePathNameW(&HSTRING::from(path), &mut drive)? };
    let end = drive.iter().position(|unit| *unit == 0);
    let drive = std::ffi::OsString::from_wide(&drive[..end.unwrap_or(0)]);
    Ok(drive.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn follows_a_renamed_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let (old, new) = (dir.path().join("lama.txt"), folder.join("今天.txt"));
        fs::write(&old, "isi").unwrap();
        for (old, new) in [(old, new), (folder, dir.path().join("lain"))] {
            let mark = mark(&old);
            assert!(mark.len() > MARK);
            fs::rename(&old, &new).unwrap();
            let found = find(&mark).expect("filenya masih ada");
            assert_eq!(found.canonicalize().unwrap(), new.canonicalize().unwrap());
        }
    }

    #[test]
    fn deleted_files_are_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("catatan.txt");
        fs::write(&path, "isi").unwrap();
        let mark = mark(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(find(&mark), None);
        assert_eq!(find(b"bukan tanda pengenal"), None);
        assert!(super::mark(&path).is_empty());
    }
}
