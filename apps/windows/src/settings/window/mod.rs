//! Jendela pengaturan. Setiap perubahan langsung terlihat di notch.
//!
//! File ini mengurus jendelanya, `view.rs` isinya dan akibat mouse serta keyboard, `sections.rs` isi
//! setiap bagian, `form.rs` cara menyusun dan menggambar kelompok serta barisnya, dan `list.rs` daftar
//! pilihan yang sedang terbuka.

mod form;
mod list;
mod palette;
#[cfg(test)]
mod pictures;
mod sections;
mod view;

pub use sections::Facts;
pub use view::Request;

use std::cell::{Cell, RefCell};
use std::time::Instant;

use notch_tail_core::notch::geometry::{Point, Size};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromRect,
    ScreenToClient, ValidateRect,
};
use windows::Win32::UI::Controls::Dialogs::{
    CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Result, w};

use crate::features::music::artwork::Picture;
use crate::settings::{Color, Preview, Settings};
use crate::utils::surface::{Extent, Surface};
use crate::utils::theme::Theme;
use crate::utils::window::{Handler, Window, app_icon};
use view::View;

const WINDOW: Size = Size::new(720.0, 620.0);
const SMALLEST: Size = Size::new(580.0, 340.0);
/// Piksel per inci di skala 100%.
const USUAL_DPI: f64 = 96.0;
/// Tepi atas yang mengubah tinggi jendelanya.
const TOP_EDGE: f64 = 5.0;
/// Jarak gulir untuk satu gerigi roda mouse.
const WHEEL_STEP: f64 = 60.0;
/// Seperti jendela biasa, tanpa tombol perkecil dan perbesar.
const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0);
const EXTRA: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;
/// Warna yang tersedia di dialog warna selain warna dasar Windows.
const COLORS: [Color; 8] = [
    Color(255, 255, 255),
    Color(255, 224, 138),
    Color(255, 179, 186),
    Color(255, 145, 77),
    Color(152, 245, 183),
    Color(120, 220, 255),
    Color(165, 180, 255),
    Color(226, 170, 255),
];

pub struct Preferences {
    window: Window,
    view: RefCell<View>,
    /// Permukaan dan ukurannya. `None` bila harus dibuat ulang.
    surface: RefCell<Option<(Surface, Extent)>>,
    icon: Option<Picture>,
    picture: RefCell<Option<ID2D1Bitmap1>>,
    /// Windows akan memberi tahu saat mouse keluar dari jendelanya.
    tracking: Cell<bool>,
    /// Pilihan pengguna di dialog warna.
    colors: Cell<[COLORREF; 16]>,
}

