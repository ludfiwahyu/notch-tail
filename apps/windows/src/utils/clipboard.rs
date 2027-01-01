//! Teks yang terakhir disalin pengguna.

use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::core::Result;

use crate::utils::ole;

/// Gagal bila isinya bukan teks, atau aplikasi lain sedang memakainya.
pub fn read(window: HWND) -> Result<String> {
    // SAFETY: isinya hanya dibaca selama clipboard terbuka.
    unsafe {
        OpenClipboard(Some(window))?;
        let text = GetClipboardData(u32::from(ole::TEXT));
        let text = text.map(|handle| ole::read_text(HGLOBAL(handle.0)));
        CloseClipboard()?;
        text
    }
}
