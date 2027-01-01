//! Mengenali aplikasi yang sedang memenuhi seluruh layar.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsWindowVisible,
    IsZoomed, WS_CAPTION,
};

/// Jendela desktop, yang ukurannya juga seluas layar.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// Jendela yang sedang aktif, bila memenuhi seluruh `screen`.
pub fn fullscreen(screen: RECT, own: HWND) -> Option<HWND> {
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
