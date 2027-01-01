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
            _owner: owner,
        })
    }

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
                Some(HWND_TOPMOST),
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOACTIVATE,
            )
        }
    }

    /// Kembali ke atas jendela lain yang juga selalu di atas.
    pub fn raise(&self) {
        // SAFETY: jendelanya milik Panel ini. Gagal berarti urutannya tidak berubah.
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn show(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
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
