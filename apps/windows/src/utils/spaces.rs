//! Mengenali aplikasi yang sedang memenuhi seluruh layar.

use std::path::Path;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed, WS_CAPTION,
};
use windows::core::{Owned, PWSTR};

/// Jendela desktop, yang ukurannya juga seluas layar.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// Jendela yang sedang aktif, bila memenuhi seluruh `screen`.
pub fn fullscreen(screen: RECT, own: HWND) -> Option<HWND> {
    let mut frame = RECT::default();
    // SAFETY: handle yang sudah tidak berlaku hanya membuat fungsinya gagal.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || window == own || !IsWindowVisible(window).as_bool() {
            return None;
        }
        if GetWindowRect(window, &mut frame).is_err() || !covers(frame, screen) {
            return None;
        }
        // Dengan taskbar yang tersembunyi, jendela yang dimaksimalkan juga seluas layar.
        let captioned = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        if captioned && IsZoomed(window).as_bool() {
            return None;
        }
        (!DESKTOP.contains(&class(window).as_str())).then_some(window)
    }
}

/// Jendela itu milik aplikasi dengan ID `app`, yaitu `Playback::app`.
pub fn belongs_to(window: HWND, app: &str) -> bool {
    app_id(window).is_some_and(|id| id == app)
        || program(window).is_some_and(|name| names(app, &name))
}

/// ID aplikasi di Windows biasanya memuat nama programnya, misalnya `Spotify.exe` atau `MSEdge`.
fn names(app: &str, program: &str) -> bool {
    !program.is_empty() && app.to_lowercase().contains(&program.to_lowercase())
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

/// Nama program pemilik jendela itu, tanpa `.exe`.
fn program(window: HWND) -> Option<String> {
    let (mut process, mut path) = (0, [0; 512]);
    let mut length = path.len() as u32;
    // SAFETY: panjang `path` ikut dikirim, dan handle prosesnya dilepas oleh Owned.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let process = Owned::new(process);
        let path = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, path, &mut length).ok()?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Some(Path::new(&path).file_stem()?.to_str()?.to_string())
}

fn covers(frame: RECT, screen: RECT) -> bool {
    frame.left <= screen.left
        && frame.top <= screen.top
        && frame.right >= screen.right
        && frame.bottom >= screen.bottom
}

fn class(window: HWND) -> String {
    let mut name = [0; 64];
    // SAFETY: panjang `name` ikut dikirim ke fungsinya.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn only_a_window_over_the_whole_screen_is_fullscreen() {
        let screen = rect(-1920, 0, 0, 1080);
        assert!(covers(screen, screen));
        assert!(covers(rect(-1928, -8, 8, 1088), screen));
        assert!(!covers(rect(-1920, 0, 0, 1032), screen), "ada taskbar");
        assert!(!covers(rect(0, 0, 1920, 1080), screen), "di layar lain");
    }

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
    }
}