impl Preferences {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        let theme = Theme::read();
        let mut colors = [native(COLORS[0]); 16];
        for (place, color) in colors.iter_mut().zip(COLORS) {
            *place = native(color);
        }
        let preferences = Self {
            window: Window::new(w!("Notch Tail"), STYLE, EXTRA, handler)?,
            view: RefCell::new(View::new(theme, WINDOW, Instant::now())?),
            surface: RefCell::default(),
            icon: app_icon(256).ok(),
            picture: RefCell::default(),
            tracking: Cell::default(),
            colors: Cell::new(colors),
        };
        preferences.color_frame(theme);
        Ok(preferences)
    }

    fn handle(&self) -> HWND {
        self.window.handle
    }

    pub fn is_open(&self) -> bool {
        // SAFETY: jendelanya milik struct ini.
        unsafe { IsWindowVisible(self.handle()).as_bool() }
    }

    /// Keadaan notch yang harus diperlihatkan sekarang.
    pub fn preview(&self) -> Option<Preview> {
        let preview = self.view.borrow().preview();
        preview.filter(|_| self.is_open())
    }

    /// `notch` berisi layar notch dan batas bawahnya, supaya jendelanya tidak tertutup notch yang ikut
    /// terbuka.
    pub fn open(&self, settings: &Settings, facts: Facts, notch: Option<(RECT, i32)>) {
        let was_open = self.is_open();
        if !was_open {
            self.view.borrow_mut().reopen();
        }
        self.refresh(settings, Some(facts));
        // SAFETY: jendelanya milik struct ini. Gagal berarti letaknya tidak berubah.
        unsafe {
            if !was_open
                && let Some(RECT {
                    left,
                    top,
                    right,
                    bottom,
                }) = place(notch)
            {
                let (width, height) = (right - left, bottom - top);
                let flags = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(self.handle(), None, left, top, width, height, flags);
            }
            self.draw(Instant::now());
            let _ = ShowWindow(self.handle(), SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.handle());
        }
    }

    /// Jendelanya tetap ada, supaya terbuka lagi seketika di tempat dan bagian yang sama.
    pub fn close(&self) {
        // SAFETY: jendelanya milik struct ini.
        let _ = unsafe { ShowWindow(self.handle(), SW_HIDE) };
        self.view.borrow_mut().release_all();
        self.forget_surface();
    }

    /// Menyamakan isinya dengan pengaturan. Tanpa `facts`, keadaan komputernya dianggap sama.
    pub fn refresh(&self, settings: &Settings, facts: Option<Facts>) {
        let title = {
            let mut view = self.view.borrow_mut();
            if let Err(error) = view.refresh(settings, facts, Instant::now()) {
                eprintln!("jendela pengaturan gagal disusun: {error}");
            }
            HSTRING::from(view.title())
        };
        // SAFETY: jendelanya milik struct ini, dan judulnya disalin.
        let _ = unsafe { SetWindowTextW(self.handle(), &title) };
        self.redraw();
    }

    /// Dialog warna milik Windows. `None` bila dibatalkan.
    pub fn ask_color(&self, color: Color) -> Option<Color> {
        let mut colors = self.colors.get();
        let mut dialog = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.handle(),
            rgbResult: native(color),
            lpCustColors: colors.as_mut_ptr(),
            Flags: CC_FULLOPEN | CC_RGBINIT | CC_ANYCOLOR,
            ..Default::default()
        };
        // SAFETY: `dialog` dan `colors` ada sampai dialognya ditutup.
        let chosen = unsafe { ChooseColorW(&mut dialog).as_bool() };
        let [red, green, blue, _] = dialog.rgbResult.0.to_le_bytes();
        self.colors.set(colors);
        chosen.then_some(Color(red, green, blue))
    }

    /// Menangani pesan jendelanya. Tanpa hasil berarti pesannya diteruskan ke Windows.
    pub fn receive(
        &self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<Request>) {
        let now = Instant::now();
        let handled = Some(LRESULT(0));
        let request = match message {
            WM_NCCALCSIZE if wparam.0 != 0 => {
                return (Some(self.extend_to_top(wparam, lparam)), None);
            }
            WM_NCHITTEST => return (self.hit(lparam, now), None),
            WM_GETMINMAXINFO => {
                let (width, height) = outer(SMALLEST, self.dpi());
                // SAFETY: untuk pesan ini, `lparam` adalah alamat MINMAXINFO.
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT {
                    x: width,
                    y: height,
                };
                return (handled, None);
            }
            WM_DPICHANGED => {
                // SAFETY: untuk pesan ini, `lparam` adalah alamat RECT yang disarankan Windows.
                unsafe {
                    let RECT {
                        left,
                        top,
                        right,
                        bottom,
                    } = *(lparam.0 as *const RECT);
                    let (width, height) = (right - left, bottom - top);
                    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(self.handle(), None, left, top, width, height, flags);
                }
                return (handled, None);
            }
            WM_SIZE | WM_PAINT => {
                // SAFETY: jendelanya milik struct ini.
                let _ = unsafe { ValidateRect(Some(self.handle()), None) };
                self.draw(now);
                return (handled, None);
            }
            WM_ERASEBKGND => return (Some(LRESULT(1)), None),
            WM_CLOSE => Some(Request::Close),
            WM_LBUTTONDOWN => {
                // SAFETY: jendelanya milik struct ini. Dilepas lagi di WM_LBUTTONUP.
                unsafe { SetCapture(self.handle()) };
                let point = self.point(lparam);
                self.change_view(|view| view.press(point, now))
            }
            WM_MOUSEMOVE => {
                self.track_mouse();
                let point = self.point(lparam);
                self.change_view(|view| Ok(view.moved(point, now)))
            }
            WM_LBUTTONUP => {
                // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
                let _ = unsafe { ReleaseCapture() };
                let point = self.point(lparam);
                self.change_view(|view| Ok(view.release(point, now)))
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.change_view(|view| {
                    view.left();
                    Ok(None)
                })
            }
            WM_MOUSEWHEEL => {
                let notches = f64::from((wparam.0 >> 16) as u16 as i16) / f64::from(WHEEL_DELTA);
                self.change_view(|view| {
                    view.wheel(-notches * WHEEL_STEP, now);
                    Ok(None)
                })
            }
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(wparam.0 as u16);
                // SAFETY: fungsinya hanya membaca keadaan tombol.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) < 0 };
                self.change_view(|view| view.key(key, shift, now))
            }
            WM_CHAR => {
                let letter = char::from_u32(wparam.0 as u32);
                self.change_view(|view| {
                    letter
                        .into_iter()
                        .for_each(|letter| view.letter(letter, now));
                    Ok(None)
                })
            }
            WM_KILLFOCUS => self.change_view(|view| {
                view.release_all();
                Ok(None)
            }),
            WM_SETCURSOR if lparam.0 as u16 == HTCLIENT as u16 => {
                let view = self.view.try_borrow();
                if !view.is_ok_and(|view| view.is_over_link(now)) {
                    return (None, None);
                }
                // SAFETY: kursor bawaan Windows selalu ada.
                unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
                return (Some(LRESULT(1)), None);
            }
            WM_SETTINGCHANGE => {
                let theme = Theme::read();
                self.color_frame(theme);
                self.change_view(|view| {
                    view.set_theme(theme);
                    Ok(None)
                });
                return (None, None);
            }
            _ => return (None, None),
        };
        (handled, request)
    }

    fn change_view(
        &self,
        change: impl FnOnce(&mut View) -> Result<Option<Request>>,
    ) -> Option<Request> {
        // Sebagian pesan datang selama isinya sedang diubah, dan tidak perlu ditangani lagi.
        let mut view = self.view.try_borrow_mut().ok()?;
        let request = change(&mut view).unwrap_or_else(|error| {
            eprintln!("jendela pengaturan gagal disusun: {error}");
            None
        });
        drop(view);
        self.redraw();
        request
    }

    fn redraw(&self) {
        // SAFETY: jendelanya milik struct ini. Gambarnya dibuat saat WM_PAINT berikutnya.
        let _ = unsafe { InvalidateRect(Some(self.handle()), None, false) };
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.view.borrow().is_moving(now)
    }

    /// Menggambar satu frame, dan menunggu giliran layarnya.
    pub fn draw(&self, now: Instant) {
        if let Err(error) = self.try_draw(now) {
            eprintln!("gambar jendela pengaturan dibuat ulang: {error}");
            self.forget_surface();
        }
    }

    fn try_draw(&self, now: Instant) -> Result<()> {
        let (Ok(mut view), Ok(mut slot)) =
            (self.view.try_borrow_mut(), self.surface.try_borrow_mut())
        else {
            return Ok(());
        };
        let mut area = RECT::default();
        // SAFETY: `area` hidup selama ditulis.
        unsafe { GetClientRect(self.handle(), &mut area)? };
        // Jendela yang diperkecil ke taskbar tidak punya isi.
        if area.right <= 0 || area.bottom <= 0 {
            return Ok(());
        }
        let extent = Extent {
            width: area.right as u32,
            height: area.bottom as u32,
            origin: 0,
            pixels: f64::from(self.dpi()) / USUAL_DPI,
        };
        let size = Size::new(
            f64::from(area.right) / extent.pixels,
            f64::from(area.bottom) / extent.pixels,
        );
        view.resize(size, extent.pixels, now)?;
        match &mut *slot {
            Some((surface, old)) => {
                if *old != extent {
                    surface.resize(&extent)?;
                    *old = extent;
                }
            }
            None => *slot = Some((Surface::new(self.handle(), &extent)?, extent)),
        }
        let Some((surface, _)) = &*slot else {
            return Ok(());
        };
        let mut picture = self.picture.borrow_mut();
        if picture.is_none()
            && let Some(icon) = &self.icon
        {
            let canvas = &surface.canvas;
            *picture = Some(canvas.bitmap(&icon.pixels, icon.width, icon.height)?);
        }
        surface.draw(|canvas| view.draw(canvas, picture.as_ref(), now))
    }

    fn forget_surface(&self) {
        self.picture.take();
        self.surface.take();
    }

    /// Tepi jendelanya ikut gelap atau terang.
    fn color_frame(&self, theme: Theme) {
        let dark = BOOL::from(theme.dark);
        // SAFETY: ukuran `dark` ikut dikirim. Gagal di Windows yang lebih lama, yang tepinya tetap terang.
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.handle(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            );
        }
    }

    fn dpi(&self) -> u32 {
        // SAFETY: jendelanya milik struct ini.
        unsafe { GetDpiForWindow(self.handle()) }
    }

    /// Titik di jendela dari sebuah pesan mouse.
    fn point(&self, lparam: LPARAM) -> Point {
        let (x, y) = corner(lparam);
        let pixels = f64::from(self.dpi()) / USUAL_DPI;
        Point::new(f64::from(x) / pixels, f64::from(y) / pixels)
    }

    fn track_mouse(&self) {
        if self.tracking.replace(true) {
            return;
        }
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.handle(),
            dwHoverTime: 0,
        };
        // SAFETY: `event` terisi lengkap.
        let _ = unsafe { TrackMouseEvent(&mut event) };
    }

    /// Isi jendelanya sampai ke tepi atas, menggantikan title bar Windows. Tepi yang lain tetap ada
    /// untuk mengubah ukurannya.
    fn extend_to_top(&self, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: bila `wparam` bukan nol, `lparam` adalah alamat NCCALCSIZE_PARAMS.
        unsafe {
            let parameters = lparam.0 as *mut NCCALCSIZE_PARAMS;
            let top = (*parameters).rgrc[0].top;
            let result = DefWindowProcW(self.handle(), WM_NCCALCSIZE, wparam, lparam);
            (*parameters).rgrc[0].top = top;
            result
        }
    }

    /// Bagian jendela di bawah kursor: tepi, title bar, atau isinya.
    fn hit(&self, lparam: LPARAM, now: Instant) -> Option<LRESULT> {
        let (x, y) = corner(lparam);
        let mut point = POINT { x, y };
        // SAFETY: jendelanya milik struct ini, dan `point` hidup selama ditulis.
        unsafe {
            let usual = DefWindowProcW(self.handle(), WM_NCHITTEST, WPARAM(0), lparam);
            if usual.0 != HTCLIENT as isize {
                return Some(usual);
            }
            let _ = ScreenToClient(self.handle(), &mut point);
        }
        let pixels = f64::from(self.dpi()) / USUAL_DPI;
        let point = Point::new(f64::from(point.x) / pixels, f64::from(point.y) / pixels);
        let view = self.view.try_borrow().ok()?;
        let part = if point.y < TOP_EDGE {
            HTTOP
        } else if view.is_title_bar(point, now) {
            HTCAPTION
        } else {
            HTCLIENT
        };
        Some(LRESULT(part as isize))
    }
}

