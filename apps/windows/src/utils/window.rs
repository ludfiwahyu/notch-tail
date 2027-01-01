//! Jendela Windows beserta penangan pesannya.

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result, w};

use crate::features::music::artwork::{self, Picture};

const CLASS: PCWSTR = w!("NotchTail");
/// Ikon pertama di dalam exe, dipasang oleh `build.rs`.
pub const ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(1));

/// Menangani pesan jendela. `None` berarti pesannya diteruskan ke Windows.
pub type Handler = Box<dyn Fn(u32, WPARAM, LPARAM) -> Option<LRESULT>>;

pub struct Window {
    pub handle: HWND,
    handler: *mut Handler,
}

impl Window {
    /// Jendelanya belum tampil, dan ukurannya nol.
    pub fn new(
        title: PCWSTR,
        style: WINDOW_STYLE,
        extra: WINDOW_EX_STYLE,
        handler: Handler,
    ) -> Result<Self> {
        // SAFETY: kelasnya didaftarkan sekali, dan `handler` dilepas setelah jendelanya dihancurkan.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(receive),
                hInstance: instance,
                // Tanpa ikon sendiri, dipakai ikon bawaan Windows.
                hIcon: LoadIconW(Some(instance), ICON).unwrap_or_default(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            // Kelasnya tetap terdaftar setelah jendela sebelumnya ditutup.
            if RegisterClassExW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
            let handle = CreateWindowExW(
                extra,
                CLASS,
                title,
                style,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            let handler = Box::into_raw(Box::new(handler));
            SetWindowLongPtrW(handle, GWLP_USERDATA, handler as isize);
            Ok(Self { handle, handler })
        }
    }
}

/// Ikon aplikasi ini sebagai gambar.
pub fn app_icon(side: u32) -> Result<Picture> {
    // SAFETY: ikonnya dilepas setelah disalin.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let side = side as i32;
        let icon = LoadImageW(
            Some(instance),
            ICON,
            IMAGE_ICON,
            side,
            side,
            LR_DEFAULTCOLOR,
        )?;
        let icon = HICON(icon.0);
        let picture = artwork::from_icon(icon);
        let _ = DestroyIcon(icon);
        picture
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: setelah jendelanya dihancurkan, tidak ada lagi yang memakai `handler`.
        unsafe {
            SetWindowLongPtrW(self.handle, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.handle);
            drop(Box::from_raw(self.handler));
        }
    }
}

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: isinya null, atau alamat Handler yang hidup selama jendelanya ada.
    unsafe {
        let handler = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Handler;
        let handled = handler
            .as_ref()
            .and_then(|handler| handler(message, wparam, lparam));
        handled.unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
    }
}
