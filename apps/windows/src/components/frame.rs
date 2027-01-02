//! Jendela biasa yang isinya digambar sendiri sampai ke tepi atas, tanpa title bar Windows. Dipakai
//! jendela pengaturan dan editor lirik.

use std::cell::{Cell, RefCell};

use notch_tail_core::notch::geometry::{Point, Size};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MonitorFromRect, ScreenToClient,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Result, w};

use crate::utils::drawing::Canvas;
use crate::utils::surface::{Extent, Surface};
use crate::utils::theme::Theme;
use crate::utils::window::{self, Handler, USUAL_DPI, Window, corner};

/// Tepi atas yang mengubah tinggi jendelanya.
const TOP_EDGE: f64 = 5.0;
/// Seperti jendela biasa, tanpa tombol perkecil dan perbesar.
pub const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0);
pub const EXTRA: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;

/// Sifat jendelanya, yang tetap sama selama jendelanya ada.
#[derive(Clone, Copy)]
pub struct Kind {
    /// Ukuran isinya, dalam poin.
    pub usual: Size,
    pub smallest: Size,
    /// Ada jendela lain di dalamnya, misalnya kotak teks, yang tidak boleh tertutup gambarnya.
    pub has_children: bool,
    /// Selalu di atas jendela aplikasi lain, walaupun yang dipakai aplikasi lain itu.
    pub on_top: bool,
}

pub struct Frame {
    window: Window,
    kind: Kind,
    /// Permukaan dan ukurannya. `None` bila harus dibuat ulang.
    surface: RefCell<Option<(Surface, Extent)>>,
    /// Windows akan memberi tahu saat mouse keluar dari jendelanya.
    tracking: Cell<bool>,
    /// Jendela yang sedang diberi jalan oleh jendela yang selalu di atas.
    behind: Cell<Option<HWND>>,
}

impl Frame {
    /// Jendelanya belum tampil.
    pub fn new(kind: Kind, handler: Handler) -> Result<Self> {
        // Diminta setelah jendelanya ada, WS_EX_TOPMOST diabaikan Windows selama yang dipakai aplikasi
        // lain.
        let extra = if kind.on_top {
            EXTRA | WS_EX_TOPMOST
        } else {
            EXTRA
        };
        Ok(Self {
            window: Window::new(w!("Notch Tail"), STYLE, extra, handler)?,
            kind,
            surface: RefCell::default(),
            tracking: Cell::default(),
            behind: Cell::default(),
        })
    }

    pub fn handle(&self) -> HWND {
        self.window.handle
    }

    pub fn is_open(&self) -> bool {
        // SAFETY: jendelanya milik struct ini.
        unsafe { IsWindowVisible(self.handle()).as_bool() }
    }

    /// Jendelanya, selama dipakai dan ada di depan jendela lain.
    pub fn in_use(&self) -> Option<HWND> {
        // SAFETY: fungsinya hanya membaca jendela yang sedang dipakai.
        let front = unsafe { GetForegroundWindow() };
        Some(self.handle()).filter(|handle| *handle == front)
    }

    /// Jendela yang selalu di atas mengalah pada jendela itu: letaknya tepat di belakangnya. Tanpa
    /// jendela, letaknya kembali di atas.
    pub fn stay_behind(&self, window: Option<HWND>) {
        if self.behind.replace(window) != window {
            window::put_after(self.handle(), window.unwrap_or(HWND_TOPMOST));
        }
    }