/// Dua angka bertanda di dalam satu `lparam`. Layar di kiri atau di atas layar utama bernilai negatif.
fn corner(lparam: LPARAM) -> (i32, i32) {
    let word = |value: isize| i32::from(value as u16 as i16);
    (word(lparam.0), word(lparam.0 >> 16))
}

fn native(Color(red, green, blue): Color) -> COLORREF {
    COLORREF(u32::from_le_bytes([red, green, blue, 0]))
}

/// Lebar dan tinggi jendela dalam piksel, termasuk tepinya yang tidak terlihat.
fn outer(Size { width, height }: Size, dpi: u32) -> (i32, i32) {
    let pixels = f64::from(dpi) / USUAL_DPI;
    let mut area = RECT {
        left: 0,
        top: 0,
        right: (width * pixels).round() as i32,
        bottom: (height * pixels).round() as i32,
    };
    // SAFETY: `area` hidup selama ditulis. Bila gagal, tepinya tidak dihitung.
    let _ = unsafe { AdjustWindowRectExForDpi(&mut area, STYLE, false, EXTRA, dpi) };
    // Title bar Windows tidak dipakai.
    (area.right - area.left, area.bottom)
}

/// Letak jendela yang baru dibuka: di tengah layar notch, di bawah notch-nya.
fn place(notch: Option<(RECT, i32)>) -> Option<RECT> {
    let (screen, lowest) = notch.unwrap_or_default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut vertical) = (USUAL_DPI as u32, 0);
    // SAFETY: ketiga alamatnya hidup selama ditulis. Bila gagal, skalanya dianggap 100%.
    unsafe {
        let monitor = MonitorFromRect(&screen, MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    }
    let usual = outer(WINDOW, dpi);
    let smallest = outer(SMALLEST, dpi);
    Some(fit(info.rcWork, lowest, usual, smallest.1))
}

