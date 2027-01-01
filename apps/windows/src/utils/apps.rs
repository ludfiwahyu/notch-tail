//! Mengenali, membuka, dan mengambil ikon aplikasi lain. Aplikasinya disebut dengan ID yang dipakai
//! sesi media Windows, misalnya `Spotify.exe` atau ID aplikasi dari Microsoft Store.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL,
    SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, Owned, PWSTR, Result, w};

use crate::features::music::artwork::{self, Picture};

/// Folder semu Windows yang berisi semua aplikasi terpasang, menurut ID-nya.
const APPS: &str = r"shell:AppsFolder\";

/// Membuka file, folder, atau alamat itu dengan aplikasi bawaannya.
pub fn visit(address: &HSTRING) {
    // SAFETY: alamatnya ada sampai fungsinya selesai.
    unsafe { ShellExecuteW(None, w!("open"), address, None, None, SW_SHOWNORMAL) };
}

/// Jendela itu milik aplikasi dengan ID `app`, yaitu `Playback::app`.
pub fn belongs_to(window: HWND, app: &str) -> bool {
    app_id(window).is_some_and(|id| id == app)
        || path(window).is_some_and(|path| names(app, program(&path)))
}

/// ID aplikasi di Windows biasanya memuat nama programnya, misalnya `Spotify.exe` atau `MSEdge`.
pub fn names(app: &str, program: &str) -> bool {
    !program.is_empty() && app.to_lowercase().contains(&program.to_lowercase())
}

/// Nama program tanpa `.exe`.
pub fn program(path: &Path) -> &str {
    path.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("")
}

/// ID yang dipasang aplikasi itu sendiri di jendelanya.
fn app_id(window: HWND) -> Option<String> {
    // SAFETY: jendela yang sudah tidak ada hanya membuat fungsinya gagal.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        Some(value.to_string()).filter(|id| !id.is_empty())
    }
}

/// Program pemilik jendela itu.
pub fn path(window: HWND) -> Option<PathBuf> {
    let mut process = 0;
    // SAFETY: `process` hidup selama ditulis.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    path_of(process)
}

/// Program yang sedang berjalan dengan nomor proses itu.
pub fn path_of(process: u32) -> Option<PathBuf> {
    let mut path = [0; 512];
    let mut length = path.len() as u32;
    // SAFETY: panjang `path` ikut dikirim, dan handle prosesnya dilepas oleh Owned.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let process = Owned::new(process);
        let path = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, path, &mut length).ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]).into())
}

/// Ada program bernama `name`, misalnya `Spotify.exe`, yang sedang berjalan.
pub fn is_running(name: &str) -> bool {
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `dwSize` terisi, dan daftarnya dilepas oleh Owned.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let list = Owned::new(list);
        let mut next = Process32FirstW(*list, &mut entry);
        while next.is_ok() {
            let unit = entry.szExeFile.iter().position(|unit| *unit == 0);
            let file = &entry.szExeFile[..unit.unwrap_or(entry.szExeFile.len())];
            if String::from_utf16_lossy(file).eq_ignore_ascii_case(name) {
                return true;
            }
            next = Process32NextW(*list, &mut entry);
        }
    }
    false
}

/// Semua jendela utama yang terbuka, mulai dari yang paling depan.
pub fn windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, windows: LPARAM) -> BOOL {
        // SAFETY: `windows` adalah alamat daftar di bawah, yang hidup selama fungsi ini dipanggil.
        let windows = unsafe { &mut *(windows.0 as *mut Vec<HWND>) };
        if is_main(window) {
            windows.push(window);
        }
        BOOL::from(true)
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: `add` hanya dipanggil selama fungsi ini berjalan.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut windows as isize)) };
    windows
}

/// Jendela utama aplikasi itu, yang paling depan bila ada beberapa.
fn window_of(app: &str) -> Option<HWND> {
    let mut windows = windows().into_iter();
    windows.find(|window| belongs_to(*window, app))
}

