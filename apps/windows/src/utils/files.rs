//! Jendela milik Windows untuk memilih file.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FileOpenDialog, FileSaveDialog, IFileOpenDialog,
    IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows::core::{HSTRING, Result};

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

/// Nama baru untuk file itu, di folder mana pun. Gagal bila pengguna membatalkannya. Windows sudah
/// bertanya bila namanya dipakai file lain.
pub fn choose_name(window: HWND, old: &Path, title: &str) -> Result<PathBuf> {
    let text = |part: Option<&std::ffi::OsStr>| HSTRING::from(part.unwrap_or_default());
    // SAFETY: semua objeknya dipakai di thread yang membuatnya.
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(&HSTRING::from(title))?;
        dialog.SetOkButtonLabel(&HSTRING::from(title))?;
        dialog.SetFileName(&text(old.file_name()))?;
        // Ekstensinya tetap sama bila hanya namanya yang diketik.
        if old.extension().is_some() && !old.is_dir() {
            dialog.SetDefaultExtension(&text(old.extension()))?;
        }
        if let Some(folder) = old.parent() {
            let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(folder), None)?;
            dialog.SetFolder(&folder)?;
        }
        let _ = SetForegroundWindow(window);
        dialog.Show(None)?;
        path(&dialog.GetResult()?)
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
