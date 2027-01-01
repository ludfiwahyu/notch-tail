//! Jendela pengaturan. Setiap perubahan langsung terlihat di notch.
//!
//! File ini mengurus jendelanya, `view.rs` isinya dan akibat mouse serta keyboard, `form.rs` cara
//! menyusun dan menggambar kelompok serta barisnya, dan `list.rs` daftar pilihan yang sedang terbuka.
//! Isi setiap bagian ada di `settings/page.rs` di `core`, dan pemilih warnanya di `components/`-nya.

mod form;
mod list;
#[cfg(test)]
mod pictures;
mod view;

use std::cell::{Cell, RefCell};
use std::time::Instant;

use notch_tail_core::notch::geometry::{Point, Size};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MonitorFromRect, ScreenToClient, ValidateRect,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Result, w};

use crate::features::music::artwork::Picture;
use crate::settings::page::{Facts, Request, Section};
use crate::settings::{Preview, Settings, shortcuts};
use crate::utils::clipboard;
use crate::utils::surface::{Extent, Surface};
use crate::utils::theme::{self, Theme};
use crate::utils::window::{
    self, Handler, USUAL_DPI, WHEEL_STEP, Window, app_icon, corner, is_down,
};
use view::View;

const WINDOW: Size = Size::new(720.0, 620.0);
const SMALLEST: Size = Size::new(580.0, 340.0);
/// Tepi atas yang mengubah tinggi jendelanya.
const TOP_EDGE: f64 = 5.0;
/// Seperti jendela biasa, tanpa tombol perkecil dan perbesar.
const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0);
const EXTRA: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;
/// Ctrl+V sebagai WM_CHAR.
const PASTE: char = '\u{16}';

pub struct Preferences {
    window: Window,
    view: RefCell<View>,
    /// Permukaan dan ukurannya. `None` bila harus dibuat ulang.
    surface: RefCell<Option<(Surface, Extent)>>,
    icon: Option<Picture>,
    picture: RefCell<Option<ID2D1Bitmap1>>,
    /// Windows akan memberi tahu saat mouse keluar dari jendelanya.
    tracking: Cell<bool>,
}

impl Preferences {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        let theme = theme::read();
        let preferences = Self {
            window: Window::new(w!("Notch Tail"), STYLE, EXTRA, handler)?,
            view: RefCell::new(View::new(theme, WINDOW, Instant::now())?),
            surface: RefCell::default(),
            icon: app_icon(256).ok(),
            picture: RefCell::default(),
            tracking: Cell::default(),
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

    /// Bagian yang sedang tampil mengatur lirik.
    pub fn shows_lyrics(&self) -> bool {
        self.is_open() && self.view.borrow().section() == Section::Lyrics
    }

    /// Kombinasi tombol berikutnya menjadi pintasan.
    pub fn is_recording(&self) -> bool {
        self.view
            .try_borrow()
            .is_ok_and(|view| view.recording().is_some())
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
                if !self.tracking.replace(true) {
                    self.window.notify_leave();
                }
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
            WM_MOUSEWHEEL => self.change_view(|view| {
                view.wheel(-window::notches(wparam) * WHEEL_STEP, now);
                Ok(None)
            }),
            // Kombinasi dengan Alt datang sebagai WM_SYSKEYDOWN.
            WM_KEYDOWN | WM_SYSKEYDOWN if self.is_recording() => {
                let key = VIRTUAL_KEY(wparam.0 as u16);
                let held = [VK_CONTROL, VK_MENU, VK_SHIFT].map(is_down);
                let windows = is_down(VK_LWIN) || is_down(VK_RWIN);
                let held = [held[0], held[1], held[2], windows];
                let recorded = shortcuts::record(key, held, lparam);
                self.change_view(|view| Ok(view.record(recorded)))
            }
            // Tanpa menu di jendelanya, Windows membunyikan peringatan untuk huruf bersama Alt.
            WM_SYSCHAR if char::from_u32(wparam.0 as u32) != Some(' ') => return (handled, None),
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(wparam.0 as u16);
                self.change_view(|view| view.key(key, is_down(VK_SHIFT), now))
            }
            WM_CHAR => {
                let letter = char::from_u32(wparam.0 as u32);
                if letter == Some(PASTE) {
                    // Isinya bisa berupa gambar, yang tidak ditempel.
                    let text = clipboard::read(self.handle()).unwrap_or_default();
                    self.change_view(|view| Ok(view.write(&text)))
                } else {
                    self.change_view(|view| Ok(letter.and_then(|letter| view.letter(letter, now))))
                }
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
                let theme = theme::read();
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
    // SAFETY: `screen` hidup selama dibaca.
    let monitor = unsafe { MonitorFromRect(&screen, MONITOR_DEFAULTTOPRIMARY) };
    let (work, dpi) = window::workspace(monitor).ok()?;
    let usual = outer(WINDOW, dpi);
    let smallest = outer(SMALLEST, dpi);
    Some(fit(work, lowest, usual, smallest.1))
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
}
