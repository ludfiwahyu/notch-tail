//! Mengenali aplikasi yang sedang dipakai di sebuah layar: permainan, atau yang memenuhi layarnya.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsWindowVisible,
    IsZoomed, WS_CAPTION,
};

use super::{apps, games};
use crate::settings::{Front, Fullscreen};

const INTERVAL: Duration = Duration::from_millis(500);
/// Jendela desktop, yang ukurannya juga seluas layar.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// Aplikasi yang sedang dipakai di satu layar, yang diperiksa berkala.
#[derive(Default)]
pub struct Cover {
    window: Option<HWND>,
    front: Front,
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
            self.check(screen, own);
            self.checked_at = Some(now);
        }
        let Some(window) = self.window.filter(|_| self.front.covers) else {
            return false;
        };
        match choice {
            Fullscreen::Always => true,
            Fullscreen::Never => false,
            Fullscreen::Player => player.is_some_and(|app| apps::belongs_to(window, app)),
        }
    }

    /// Keadaan aplikasinya, menurut pemeriksaan terakhir di `hides`.
    pub fn front(&self) -> Front {
        self.front
    }

    fn check(&mut self, screen: RECT, own: HWND) {
        let (used, old) = (used(screen, own), self.window);
        self.window = used.map(|(window, _)| window);
        self.front = used.map_or_else(Front::default, |(window, covers)| Front {
            covers,
            // Jendela yang sama tetap milik program yang sama.
            game: if old == Some(window) {
                self.front.game
            } else {
                apps::path(window).is_some_and(|program| games::is_game(&program))
            },
        });
    }

    /// Seolah-olah aplikasi yang dipakai selalu seperti itu.
    #[cfg(test)]
    pub fn over(front: Front) -> Self {
        Self {
            window: Some(HWND::default()),
            front,
            // Selalu dianggap baru saja diperiksa.
            checked_at: Some(Instant::now() + Duration::from_secs(60 * 60)),
        }
    }
}

/// Jendela yang sedang aktif, bila terlihat di `screen`, dan apakah memenuhi seluruh layarnya.
fn used(screen: RECT, own: HWND) -> Option<(HWND, bool)> {
    let mut frame = RECT::default();
    // SAFETY: handle yang sudah tidak berlaku hanya membuat fungsinya gagal.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || window == own || !IsWindowVisible(window).as_bool() {
            return None;
        }
        if GetWindowRect(window, &mut frame).is_err() || !touches(frame, screen) {
            return None;
        }
        // Dengan taskbar yang tersembunyi, jendela yang dimaksimalkan juga seluas layar.
        let captioned = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let maximized = captioned && IsZoomed(window).as_bool();
        let used = !DESKTOP.contains(&class(window).as_str());
        used.then(|| (window, covers(frame, screen) && !maximized))
    }
}

/// Sebagian jendelanya ada di layar itu.
fn touches(frame: RECT, screen: RECT) -> bool {
    frame.left < screen.right
        && frame.right > screen.left
        && frame.top < screen.bottom
        && frame.bottom > screen.top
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

    #[test]
    fn a_window_on_another_screen_is_not_used_here() {
        let screen = rect(-1920, 0, 0, 1080);
        assert!(touches(rect(-1500, 200, -700, 900), screen));
        assert!(touches(rect(-100, 200, 900, 900), screen), "di dua layar");
        assert!(!touches(rect(0, 0, 1920, 1080), screen));
    }
}
