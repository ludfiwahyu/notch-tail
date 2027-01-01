//! Mengenali aplikasi yang sedang memenuhi seluruh layar.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsWindowVisible,
    IsZoomed, WS_CAPTION,
};

use super::apps;
use crate::settings::Fullscreen;

const INTERVAL: Duration = Duration::from_millis(500);
/// Jendela desktop, yang ukurannya juga seluas layar.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// Aplikasi yang memenuhi satu layar, yang diperiksa berkala.
#[derive(Default)]
pub struct Cover {
    window: Option<HWND>,
    checked_at: Option<Instant>,
}

impl Cover {
    /// Aplikasi layar penuh di `screen` membuat jendela `own` harus menghilang. `player` adalah
    /// aplikasi yang memutar lagunya.
    pub fn hides(
        &mut self,
        screen: RECT,
        own: HWND,
        choice: Fullscreen,
        player: Option<&str>,
        now: Instant,
    ) -> bool {
        let recent = |checked_at| now - checked_at < INTERVAL;
        if !self.checked_at.is_some_and(recent) {
            self.window = fullscreen(screen, own);
            self.checked_at = Some(now);
        }
        let Some(window) = self.window else {
            return false;
        };
        match choice {
            Fullscreen::Always => true,
            Fullscreen::Never => false,
            Fullscreen::Player => player.is_some_and(|app| apps::belongs_to(window, app)),
        }
    }

    /// Ada aplikasi layar penuh, menurut pemeriksaan terakhir di `hides`.
    pub fn is_on(&self) -> bool {
        self.window.is_some()
    }

    /// Seolah-olah `window` memenuhi layarnya.
    #[cfg(test)]
    pub fn of(window: HWND) -> Self {
        Self {
            window: Some(window),
            checked_at: None,
        }
    }
}

/// Jendela yang sedang aktif, bila memenuhi seluruh `screen`.
fn fullscreen(screen: RECT, own: HWND) -> Option<HWND> {
    let mut frame = RECT::default();
    // SAFETY: handle yang sudah tidak berlaku hanya membuat fungsinya gagal.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || window == own || !IsWindowVisible(window).as_bool() {
            return None;
        }
        if GetWindowRect(window, &mut frame).is_err() || !covers(frame, screen) {
            return None;
        }
        // Dengan taskbar yang tersembunyi, jendela yang dimaksimalkan juga seluas layar.
        let captioned = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        if captioned && IsZoomed(window).as_bool() {
            return None;
        }
        (!DESKTOP.contains(&class(window).as_str())).then_some(window)
    }
}

fn covers(frame: RECT, screen: RECT) -> bool {
    frame.left <= screen.left
        && frame.top <= screen.top
        && frame.right >= screen.right
        && frame.bottom >= screen.bottom
}

fn class(window: HWND) -> String {
    let mut name = [0; 64];
    // SAFETY: panjang `name` ikut dikirim ke fungsinya.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn only_a_window_over_the_whole_screen_is_fullscreen() {
        let screen = rect(-1920, 0, 0, 1080);
        assert!(covers(screen, screen));
        assert!(covers(rect(-1928, -8, 8, 1088), screen));
        assert!(!covers(rect(-1920, 0, 0, 1032), screen), "ada taskbar");
        assert!(!covers(rect(0, 0, 1920, 1080), screen), "di layar lain");
    }
}
