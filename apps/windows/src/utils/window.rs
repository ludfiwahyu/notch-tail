//! Jendela Windows beserta penangan pesannya.

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY,
    VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result, w};

use crate::features::music::artwork::{self, Picture};

const CLASS: PCWSTR = w!("NotchTail");
/// Ikon pertama di dalam exe, dipasang oleh `build.rs`.
pub const ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(1));

/// Piksel per inci di skala 100%.
pub const USUAL_DPI: f64 = 96.0;
/// Jarak gulir untuk satu gerigi roda mouse, dalam poin.
pub const WHEEL_STEP: f64 = 60.0;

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

impl Window {
    /// Meminta satu WM_MOUSELEAVE saat mouse keluar dari jendelanya.
    pub fn notify_leave(&self) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.handle,
            dwHoverTime: 0,
        };
        // SAFETY: `event` terisi lengkap.
        let _ = unsafe { TrackMouseEvent(&mut event) };
    }
}

/// Dua angka bertanda di dalam satu `lparam`. Layar di kiri atau di atas layar utama bernilai negatif.
pub fn corner(lparam: LPARAM) -> (i32, i32) {
    let word = |value: isize| i32::from(value as u16 as i16);
    (word(lparam.0), word(lparam.0 >> 16))
}

/// Letak kursor dalam piksel layar. Selama layarnya terkunci, letaknya jauh di luar semua layar.
pub fn cursor() -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: `point` hidup selama ditulis.
    let read = unsafe { GetCursorPos(&mut point) };
    read.map_or((i32::MIN / 2, i32::MIN / 2), |()| (point.x, point.y))
}

/// Kursor berada di dalam `area`, dalam piksel layar.
pub fn has_cursor(area: RECT) -> bool {
    let (x, y) = cursor();
    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
}

/// Meletakkan `window` tepat di belakang `other`, atau di atas semua jendela lain dengan
/// `HWND_TOPMOST`. Letak, ukuran, dan fokusnya tidak berubah.
pub fn put_after(window: HWND, other: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: handle yang sudah tidak berlaku hanya membuat fungsinya gagal, jadi urutannya tetap.
    let _ = unsafe { SetWindowPos(window, Some(other), 0, 0, 0, 0, flags) };
}

/// Daerah jendela itu dalam piksel layar. Kosong bila jendelanya sudah tidak ada.
pub fn area(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` hidup selama ditulis.
    let read = unsafe { GetWindowRect(window, &mut area) };
    read.map_or_else(|_| RECT::default(), |()| area)
}

/// Tombol keyboard atau mouse itu sedang ditahan, di aplikasi mana pun.
pub fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: fungsinya hanya membaca keadaan tombol.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Salah satu tombol mouse sedang ditekan.
pub fn is_pressed() -> bool {
    is_held(VK_LBUTTON) || is_held(VK_RBUTTON)
}

/// Tombolnya sedang ditekan, menurut pesan yang sedang ditangani.
pub fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: fungsinya hanya membaca keadaan tombol.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// Banyaknya gerigi yang diputar di roda mouse, positif ke atas.
pub fn notches(wparam: WPARAM) -> f64 {
    f64::from((wparam.0 >> 16) as u16 as i16) / f64::from(WHEEL_DELTA)
}

/// Daerah layar tanpa taskbar, dan piksel per incinya.
pub fn workspace(monitor: HMONITOR) -> Result<(RECT, u32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut vertical) = (USUAL_DPI as u32, 0);
    // SAFETY: ketiga alamatnya hidup selama ditulis. Bila gagal, skalanya dianggap 100%.
    unsafe {
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    }
    Ok((info.rcWork, dpi))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_positions_left_of_the_main_screen_are_negative() {
        assert_eq!(corner(LPARAM(0x0010_fff0)), (-16, 16));
    }
}
