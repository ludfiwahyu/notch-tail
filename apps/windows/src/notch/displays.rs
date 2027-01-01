//! Layar tempat notch tampil.

use notch_tail_core::notch::geometry::{
    Point, Rect, Size, Spot, closed_size, largest_size, notch_size,
};
use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

use crate::settings::Settings;
use crate::utils::surface::Extent;

/// Piksel per inci di skala 100%.
const USUAL_DPI: f64 = 96.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Seluruh layar, dalam piksel.
    pub screen: RECT,
    /// Isi notch yang terbuka berada di bawah bagian seukuran ini.
    pub notch: Size,
    /// Notch yang tertutup, menurut pilihan pengguna.
    pub closed: Size,
    /// Letak notch di layar itu, menurut pilihan pengguna.
    pub spot: Spot,
    /// Letak jendelanya, dalam piksel.
    pub window: RECT,
    /// Piksel per poin.
    pub pixels: f64,
}

impl Place {
    /// `work` adalah layar tanpa taskbar-nya, dan `lyrics` tinggi lirik paling banyak. Ukuran
    /// jendela tetap untuk semua pengaturan lirik, supaya isinya tidak pernah bergeser.
    pub fn new(screen: RECT, work: RECT, dpi: u32, settings: &Settings, lyrics: f64) -> Self {
        let pixels = f64::from(dpi) / USUAL_DPI;
        let middle = middle(screen);
        let points = |length: i32| f64::from(length) / pixels;
        let whole = Size::new(
            points(screen.right - screen.left),
            points(screen.bottom - screen.top),
        );
        let free = Rect::new(
            points(work.left - middle),
            points(work.top - screen.top),
            points(work.right - work.left),
            points(work.bottom - work.top),
        );
        let real = notch_size(whole.width, (0.0, 0.0), 0.0, 0.0);
        let height = (settings.plain_height, settings.custom_plain_height);
        let closed = closed_size(real, false, 0.0, height);
        let notch = Size::new(real.width, real.height.max(closed.height));
        let spot = Spot::new(whole, free, closed, settings.spot(), pixels);
        let area = spot.window(largest_size(notch, lyrics));
        // Sisa pembagian yang sangat kecil tidak menambah satu piksel.
        let before = |length: f64| (length * pixels + 1e-6).floor() as i32;
        let after = |length: f64| (length * pixels - 1e-6).ceil() as i32;
        Self {
            screen,
            notch,
            closed,
            spot,
            window: RECT {
                left: (middle + before(area.x)).max(screen.left),
                top: screen.top + before(area.y),
                right: (middle + after(area.x + area.width)).min(screen.right),
                bottom: (screen.top + after(area.y + area.height)).min(screen.bottom),
            },
            pixels,
        }
    }

    /// Ukuran gambarnya. Titik asalnya di tengah tepi atas layar, seperti `Layout::at`.
    pub fn extent(&self) -> Extent {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.window;
        Extent {
            width: (right - left) as u32,
            height: (bottom - top) as u32,
            origin: (middle(self.screen) - left, self.screen.top - top),
            pixels: self.pixels,
        }
    }

    /// Titik yang dihitung dari tengah tepi atas layar menjadi piksel di layar.
    pub fn on_screen(&self, point: Point) -> (i32, i32) {
        (
            middle(self.screen) + (point.x * self.pixels).round() as i32,
            self.screen.top + (point.y * self.pixels).round() as i32,
        )
    }

    /// Kebalikan `on_screen`.
    pub fn locate(&self, point: POINT) -> Point {
        Point::new(
            f64::from(point.x - middle(self.screen)) / self.pixels,
            f64::from(point.y - self.screen.top) / self.pixels,
        )
    }
}

/// Tengah layar, yang tepat di batas piksel.
fn middle(screen: RECT) -> i32 {
    screen.left + (screen.right - screen.left) / 2
}

/// Layar yang terpasang: layar utama lebih dulu.
struct Screen {
    name: String,
    frame: RECT,
    /// Tanpa taskbar.
    work: RECT,
    dpi: u32,
    primary: bool,
}

/// Layar yang menampilkan notch menurut pengaturan. Kosong bila layar pilihannya dicabut.
pub fn places(settings: &Settings, lyrics: f64) -> Vec<Place> {
    let screens = screens();
    let place =
        |screen: &Screen| Place::new(screen.frame, screen.work, screen.dpi, settings, lyrics);
    if settings.all_displays {
        return screens.iter().map(place).collect();
    }
    let usual = || {
        let primary = screens.iter().find(|screen| screen.primary);
        primary.or_else(|| screens.first())
    };
    let screen = match &settings.display {
        None => usual(),
        Some(name) => screens
            .iter()
            .find(|screen| screen.name == *name)
            .or_else(|| settings.switch_display.then(usual).flatten()),
    };
    screen.map(place).into_iter().collect()
}

/// Nama setiap layar untuk `Settings::display`, dan keterangannya untuk pengguna. Nomornya sama seperti
/// di pengaturan Windows.
pub fn list(title: &str) -> Vec<(String, String)> {
    let describe = |Screen { name, frame, .. }: Screen| {
        let number = name.trim_start_matches(|letter: char| !letter.is_ascii_digit());
        let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
        let text = format!("{title} {number} ({width} × {height})");
        (name, text)
    };
    let mut list: Vec<_> = screens().into_iter().map(describe).collect();
    list.sort();
    list
}