/// Jendela seukuran `size` di tengah `work`, diturunkan sampai `top`. Dipendekkan sampai
/// `shortest` bila tidak muat, dan dinaikkan lagi bila itu pun tidak cukup.
fn fit(work: RECT, top: i32, (width, height): (i32, i32), shortest: i32) -> RECT {
    let height = height.min(work.bottom - top).max(shortest);
    let middle = work.top + (work.bottom - work.top - height) / 2;
    let y = middle.max(top).min(work.bottom - height).max(work.top);
    let x = work.left + (work.right - work.left - width) / 2;
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };

    #[test]
    fn the_window_opens_below_the_notch_and_inside_the_screen() {
        let at = |top, size| {
            let area = fit(WORK, top, size, 340);
            assert_eq!(area.left + area.right, WORK.left + WORK.right, "di tengah");
            (area.top, area.bottom)
        };
        assert_eq!(at(200, (720, 520)), (260, 780), "sudah di bawah notch");
        assert_eq!(at(400, (720, 520)), (400, 920), "diturunkan");
        assert_eq!(at(600, (720, 520)), (600, 1040), "dipendekkan");
        assert_eq!(at(900, (720, 520)), (700, 1040), "paling pendek");
    }

    #[test]
    fn mouse_positions_left_of_the_main_screen_are_negative() {
        assert_eq!(corner(LPARAM(0x0010_fff0)), (-16, 16));
    }

    #[test]
    fn colors_survive_the_windows_dialog_format() {
        assert_eq!(native(Color(1, 2, 3)).0, 0x0003_0201);
    }
}
