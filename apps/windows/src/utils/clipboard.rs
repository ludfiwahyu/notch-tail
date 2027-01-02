//! Papan klip Windows, hanya untuk teks.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::core::Result;

use crate::utils::ole;

/// Sebanyak ini dicoba lagi selama aplikasi lain sedang memakainya, dan jaraknya.
const TRIES: usize = 5;
const WAIT: Duration = Duration::from_millis(10);

/// Gagal bila isinya bukan teks, atau aplikasi lain sedang memakainya.
pub fn read(window: HWND) -> Result<String> {
    open(window)?;
    // SAFETY: isinya hanya dibaca selama clipboard terbuka.
    unsafe {
        let text = GetClipboardData(u32::from(ole::TEXT));
        let text = text.map(|handle| ole::read_text(HGLOBAL(handle.0)));
        CloseClipboard()?;
        text
    }
}

/// Mengganti isinya dengan `text`.
pub fn write(window: HWND, text: &str) -> Result<()> {
    // Ganti baris yang dipakai semua aplikasi Windows.
    let text = text.replace('\n', "\r\n");
    let memory = ole::allocate(&ole::encode(&text))?;
    let replace = || {
        open(window)?;
        // SAFETY: clipboard-nya baru saja dibuka oleh jendela ini.
        unsafe {
            let data = Some(HANDLE(memory.0));
            let written =
                EmptyClipboard().and_then(|()| SetClipboardData(u32::from(ole::TEXT), data));
            // Gagal hanya bila clipboard-nya tidak terbuka.
            let _ = CloseClipboard();
            written
        }
    };
    replace().map(drop).inspect_err(|_| {
        // SAFETY: memorinya menjadi milik Windows hanya bila berhasil ditaruh.
        let _ = unsafe { GlobalFree(Some(memory)) };
    })
}

fn open(window: HWND) -> Result<()> {
    // SAFETY: jendelanya milik pemanggilnya, yang menutupnya lagi.
    let open = || unsafe { OpenClipboard(Some(window)) };
    for _ in 1..TRIES {
        if open().is_ok() {
            return Ok(());
        }
        thread::sleep(WAIT);
    }
    open()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows::Win32::System::StationsAndDesktops::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    };
    use windows::core::w;

    const ALL_ACCESS: u32 = 0x1000_0000;

    /// Papan klip pengguna tidak disentuh: tesnya memakai window station sendiri, yang punya papan
    /// klipnya sendiri. Semua tes di prosesnya ikut pindah, jadi dijalankan sendirian:
    /// `cargo test -p notch-tail-windows copied_text -- --ignored`
    #[test]
    #[ignore = "memindahkan seluruh prosesnya ke window station lain"]
    fn copied_text_can_be_read_back() {
        // SAFETY: thread ini belum punya jendela, dan semua handle-nya milik tes ini. Prosesnya
        // dikembalikan ke window station semula.
        unsafe {
            let (home, before) = (GetProcessWindowStation().unwrap(), sequence());
            let station = CreateWindowStationW(None, 0, ALL_ACCESS, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            let desktop = CreateDesktopW(
                w!("tes"),
                None,
                None,
                DESKTOP_CONTROL_FLAGS(0),
                ALL_ACCESS,
                None,
            );
            let desktop = desktop.unwrap();
            SetThreadDesktop(desktop).unwrap();
            let (extra, style) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
            let window = CreateWindowExW(
                extra,
                w!("STATIC"),
                None,
                style,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            );
            let window = window.unwrap();

            let text = "[00:01.00]今天\n[00:02.00]🎵";
            write(window, text).unwrap();
            assert_eq!(read(window).unwrap(), text.replace('\n', "\r\n"));
            write(window, "pendek").unwrap();
            assert_eq!(read(window).unwrap(), "pendek");

            DestroyWindow(window).unwrap();
            SetProcessWindowStation(home).unwrap();
            assert_eq!(sequence(), before, "papan klip pengguna tidak berubah");
        }
    }

    fn sequence() -> u32 {
        // SAFETY: tanpa syarat.
        unsafe { GetClipboardSequenceNumber() }
    }
}
