//! Menulis arsip ZIP.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::archive_path;

/// Tahun, bulan, tanggal, jam, menit, dan detik menurut zona waktu komputer ini, seperti yang
/// disimpan di ZIP.
pub type Clock = fn(SystemTime) -> Option<[u16; 6]>;

/// File sebesar ini membutuhkan ZIP64. Batasnya 4 GiB, tetapi hasil kompresnya bisa sedikit lebih
/// besar daripada isinya.
const LARGE: u64 = 4_000_000_000;

/// Satu baris di arsip.
struct Entry {
    path: PathBuf,
    /// Namanya di arsip, dengan `/` di antara foldernya.
    name: String,
    is_dir: bool,
}

/// Arsip di folder file pertamanya. Lambat untuk file besar, jadi jangan dipanggil di main thread.
pub fn compress(paths: &[PathBuf], clock: Clock) -> io::Result<PathBuf> {
    // Didaftar sebelum arsipnya ada, karena arsipnya bisa berada di salah satu folder itu.
    let entries = list(paths)?;
    let archive = archive_path(paths).ok_or(io::ErrorKind::InvalidInput)?;
    write(&archive, &entries, clock).inspect_err(|_| {
        // Arsip yang tidak selesai tidak bisa dibuka.
        let _ = fs::remove_file(&archive);
    })?;
    Ok(archive)
}

fn list(paths: &[PathBuf]) -> io::Result<Vec<Entry>> {
    let (mut entries, mut names) = (Vec::new(), HashSet::new());
    for path in paths {
        let name = free_name(path, &names);
        // Windows dan macOS menganggap huruf besar dan kecil sama.
        names.insert(name.to_lowercase());
        add(&mut entries, path.clone(), name)?;
    }
    Ok(entries)
}

/// Nama file itu, dengan angka bila file lain dari folder yang berbeda sudah memakainya.
fn free_name(path: &Path, used: &HashSet<String>) -> String {
    let text = |part: Option<&std::ffi::OsStr>| {
        part.map_or_else(String::new, |part| part.to_string_lossy().into_owned())
    };
    let (stem, extension) = (text(path.file_stem()), text(path.extension()));
    let dot = if extension.is_empty() { "" } else { "." };
    let numbered = |number| match number {
        1 => text(path.file_name()),
        _ => format!("{stem} {number}{dot}{extension}"),
    };
    let mut names = (1..).map(numbered);
    let free = names.find(|name| !used.contains(&name.to_lowercase()));
    free.expect("angkanya tidak pernah habis")
}

fn add(entries: &mut Vec<Entry>, path: PathBuf, name: String) -> io::Result<()> {
    let is_dir = path.is_dir();
    let children = if is_dir {
        fs::read_dir(&path)?.collect::<io::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    entries.push(Entry {
        path,
        name: name.clone(),
        is_dir,
    });
    for child in children {
        let path = child.path();
        // Folder yang hanya menunjuk ke folder lain bisa berputar kembali ke sini.
        if child.file_type()?.is_symlink() && path.is_dir() {
            continue;
        }
        let name = format!("{name}/{}", child.file_name().to_string_lossy());
        add(entries, path, name)?;
    }
    Ok(())
}

fn write(archive: &Path, entries: &[Entry], clock: Clock) -> io::Result<()> {
    let mut writer = ZipWriter::new(BufWriter::new(File::create_new(archive)?));
    for entry in entries {
        let about = fs::metadata(&entry.path)?;
        let mut options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(about.len() >= LARGE);
        if let Some(modified) = about.modified().ok().and_then(clock).and_then(date) {
            options = options.last_modified_time(modified);
        }
        if entry.is_dir {
            writer.add_directory(&*entry.name, options)?;
        } else {
            writer.start_file(&*entry.name, options)?;
            io::copy(&mut File::open(&entry.path)?, &mut writer)?;
        }
    }
    writer.finish()?.into_inner()?.sync_all()
}

/// `None` untuk waktu yang tidak muat di ZIP, misalnya sebelum tahun 1980.
fn date([year, rest @ ..]: [u16; 6]) -> Option<DateTime> {
    let [month, day, hour, minute, second] = rest.map(|part| part as u8);
    DateTime::from_date_and_time(year, month, day, hour, minute, second).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use zip::ZipArchive;

    const NOON: Clock = |_| Some([2027, 1, 2, 12, 30, 8]);

    fn open(path: &Path) -> ZipArchive<File> {
        ZipArchive::new(File::open(path).unwrap()).unwrap()
    }

    fn names(path: &Path) -> Vec<String> {
        let archive = open(path);
        let names = archive.file_names().map(|name| name.unwrap().into_owned());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    #[test]
    fn folders_keep_their_content() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, note) = (dir.path().join("今天"), dir.path().join("catatan.txt"));
        fs::create_dir_all(folder.join("dalam").join("kosong")).unwrap();
        let long = "isi yang berulang ".repeat(1000);
        fs::write(folder.join("dalam").join("a.txt"), &long).unwrap();
        fs::write(&note, "").unwrap();
        let path = compress(&[folder, note], NOON).unwrap();
        assert_eq!(path, dir.path().join("Archive.zip"));
        assert_eq!(
            names(&path),
            [
                "catatan.txt",
                "今天/",
                "今天/dalam/",
                "今天/dalam/a.txt",
                "今天/dalam/kosong/"
            ]
        );
        let mut archive = open(&path);
        let mut file = archive.by_name("今天/dalam/a.txt").unwrap();
        let time = file.last_modified().unwrap();
        assert_eq!((time.year(), time.hour(), time.second()), (2027, 12, 8));
        assert!(file.compressed_size() < file.size() / 10);
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, long);
    }

    #[test]
    fn files_with_the_same_name_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["a", "b", "c"].map(|folder| {
            let folder = dir.path().join(folder);
            fs::create_dir(&folder).unwrap();
            let name = if folder.ends_with("c") {
                "FOTO.jpg"
            } else {
                "foto.jpg"
            };
            fs::write(folder.join(name), name).unwrap();
            folder.join(name)
        });
        let path = compress(&paths, NOON).unwrap();
        assert_eq!(names(&path), ["FOTO 3.jpg", "foto 2.jpg", "foto.jpg"]);
    }

    /// Arsipnya dibuat di folder file pertama, yang juga ikut dikompres.
    #[test]
    fn an_archive_does_not_contain_itself() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let note = folder.join("a.txt");
        fs::write(&note, "isi").unwrap();
        let path = compress(&[note, folder.clone()], NOON).unwrap();
        assert_eq!(path, folder.join("Archive.zip"));
        assert_eq!(names(&path), ["a.txt", "folder/", "folder/a.txt"]);
    }

    #[test]
    fn nothing_is_left_when_a_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(compress(&[dir.path().join("hilang.txt")], NOON).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(compress(&[], NOON).is_err());
    }

    #[test]
    fn old_files_have_no_time() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("a.txt");
        fs::write(&note, "isi").unwrap();
        for clock in [
            (|_| None) as Clock,
            |_| Some([1970, 1, 1, 0, 0, 0]),
            |_| Some([2027, 13, 1, 0, 0, 0]),
        ] {
            let path = compress(std::slice::from_ref(&note), clock).unwrap();
            assert_eq!(names(&path), ["a.txt"]);
        }
    }
}
