//! Jendela transparan di atas semua jendela lain.

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::utils::window::{Handler, Window};

pub struct Panel {
    pub window: HWND,
    clickable: Cell<bool>,
    visible: Cell<bool>,
    /// Jendela yang tidak boleh tertutup panel ini.
    behind: Cell<Option<HWND>>,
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
            self.put_after(HWND_TOPMOST);
        }
    }

    /// Mengalah pada jendela itu: panelnya tepat di belakangnya. Tanpa jendela, panelnya kembali ke
    /// atas semua jendela lain.
    pub fn stay_behind(&self, window: Option<HWND>) {
        if self.behind.replace(window) != window {
            self.put_after(window.unwrap_or(HWND_TOPMOST));
        }
    }

    fn put_after(&self, other: HWND) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: jendelanya milik Panel ini. Gagal berarti urutannya tidak berubah.
        let _ = unsafe { SetWindowPos(self.window, Some(other), 0, 0, 0, 0, flags) };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `first` ada di atas `second`.
    fn is_above(first: HWND, second: HWND) -> bool {
        let below = |window: HWND| {
            // SAFETY: fungsinya hanya membaca urutan jendela.
            unsafe { GetWindow(window, GW_HWNDNEXT) }.ok()
        };
        let mut rest = std::iter::successors(Some(first), |window| below(*window));
        rest.any(|window| window == second)
    }

    fn panel() -> Panel {
        Panel::new(Box::new(|_, _, _| None)).unwrap()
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
        let panel = panel();
        let settings = Window::new(
            w!("Tes"),
            WS_POPUP,
            WINDOW_EX_STYLE::default(),
            Box::new(|_, _, _| None),
        );
        let settings = settings.unwrap();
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
}
