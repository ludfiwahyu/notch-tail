//! Teks yang terakhir disalin pengguna.

use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::Result;

/// Teks UTF-16 yang diakhiri nol.
const TEXT: u32 = 13;

/// Gagal bila isinya bukan teks, atau aplikasi lain sedang memakainya.
pub fn read(window: HWND) -> Result<String> {
    // SAFETY: isinya hanya dibaca selama clipboard terbuka dan terkunci, sebanyak ukurannya.
    unsafe {
        OpenClipboard(Some(window))?;
        let text = GetClipboardData(TEXT).map(|handle| {
            let memory = HGLOBAL(handle.0);
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                return String::new();
            }
            let units = std::slice::from_raw_parts(start, GlobalSize(memory) / size_of::<u16>());
            let end = units.iter().position(|unit| *unit == 0);
            let text = String::from_utf16_lossy(&units[..end.unwrap_or(units.len())]);
            let _ = GlobalUnlock(memory);
            text
        });
        CloseClipboard()?;
        text
    }
}
