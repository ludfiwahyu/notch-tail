//! Aksi untuk isi rak yang dijalankan Windows: buka, tampilkan di File Explorer, dan salin.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Ole::{OleFlushClipboard, OleSetClipboard};
use windows::Win32::System::Time::FileTimeToSystemTime;
use windows::Win32::UI::Shell::{
    ILFindLastID, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_FILE_IS_URI, OAIF_URL_PROTOCOL,
    OPEN_AS_INFO_FLAGS, OPENASINFO, SHOpenFolderAndSelectItems, SHOpenWithDialog,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows::core::{HSTRING, PCWSTR, Result, init_sta};

use super::data::{self, Address};
use super::menu::{Action, Chosen, Platform};
use super::{Item, images};
use crate::utils::apps;

/// Windows tidak punya Quick Look, dan hanya bisa menghapus latar gambar di laptop dengan prosesor
/// AI.
pub const PLATFORM: Platform = Platform {
    missing: &[Action::Preview, Action::RemoveBackground],
    explorer: true,
};

pub fn chosen(items: &[Item]) -> Chosen {
    let paths: Vec<_> = items.iter().filter_map(Item::path).collect();
    Chosen {
        items: items.len(),
        files: paths.len(),
        images: paths.iter().filter(|path| images::is_image(path)).count(),
        // Jendela "Buka dengan" milik Windows hanya menerima satu file atau tautan.
        opens: match items {
            [Item::File { path, .. }] => !path.is_dir(),
            [Item::Link { .. }] => true,
            _ => false,
        },
    }
}

/// Membuka file atau tautan dengan aplikasi bawaannya. Teks tidak bisa dibuka.
pub fn open(item: &Item) {
    match item {
        Item::File { path, .. } => apps::visit(&HSTRING::from(&**path)),
        Item::Link { url } => apps::visit(&HSTRING::from(url)),
        Item::Text { .. } => {}
    }
}

/// Memilih aplikasi untuk membuka item itu. `window` adalah jendela aplikasi ini yang baru saja
/// diklik, supaya jendela pilihannya muncul paling depan.
pub fn open_with(window: HWND, item: &Item) -> Result<()> {
    let usual = OPEN_AS_INFO_FLAGS(OAIF_ALLOW_REGISTRATION.0 | OAIF_EXEC.0);
    let link = OPEN_AS_INFO_FLAGS(usual.0 | OAIF_URL_PROTOCOL.0 | OAIF_FILE_IS_URI.0);
    let (address, flags) = match item {
        Item::File { path, .. } => (HSTRING::from(&**path), usual),
        Item::Link { url } => (HSTRING::from(url), link),
        Item::Text { .. } => return Ok(()),
    };
    let wanted = OPENASINFO {
        pcszFile: PCWSTR(address.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: flags,
    };
    // SAFETY: alamatnya hidup selama jendelanya terbuka.
    unsafe {
        let _ = SetForegroundWindow(window);
        SHOpenWithDialog(None, &wanted)
    }
}

/// Membuka folder setiap file, dengan filenya terpilih di sana. Menunggu File Explorer, jadi
/// dijalankan di thread lain.
pub fn reveal(paths: Vec<PathBuf>) {
    thread::spawn(move || {
        let Ok(_apartment) = init_sta() else {
            return;
        };
        for (folder, paths) in by_folder(&paths) {
            if let Err(error) = show(folder, &paths) {
                eprintln!("{} gagal ditampilkan: {error}", folder.display());
            }
        }
    });
}

fn by_folder(paths: &[PathBuf]) -> BTreeMap<&Path, Vec<&Path>> {
    let mut folders: BTreeMap<&Path, Vec<&Path>> = BTreeMap::new();
    for path in paths {
        // Drive tidak berada di folder mana pun, jadi isinya sendiri yang dibuka.
        let folder = path.parent().unwrap_or(path);
        folders.entry(folder).or_default().push(path);
    }
    folders
}

fn show(folder: &Path, paths: &[&Path]) -> Result<()> {
    let folder = Address::of(folder)?;
    let addresses = paths.iter().filter_map(|path| Address::of(path).ok());
    let addresses: Vec<_> = addresses.collect();
    // SAFETY: semua alamatnya hidup selama fungsinya berjalan. Yang dipilih ditulis menurut
    // foldernya, yaitu bagian terakhir dari alamat lengkapnya.
    unsafe {
        let names: Vec<_> = addresses
            .iter()
            .map(|address| ILFindLastID(address.0).cast_const())
            .collect();
        SHOpenFolderAndSelectItems(folder.0, Some(&names), 0)
    }
}

/// Menyalin isinya, yang bisa ditempel di aplikasi lain atau di File Explorer.
pub fn copy(items: &[Item]) -> Result<()> {
    let data = data::write(items)?;
    // SAFETY: dipanggil di thread yang memakai OLE. Salinannya tetap ada setelah aplikasi ini
    // ditutup.
    unsafe {
        OleSetClipboard(&data)?;
        OleFlushClipboard()
    }
}

/// Alamat file, satu di setiap baris.
pub fn copy_paths(paths: &[PathBuf]) -> Result<()> {
    let paths: Vec<_> = paths.iter().map(|path| path.to_string_lossy()).collect();
    copy(&[Item::Text {
        text: paths.join("\r\n"),
    }])
}

/// Waktu itu menurut zona waktu komputer ini.
pub fn clock(time: SystemTime) -> Option<[u16; 6]> {
    /// Detik dari awal tahun 1601 sampai awal tahun 1970.
    const EPOCH: u64 = 11_644_473_600;
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    // Satuannya 100 nanodetik.
    let ticks = (since.as_secs() + EPOCH) * 10_000_000;
    let universal = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut local, mut parts) = (FILETIME::default(), SYSTEMTIME::default());
    // SAFETY: semuanya hidup selama fungsinya berjalan.
    unsafe {
        FileTimeToLocalFileTime(&universal, &mut local).ok()?;
        FileTimeToSystemTime(&local, &mut parts).ok()?;
    }
    Some([
        parts.wYear,
        parts.wMonth,
        parts.wDay,
        parts.wHour,
        parts.wMinute,
        parts.wSecond,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;
    use windows::core::init_mta;

    #[test]
    fn the_menu_follows_what_is_selected() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| data::file(dir.path().join(name));
        fs::write(dir.path().join("foto.png"), "").unwrap();
        fs::create_dir(dir.path().join("folder.png")).unwrap();
        let link = Item::Link {
            url: "https://example.com".into(),
        };
        let text = Item::Text { text: "isi".into() };
        let about = |items: &[Item]| {
            let chosen = chosen(items);
            (chosen.items, chosen.files, chosen.images, chosen.opens)
        };
        assert_eq!(about(&[file("foto.png")]), (1, 1, 1, true));
        assert_eq!(about(std::slice::from_ref(&link)), (1, 0, 0, true));
        assert_eq!(about(std::slice::from_ref(&text)), (1, 0, 0, false));
        let all = [file("foto.png"), file("a.txt"), link, text];
        assert_eq!(about(&all), (4, 2, 1, false));
    }

    #[test]
    fn files_are_shown_per_folder() {
        let paths = [r"C:\a\1.txt", r"C:\b\2.txt", r"C:\a\3.txt", r"D:\"].map(PathBuf::from);
        let folders = by_folder(&paths);
        assert_eq!(folders.len(), 3);
        assert_eq!(folders[Path::new(r"C:\a")].len(), 2);
        assert!(folders.contains_key(Path::new(r"D:\")));
    }

    #[test]
    fn times_are_local() {
        // 2 Januari 2027, 12:30:08 UTC. Zona waktunya paling jauh 14 jam dari itu.
        let time = UNIX_EPOCH + Duration::from_secs(1_798_893_008);
        let [year, month, day, _, _, second] = clock(time).unwrap();
        assert_eq!((year, month, second), (2027, 1, 8));
        assert!((1..=3).contains(&day));
    }
}
