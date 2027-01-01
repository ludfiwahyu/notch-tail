//! Ikon di tray.

use std::cell::Cell;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::utils::window::{ICON, corner};

/// Pesan dari ikon di tray.
pub const CALLBACK: u32 = WM_APP + 1;
/// Dikirim saat ikonnya dipilih dengan keyboard.
const KEY_SELECT: u32 = NIN_SELECT | 1;

pub struct Tray {
    window: HWND,
    icon: HICON,
    visible: Cell<bool>,
    /// Dikirim Windows setelah taskbar dibuat, juga setelah Explorer dibuka ulang.
    pub taskbar_created: u32,
}

impl Tray {
    pub fn new(window: HWND, visible: bool) -> Self {
        // SAFETY: tanpa syarat. Tanpa ikon sendiri, dipakai ikon bawaan Windows.
        let (icon, taskbar_created) = unsafe {
            let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
            let icon = LoadImageW(instance, ICON, IMAGE_ICON, width, height, LR_SHARED)
                .map(|handle| HICON(handle.0))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION));
            let message = RegisterWindowMessageW(w!("TaskbarCreated"));
            (icon.unwrap_or_default(), message)
        };
        let tray = Self {
            window,
            icon,
            visible: Cell::default(),
            taskbar_created,
        };
        tray.show(visible);
        tray
    }

    pub fn show(&self, visible: bool) {
        if self.visible.replace(visible) == visible {
            return;
        }
        if visible {
            self.add();
        } else {
            self.remove();
        }
    }

    /// Taskbar yang baru dibuat belum punya ikonnya.
    pub fn restore(&self) {
        if self.visible.get() {
            self.add();
        }
    }

    fn remove(&self) {
        // SAFETY: gagal berarti ikonnya memang sudah tidak ada.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
    }

    fn add(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = self.icon;
        for (unit, letter) in data.szTip.iter_mut().zip("Notch Tail".encode_utf16()) {
            *unit = letter;
        }
        // SAFETY: `data` terisi lengkap. Gagal berarti taskbar belum ada, dan `taskbar_created`
        // memanggil fungsi ini lagi.
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Tempat menunya dibuka, bila pesan dari ikon tray itu memintanya.
pub fn requested_at(wparam: WPARAM, lparam: LPARAM) -> Option<(i32, i32)> {
    let event = u32::from(lparam.0 as u16);
    matches!(event, NIN_SELECT | KEY_SELECT | WM_CONTEXTMENU)
        .then(|| corner(LPARAM(wparam.0 as isize)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_icon_opens_the_menu_with_mouse_or_keyboard() {
        let at = |event: u32| {
            let corner = WPARAM((1400 << 16) | 0xfff0);
            requested_at(corner, LPARAM((1 << 16) | event as isize))
        };
        for event in [NIN_SELECT, KEY_SELECT, WM_CONTEXTMENU] {
            assert_eq!(
                at(event),
                Some((-16, 1400)),
                "layar di kiri bernilai negatif"
            );
        }
        assert_eq!(at(WM_MOUSEMOVE), None);
    }
}
