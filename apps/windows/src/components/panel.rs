//! Jendela transparan di atas semua jendela lain.

use std::cell::Cell;
use std::iter;
use std::time::{Duration, Instant};

use notch_tail_core::utils::time::Brief;
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::utils::window::{self, Handler, Window};

/// Setelah pengaturannya diubah, panel tetap di depan jendela pengaturan selama ini.
const CHANGE_DURATION: Duration = Duration::from_secs(1);
/// Banyaknya jendela yang paling jauh diperiksa. Urutannya bisa berubah selama dibaca.
const MAX_WINDOWS: usize = 1_000;

pub struct Panel {
    pub window: HWND,
    clickable: Cell<bool>,
    visible: Cell<bool>,
    /// Jendela yang tidak boleh tertutup panel ini.
    behind: Cell<Option<HWND>>,
    /// Pengaturannya baru saja diubah, jadi hasilnya harus terlihat.
    changed: Brief,
    /// Menghancurkan jendelanya saat dilepas.
    _owner: Window,
}

impl Panel {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        // Tidak mengambil fokus, tidak ada di taskbar, dan klik tembus sampai diminta.
        let style = WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT;
        let owner = Window::new(w!("Notch Tail"), WS_POPUP, style, handler)?;
        let window = owner.handle;
        // SAFETY: jendelanya baru saja dibuat.
        unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)? };
        Ok(Self {
            window,
            clickable: Cell::new(false),
            visible: Cell::new(false),
            behind: Cell::new(None),
            changed: Brief::default(),
            _owner: owner,
        })
    }

    /// Urutannya di antara jendela lain tidak berubah.
    pub fn place(
        &self,
        RECT {
            left,
            top,
            right,
            bottom,
        }: RECT,
    ) -> Result<()> {
        // SAFETY: jendelanya milik Panel ini.
        unsafe {
            SetWindowPos(
                self.window,
                None,
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
    }

    /// Kembali ke atas jendela lain yang juga selalu di atas, kecuali selama mengalah pada sebuah
    /// jendela.
    pub fn raise(&self) {
        if self.behind.get().is_none() {
            window::put_after(self.window, HWND_TOPMOST);
        }
    }

    /// Mengalah pada jendela itu: panelnya tepat di belakangnya. Tanpa jendela, panelnya kembali ke
    /// atas semua jendela lain.
    pub fn stay_behind(&self, window: Option<HWND>) {
        if self.behind.replace(window) != window {
            window::put_after(self.window, window.unwrap_or(HWND_TOPMOST));
        }
    }

    /// Kembali ke depan jendela itu, yang menutupi panel ini setelah diklik. Urutan terhadap jendela
    /// aplikasi lain yang juga selalu di atas tidak diperebutkan.
    pub fn stay_in_front(&self, window: HWND) {
        // SAFETY: fungsinya hanya membaca urutan jendela.
        let above = |window: &HWND| unsafe { GetWindow(*window, GW_HWNDPREV) }.ok();
        let mut covering = iter::successors(above(&self.window), above).take(MAX_WINDOWS);
        if covering.any(|other| other == window) {
            self.raise();
        }
    }

    /// Pengaturannya baru saja diubah. Panelnya sebentar di depan, walaupun sedang mengalah.
    pub fn show_change(&self, now: Instant) {
        self.changed.start(CHANGE_DURATION, now);
    }

    /// Mengalah pada jendela aplikasi ini, supaya semua isinya bisa dilihat dan diklik. Mengembalikan
    /// `true` selama kursor berada di atas jendela itu.
    pub fn make_way(&self, window: Option<HWND>, now: Instant) -> bool {
        // Slider yang masih digeser terus mengubah pengaturannya.
        if self.changed.is_active(now) && window::is_pressed() {
            self.show_change(now);
        }
        self.stay_behind(window.filter(|_| !self.changed.is_active(now)));
        window.is_some_and(|window| window::has_cursor(window::area(window)))
    }

    pub fn show(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
            if visible {
                self.raise();
            }
            let command = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            // SAFETY: jendelanya milik Panel ini.
            let _ = unsafe { ShowWindow(self.window, command) };
        }
    }

    /// Rekaman dan tangkapan layar memperlihatkan yang ada di belakang notch.
    pub fn hide_in_recordings(&self, hide: bool) {
        let affinity = if hide {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: jendelanya milik Panel ini. Gagal di Windows yang lebih lama dari versi 2004.
        let _ = unsafe { SetWindowDisplayAffinity(self.window, affinity) };
    }

    /// Selama `false`, klik sampai ke jendela di belakangnya.
    #[cfg(test)]
    pub fn is_clickable(&self) -> bool {
        self.clickable.get()
    }

    /// Panelnya ada di depan jendela itu.
    #[cfg(test)]
    pub fn is_in_front_of(&self, window: HWND) -> bool {
        is_above(self.window, window)
    }

    /// Jendela yang sekarang ada di depan panel ini karena panelnya mengalah.
    #[cfg(test)]
    pub fn behind(&self) -> Option<HWND> {
        self.behind.get()
    }

    pub fn set_clickable(&self, clickable: bool) {
        if self.clickable.replace(clickable) == clickable {
            return;
        }
        // SAFETY: jendelanya milik Panel ini.
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let transparent = WS_EX_TRANSPARENT.0 as isize;
            let style = if clickable {
                style & !transparent
            } else {
                style | transparent
            };
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, style);
        }
    }
}