/// Seluruh bagian sebuah layar, dalam piksel. Kosong bila layarnya sudah dicabut.
pub fn frame(monitor: HMONITOR) -> RECT {
    describe(monitor).map_or_else(RECT::default, |screen| screen.frame)
}

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` adalah alamat Vec di bawah, yang hidup selama fungsi ini dipanggil.
        let list = unsafe { &mut *(list.0 as *mut Vec<Screen>) };
        list.extend(describe(monitor));
        true.into()
    }
    let mut list: Vec<Screen> = Vec::new();
    // SAFETY: `add` hanya dipanggil selama fungsi ini berjalan.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize));
    }
    list
}

fn describe(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let (mut dpi, mut vertical) = (USUAL_DPI as u32, 0);
    // SAFETY: `cbSize` memberi tahu bahwa yang dikirim adalah MONITORINFOEXW.
    unsafe {
        let info = (&raw mut info).cast::<MONITORINFO>();
        if !GetMonitorInfoW(monitor, info).as_bool() {
            return None;
        }
        // Bila gagal, skalanya dianggap 100%.
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    }
    let length = info.szDevice.iter().position(|unit| *unit == 0);
    let name = &info.szDevice[..length.unwrap_or(info.szDevice.len())];
    Some(Screen {
        name: String::from_utf16_lossy(name),
        frame: info.monitorInfo.rcMonitor,
        work: info.monitorInfo.rcWork,
        dpi,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;
    use notch_tail_core::notch::geometry::{Below, Layout, Sides, window_size};

    fn screen(left: i32, top: i32, width: i32, height: i32) -> RECT {
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    #[test]
    fn the_window_stays_centred_at_any_scale() {
        let screens = [
            screen(0, 0, 2560, 1440),
            screen(-1920, 200, 1920, 1080),
            screen(2560, -900, 1366, 768),
        ];
        for frame in screens {
            for dpi in [96, 120, 144, 192] {
                let place = Place::new(frame, frame, dpi, &settings::defaults(), 200.0);
                let middle = f64::from(frame.left + frame.right) / 2.0;
                let window = place.window;
                assert_eq!(f64::from(window.left + window.right) / 2.0, middle);
                assert_eq!(window.top, frame.top, "menempel di tepi atas");
                let scale = f64::from(dpi) / 96.0;
                // Di layar yang sempit, jendelanya selebar layarnya.
                let width = (window_size(place.notch, 200.0).width * scale)
                    .min(f64::from(frame.right - frame.left));
                let extra = f64::from(window.right - window.left) - width;
                assert!((0.0..2.0).contains(&extra), "{dpi}: kelebihan {extra}");
                let corner = POINT {
                    x: frame.left + (frame.right - frame.left) / 2,
                    y: frame.top,
                };
                assert_eq!(place.locate(corner), Point::ZERO);
            }
        }
    }

    #[test]
    fn the_closed_notch_is_as_tall_as_the_user_wants() {
        let height = |height| {
            let settings = Settings {
                custom_plain_height: height,
                ..settings::defaults()
            };
            let frame = screen(0, 0, 1920, 1080);
            let place = Place::new(frame, frame, 96, &settings, 200.0);
            (place.closed.height, place.notch.height)
        };
        assert_eq!(height(32.0), (32.0, 32.0));
        assert_eq!(height(40.0), (40.0, 40.0));
        // Isi notch yang terbuka tetap punya tempat untuk header-nya.
        assert_eq!(height(16.0), (16.0, 24.0));
    }

    #[test]
    fn a_moved_notch_has_its_window_around_it() {
        // Layar di kiri layar utama, dengan taskbar di bawahnya.
        let frame = screen(-1920, 200, 1920, 1080);
        let work = screen(-1920, 200, 1920, 1032);
        for dpi in [96, 120, 144] {
            let place = |across, down| {
                let settings = Settings {
                    notch_x: across,
                    notch_y: down,
                    ..settings::defaults()
                };
                Place::new(frame, work, dpi, &settings, 100.0)
            };
            let usual = place(50.0, 0.0).window;
            let RECT { left, top, .. } = place(0.0, 0.0).window;
            assert_eq!((left, top), (frame.left, frame.top), "pojok kiri atas");
            let low = place(100.0, 100.0);
            let RECT {
                left, top, right, ..
            } = low.window;
            assert!(right == frame.right && left > usual.left && top > usual.top);
            // Bayangannya boleh di atas taskbar, tetapi notch-nya tidak.
            let closed = Layout::closed(low.closed, Sides::Empty, Below::Nothing);
            let at = low.spot.settle(closed).at;
            let (x, bottom) = low.on_screen(Point::new(at.x, at.y + closed.height));
            assert!(bottom <= work.bottom && bottom > work.bottom - 20);
            assert!(x < frame.right && x > frame.right - 300);
            // Gambar, mouse, dan jendelanya memakai titik yang sama.
            assert_eq!(low.locate(POINT { x, y: bottom }).y, at.y + closed.height);
            let origin = low.extent().origin;
            assert_eq!(
                (left + origin.0, top + origin.1),
                (-960, 200),
                "tengah tepi atas layar"
            );
        }
    }

    #[test]
    fn there_is_at_least_one_screen() {
        let mut settings = settings::defaults();
        let usual = places(&settings, 100.0);
        assert_eq!(usual.len(), 1);
        assert!(usual[0].pixels >= 1.0);
        // Layar yang dicabut diganti layar utama, kecuali pengguna tidak mau.
        settings.display = Some("tidak ada".into());
        assert_eq!(places(&settings, 100.0), usual);
        settings.switch_display = false;
        assert_eq!(places(&settings, 100.0), []);
        settings.all_displays = true;
        let all = places(&settings, 100.0);
        assert_eq!(all.len(), list("Layar").len());
        assert!(all.contains(&usual[0]));
        let (name, text) = &list("Layar")[0];
        assert!(name.starts_with(r"\\.\DISPLAY"), "{name}");
        assert!(text.starts_with("Layar 1 ("), "{text}");
    }
}