/// Judul jendela itu.
pub fn title(window: HWND) -> String {
    let mut title = [0; 512];
    // SAFETY: panjang `title` ikut dikirim. Judul jendela aplikasi lain disimpan Windows, jadi tidak
    // perlu menunggu aplikasinya.
    let length = unsafe { GetWindowTextW(window, &mut title) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

/// Jendela yang punya tombol di taskbar.
fn is_main(window: HWND) -> bool {
    // SAFETY: jendela yang sudah tidak ada hanya membuat fungsinya gagal.
    unsafe {
        IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

/// Menampilkan jendela aplikasinya, atau membuka aplikasinya bila jendelanya tertutup.
pub fn open(app: &str) {
    if app.is_empty() {
        return;
    }
    let address = HSTRING::from(format!("{APPS}{app}"));
    // SAFETY: jendela yang sudah tidak ada hanya membuat fungsinya gagal, dan alamatnya ada sampai
    // fungsinya selesai.
    unsafe {
        if let Some(window) = window_of(app) {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        } else {
            ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL);
        }
    }
}

/// Ikon aplikasinya, dengan sisi `side` piksel.
pub fn icon(app: &str, side: i32) -> Option<Picture> {
    if app.is_empty() {
        return None;
    }
    // Aplikasi yang dipasang tanpa ID dikenali dari program pemilik jendelanya.
    let icon = |address: HSTRING| image(&address, side, SIIGBF_ICONONLY).ok();
    icon(HSTRING::from(format!("{APPS}{app}"))).or_else(|| {
        let path = path(window_of(app)?)?;
        icon(HSTRING::from(&*path))
    })
}

/// Gambar isi sebuah file, atau ikonnya bila isinya tidak bisa digambar. Sisi terpanjangnya paling
/// banyak `side` piksel.
pub fn thumbnail(path: &HSTRING, side: i32) -> Option<Picture> {
    image(path, side, SIIGBF_RESIZETOFIT).ok()
}

fn image(address: &HSTRING, side: i32, flags: SIIGBF) -> Result<Picture> {
    use windows::Win32::Foundation::SIZE;

    // SAFETY: gambarnya dilepas setelah disalin.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(address, None)?;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, flags)?;
        let picture = artwork::from_bitmap(bitmap);
        let _ = DeleteObject(bitmap.into());
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::init_mta;

    #[test]
    fn a_player_is_recognised_by_its_program() {
        for (app, program) in [
            ("Spotify.exe", "Spotify"),
            ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"),
            ("MSEdge", "msedge"),
            ("Chrome", "chrome"),
        ] {
            assert!(names(app, program), "{app}");
        }
        assert!(!names("Spotify.exe", "chrome"));
        assert!(!names("Spotify.exe", ""));
        assert_eq!(program(Path::new(r"C:\Musik\Spotify.exe")), "Spotify");
    }

    #[test]
    fn running_programs_are_found_by_name() {
        let path = path_of(std::process::id()).expect("program tes ini");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(is_running(name) && is_running(&name.to_uppercase()));
        assert!(!is_running("tidak-ada-program-ini.exe"));
    }

    #[test]
    fn programs_have_icons() {
        init_mta().unwrap();
        let explorer = HSTRING::from(r"C:\Windows\explorer.exe");
        let picture = image(&explorer, 60, SIIGBF_ICONONLY).expect("ikon Explorer");
        assert_eq!((picture.width, picture.height), (60, 60));
        let clear = picture.pixels.as_chunks::<4>().0;
        assert!(
            clear.iter().any(|pixel| pixel[3] == 0),
            "tepinya tembus pandang"
        );
        assert!(clear.iter().any(|pixel| pixel[3] == 255));
        assert!(icon("", 60).is_none());
        assert!(icon("tidak-ada-aplikasi-ini", 60).is_none());
    }
}
