//! Jendela milik Windows untuk memilih file.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, IShellItem,
    SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows::core::Result;

/// Memilih beberapa file. Gagal bila pengguna membatalkannya. `window` adalah jendela aplikasi ini
/// yang baru saja diklik, supaya jendela pilihannya muncul paling depan.
pub fn choose(window: HWND) -> Result<Vec<PathBuf>> {
    // SAFETY: semua objeknya dipakai di thread yang membuatnya.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
        let _ = SetForegroundWindow(window);
        dialog.Show(None)?;
        let chosen = dialog.GetResults()?;
        (0..chosen.GetCount()?)
            .map(|index| path(&chosen.GetItemAt(index)?))
            .collect()
    }
}

fn path(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: namanya dilepas setelah disalin.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(name.to_hstring().to_os_string());
        CoTaskMemFree(Some(name.0.cast_const().cast()));
        Ok(path)
    }
}