/// `first` ada di atas `second`.
#[cfg(test)]
pub fn is_above(first: HWND, second: HWND) -> bool {
    let below = |window: HWND| {
        // SAFETY: fungsinya hanya membaca urutan jendela.
        unsafe { GetWindow(window, GW_HWNDNEXT) }.ok()
    };
    let mut rest = iter::successors(Some(first), |window| below(*window));
    rest.any(|window| window == second)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> Panel {
        Panel::new(Box::new(|_, _, _| None)).unwrap()
    }

    /// Jendela biasa, atau yang selalu di atas.
    fn window(on_top: bool) -> Window {
        let extra = if on_top {
            WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE::default()
        };
        Window::new(w!("Tes"), WS_POPUP, extra, Box::new(|_, _, _| None)).unwrap()
    }

    /// Jendelanya menjadi yang paling depan di antara jendela sejenisnya, seperti setelah diklik.
    fn bring_forward(window: &Window) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: jendelanya milik tes ini.
        unsafe { SetWindowPos(window.handle, Some(HWND_TOP), 0, 0, 0, 0, flags) }.unwrap();
    }

    #[test]
    fn moving_a_window_does_not_bring_it_to_the_front() {
        let [lyrics, menu] = [(); 2].map(|()| panel());
        menu.raise();
        assert!(is_above(menu.window, lyrics.window));
        let area = RECT {
            left: 10,
            top: 10,
            right: 110,
            bottom: 60,
        };
        lyrics.place(area).unwrap();
        assert!(is_above(menu.window, lyrics.window));
        lyrics.raise();
        assert!(is_above(lyrics.window, menu.window));
    }

    #[test]
    fn a_panel_stays_behind_the_window_it_makes_way_for() {
        let (panel, settings) = (panel(), window(false));
        assert!(is_above(panel.window, settings.handle));
        panel.stay_behind(Some(settings.handle));
        assert!(is_above(settings.handle, panel.window));
        panel.raise();
        panel.show(true);
        assert!(is_above(settings.handle, panel.window), "tetap mengalah");
        panel.show(false);
        panel.stay_behind(None);
        assert!(is_above(panel.window, settings.handle));
    }

    #[test]
    fn a_panel_behind_the_settings_window_is_still_above_other_apps() {
        let (panel, settings, other) = (panel(), window(true), window(false));
        panel.stay_behind(Some(settings.handle));
        bring_forward(&other);
        assert!(is_above(settings.handle, panel.window));
        assert!(is_above(panel.window, other.handle));
    }

    #[test]
    fn a_panel_returns_to_the_front_after_the_settings_window_is_clicked() {
        let (panel, settings) = (panel(), window(true));
        bring_forward(&settings);
        assert!(is_above(settings.handle, panel.window));
        panel.stay_in_front(settings.handle);
        assert!(is_above(panel.window, settings.handle));
    }

    #[test]
    fn a_panel_is_in_front_for_a_moment_after_a_change() {
        let (panel, settings) = (panel(), window(true));
        let (used, now) = (Some(settings.handle), Instant::now());
        let later = now + Duration::from_secs(5);
        panel.make_way(used, now);
        assert!(is_above(settings.handle, panel.window));
        panel.show_change(now);
        panel.make_way(used, now);
        assert!(is_above(panel.window, settings.handle), "baru diubah");
        panel.make_way(used, later);
        assert!(is_above(settings.handle, panel.window));
        panel.make_way(None, later);
        assert!(is_above(panel.window, settings.handle), "sudah ditutup");
    }
}