    /// Jendelanya, selama terlihat: sudah dibuka, tidak diperkecil, dan tidak berada di desktop
    /// virtual lain.
    pub fn shown(&self) -> Option<HWND> {
        let (handle, mut cloaked) = (self.handle(), 0_u32);
        // SAFETY: jendelanya milik struct ini, dan ukuran `cloaked` ikut dikirim. Bila gagal,
        // desktopnya dianggap sama.
        let visible = unsafe {
            let _ = DwmGetWindowAttribute(
                handle,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            IsWindowVisible(handle).as_bool() && !IsIconic(handle).as_bool()
        };
        (visible && cloaked == 0).then_some(handle)
    }

    pub fn set_title(&self, title: &str) {
        let title = HSTRING::from(title);
        // SAFETY: jendelanya milik struct ini, dan judulnya disalin.
        let _ = unsafe { SetWindowTextW(self.handle(), &title) };
    }

    /// Meletakkan jendela yang akan dibuka. `notch` berisi layar notch dan batas bawahnya, supaya
    /// jendelanya tidak tertutup notch yang ikut terbuka.
    pub fn place(&self, notch: Option<(RECT, i32)>) {
        let (screen, lowest) = notch.unwrap_or_default();
        // SAFETY: `screen` hidup selama dibaca.
        let monitor = unsafe { MonitorFromRect(&screen, MONITOR_DEFAULTTOPRIMARY) };
        let Ok((work, dpi)) = window::workspace(monitor) else {
            return;
        };
        let usual = outer(self.kind.usual, dpi);
        let (_, shortest) = outer(self.kind.smallest, dpi);
        let area = fit(work, lowest, usual, shortest);
        self.move_to(area, SWP_FRAMECHANGED);
    }

    fn move_to(&self, area: RECT, flags: SET_WINDOW_POS_FLAGS) {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = area;
        let (width, height) = (right - left, bottom - top);
        let flags = flags | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: jendelanya milik struct ini. Gagal berarti letaknya tidak berubah.
        let _ = unsafe { SetWindowPos(self.handle(), None, left, top, width, height, flags) };
    }

    /// Menampilkan jendelanya di depan jendela lain. Isinya sudah harus digambar.
    pub fn show(&self) {
        // SAFETY: jendelanya milik struct ini.
        unsafe {
            let _ = ShowWindow(self.handle(), SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.handle());
        }
    }

    pub fn hide(&self) {
        // SAFETY: jendelanya milik struct ini.
        let _ = unsafe { ShowWindow(self.handle(), SW_HIDE) };
        self.forget_surface();
    }

    pub fn redraw(&self) {
        // SAFETY: jendelanya milik struct ini. Gambarnya dibuat saat WM_PAINT berikutnya.
        let _ = unsafe { InvalidateRect(Some(self.handle()), None, false) };
    }

    /// Tepi jendelanya ikut gelap atau terang.
    pub fn color(&self, theme: Theme) {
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

    /// Piksel per poin di layar jendelanya.
    pub fn pixels(&self) -> f64 {
        // SAFETY: jendelanya milik struct ini.
        f64::from(unsafe { GetDpiForWindow(self.handle()) }) / USUAL_DPI
    }

    /// Titik di jendela dari letak di layar, misalnya dari pesan roda mouse.
    pub fn point_on_screen(&self, lparam: LPARAM) -> Point {
        let (x, y) = corner(lparam);
        let mut point = POINT { x, y };
        // SAFETY: jendelanya milik struct ini, dan `point` hidup selama ditulis.
        let _ = unsafe { ScreenToClient(self.handle(), &mut point) };
        let pixels = self.pixels();
        Point::new(f64::from(point.x) / pixels, f64::from(point.y) / pixels)
    }

    /// Titik di jendela dari sebuah pesan mouse.
    pub fn point(&self, lparam: LPARAM) -> Point {
        let (x, y) = corner(lparam);
        let pixels = self.pixels();
        Point::new(f64::from(x) / pixels, f64::from(y) / pixels)
    }

    /// Meminta satu WM_MOUSELEAVE. Dipanggil setiap mouse bergerak.
    pub fn notify_leave(&self) {
        if !self.tracking.replace(true) {
            self.window.notify_leave();
        }
    }

    /// WM_MOUSELEAVE sudah datang.
    pub fn did_leave(&self) {
        self.tracking.set(false);
    }

    /// Menangani pesan tentang bentuk jendelanya. Menyeret titik yang termasuk `is_title_bar`
    /// memindahkan jendelanya; `None` bila belum diketahui.
    pub fn receive(
        &self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        is_title_bar: impl FnOnce(Point) -> Option<bool>,
    ) -> Option<LRESULT> {
        match message {
            WM_NCCALCSIZE if wparam.0 != 0 => Some(self.extend_to_top(wparam, lparam)),
            WM_NCHITTEST => self.hit(lparam, is_title_bar),
            WM_GETMINMAXINFO => {
                // SAFETY: jendelanya milik struct ini.
                let dpi = unsafe { GetDpiForWindow(self.handle()) };
                let (x, y) = outer(self.kind.smallest, dpi);
                // SAFETY: untuk pesan ini, `lparam` adalah alamat MINMAXINFO.
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT { x, y };
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                // SAFETY: untuk pesan ini, `lparam` adalah alamat RECT yang disarankan Windows.
                let area = unsafe { *(lparam.0 as *const RECT) };
                self.move_to(area, SET_WINDOW_POS_FLAGS(0));
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            _ => None,
        }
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
    fn hit(
        &self,
        lparam: LPARAM,
        is_title_bar: impl FnOnce(Point) -> Option<bool>,
    ) -> Option<LRESULT> {
        // SAFETY: jendelanya milik struct ini.
        let usual = unsafe { DefWindowProcW(self.handle(), WM_NCHITTEST, WPARAM(0), lparam) };
        if usual.0 != HTCLIENT as isize {
            return Some(usual);
        }
        let point = self.point_on_screen(lparam);
        let is_title_bar = is_title_bar(point)?;
        let part = if point.y < TOP_EDGE {
            HTTOP
        } else if is_title_bar {
            HTCAPTION
        } else {
            HTCLIENT
        };
        Some(LRESULT(part as isize))
    }

    /// Ukuran isi jendelanya dalam poin, dan piksel per poinnya. `None` bila tidak punya isi,
    /// misalnya selama diperkecil ke taskbar.
    pub fn inside(&self) -> Option<(Size, f64)> {
        let mut area = RECT::default();
        // SAFETY: `area` hidup selama ditulis.
        unsafe { GetClientRect(self.handle(), &mut area).ok()? };
        let pixels = self.pixels();
        let size = Size::new(
            f64::from(area.right) / pixels,
            f64::from(area.bottom) / pixels,
        );
        (area.right > 0 && area.bottom > 0).then_some((size, pixels))
    }

    /// Menggambar satu frame, dan menunggu giliran layarnya. Bila gagal, yang dibuat dengan
    /// `Canvas`-nya harus dibuat ulang.
    pub fn draw(&self, draw: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let (Some((size, pixels)), Ok(mut slot)) = (self.inside(), self.surface.try_borrow_mut())
        else {
            return Ok(());
        };
        let extent = Extent {
            width: (size.width * pixels).round() as u32,
            height: (size.height * pixels).round() as u32,
            origin: (0, 0),
            pixels,
        };
        let drawn = self.draw_on(&mut slot, extent, draw);
        if drawn.is_err() {
            *slot = None;
        }
        drawn
    }

    fn draw_on(
        &self,
        slot: &mut Option<(Surface, Extent)>,
        extent: Extent,
        draw: impl FnOnce(&Canvas) -> Result<()>,
    ) -> Result<()> {
        if let Some((surface, old)) = slot {
            if *old != extent {
                surface.resize(&extent)?;
                *old = extent;
            }
            return surface.draw(draw);
        }
        let surface = if self.kind.has_children {
            Surface::behind_children(self.handle(), &extent)?
        } else {
            Surface::new(self.handle(), &extent)?
        };
        surface.draw(draw)?;
        *slot = Some((surface, extent));
        Ok(())
    }

    fn forget_surface(&self) {
        self.surface.take();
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
    use crate::components::panel::is_above;

    fn frame(on_top: bool) -> Frame {
        let size = Size::new(300.0, 200.0);
        let kind = Kind {
            usual: size,
            smallest: size,
            has_children: false,
            on_top,
        };
        Frame::new(kind, Box::new(|_, _, _| None)).unwrap()
    }

    fn is_on_top(window: HWND) -> bool {
        // SAFETY: fungsinya hanya membaca gaya jendelanya.
        let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
        style & WS_EX_TOPMOST.0 as isize != 0
    }

    #[test]
    fn only_a_window_that_asks_for_it_is_always_on_top() {
        for on_top in [true, false] {
            assert_eq!(is_on_top(frame(on_top).handle()), on_top);
        }
    }

    /// Editor lirik yang baru dibuka tidak tertutup jendela pengaturan yang selalu di atas.
    #[test]
    fn a_window_on_top_makes_way_for_the_editor_in_use() {
        let [settings, editor] = [true, false].map(frame);
        assert!(is_above(settings.handle(), editor.handle()));
        for _ in 0..2 {
            settings.stay_behind(Some(editor.handle()));
            assert!(is_above(editor.handle(), settings.handle()));
        }
        settings.stay_behind(None);
        assert!(is_above(settings.handle(), editor.handle()));
        assert!(is_on_top(settings.handle()));
    }

    #[test]
    fn a_window_is_shown_until_it_is_hidden_or_minimized() {
        let frame = frame(false);
        let show = |command| {
            // SAFETY: jendelanya milik tes ini, dan ukurannya nol sehingga tidak terlihat.
            let _ = unsafe { ShowWindow(frame.handle(), command) };
            frame.shown()
        };
        assert_eq!(frame.shown(), None, "belum dibuka");
        assert_eq!(show(SW_SHOWNOACTIVATE), Some(frame.handle()));
        assert_eq!(show(SW_SHOWMINNOACTIVE), None);
        assert!(frame.is_open(), "diperkecil bukan ditutup");
        assert_eq!(show(SW_SHOWNOACTIVATE), Some(frame.handle()));
        assert_eq!(show(SW_HIDE), None);
    }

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
