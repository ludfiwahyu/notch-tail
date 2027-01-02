//! Jendela popup yang digambar sendiri: menu, dan pertanyaan sebelum sesuatu dihapus. Isinya disusun
//! di `core`.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use notch_tail_core::components::sheet::{Item, Pick, Sheet};
use notch_tail_core::notch::geometry::{Point, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, ValidateRect,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use super::brush::Brush;
use super::card::{self, SHADOW};
use super::key;
use crate::utils::animation::{Animated, Curve, reduce_motion};
use crate::utils::drawing::Writer;
use crate::utils::palette::Palette;
use crate::utils::surface::{Extent, Surface};
use crate::utils::theme;
use crate::utils::window::{self, Handler, USUAL_DPI, WHEEL_STEP, Window, corner};

/// Jarak popup dari tepi layar, dalam poin.
const EDGE: f64 = 8.0;
const APPEARING: Curve = Curve::Ease(Duration::from_millis(120));
/// Popup naik sejauh ini saat muncul.
const RISE: f64 = 8.0;

/// Tempat popup dibuka, dalam piksel layar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Salah satu sudutnya di titik ini.
    Corner(i32, i32),
    /// Tengah tepi atasnya di titik ini.
    Top(i32, i32),
    /// Di tengah `middle`, dengan tepi atas di `below`. Bila tidak muat, tepi bawahnya di `above`.
    Beside { middle: i32, above: i32, below: i32 },
}

pub struct Popup<C> {
    window: Window,
    writer: Writer,
    /// Yang sedang tampil. `None` selama tertutup.
    shown: RefCell<Option<Shown<C>>>,
    /// Permukaan dan ukurannya. `None` bila harus dibuat ulang.
    surface: RefCell<Option<(Surface, Extent)>>,
    /// Windows akan memberi tahu saat mouse keluar dari jendelanya.
    tracking: Cell<bool>,
}

struct Shown<C> {
    sheet: Sheet<C>,
    place: Place,
    /// Layar tanpa taskbar-nya, dan piksel per poin di sana.
    work: RECT,
    pixels: f64,
    palette: Palette,
    /// Dari 0 saat baru dibuka, sampai 1.
    opacity: Animated<f64>,
    /// Jendela yang dipakai pengguna sebelum popup dibuka.
    previous: HWND,
}

impl<C: Clone + PartialEq> Popup<C> {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
        Ok(Self {
            window: Window::new(w!("Notch Tail"), WS_POPUP, style, handler)?,
            writer: Writer::new()?,
            shown: RefCell::new(None),
            surface: RefCell::default(),
            tracking: Cell::default(),
        })
    }

    pub fn is_open(&self) -> bool {
        // Sedang diubah berarti sedang terbuka.
        self.shown
            .try_borrow()
            .map_or(true, |shown| shown.is_some())
    }

    pub fn open(&self, items: Vec<Item<C>>, place: Place) -> Result<()> {
        self.close();
        let now = Instant::now();
        let (x, y) = match place {
            Place::Corner(x, y) | Place::Top(x, y) => (x, y),
            Place::Beside {
                middle,
                above,
                below,
            } => (middle, (above + below) / 2),
        };
        // SAFETY: tanpa syarat. Selalu ada layar yang terdekat.
        let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let (work, dpi) = window::workspace(monitor)?;
        let pixels = f64::from(dpi) / USUAL_DPI;
        let tallest = f64::from(work.bottom - work.top) / pixels - 2.0 * EDGE;
        let mut opacity = Animated::new(0.0, now);
        opacity.go(1.0, APPEARING.when(!reduce_motion()), now);
        self.shown.replace(Some(Shown {
            sheet: Sheet::new(&self.writer, items, tallest),
            place,
            work,
            pixels,
            palette: Palette::new(theme::read()),
            opacity,
            // SAFETY: tanpa syarat.
            previous: unsafe { GetForegroundWindow() },
        }));
        self.arrange(now);
        // SAFETY: jendelanya milik struct ini. Tanpa fokus, klik di tempat lain diurus `watch`.
        unsafe {
            let _ = ShowWindow(self.window.handle, SW_SHOWNA);
            let _ = SetForegroundWindow(self.window.handle);
        }
        Ok(())
    }

    /// Mengganti isinya selagi terbuka.
    pub fn refresh(&self, items: Vec<Item<C>>) {
        let now = Instant::now();
        let changed = match self.shown.try_borrow_mut().as_deref_mut() {
            Ok(Some(shown)) => {
                let animated = !reduce_motion();
                shown.sheet.refresh(&self.writer, items, animated, now)
            }
            _ => false,
        };
        if changed {
            self.arrange(now);
        }
    }

    pub fn close(&self) {
        let shown = self.shown.try_borrow_mut();
        let Some(Shown { previous, .. }) = shown.ok().and_then(|mut shown| shown.take()) else {
            return;
        };
        let handle = self.window.handle;
        // SAFETY: jendelanya milik struct ini. Gagal berarti jendela sebelumnya sudah tidak ada.
        unsafe {
            if GetForegroundWindow() == handle && !previous.is_invalid() {
                let _ = SetForegroundWindow(previous);
            }
            let _ = ShowWindow(handle, SW_HIDE);
        }
        self.surface.take();
        self.tracking.set(false);
    }

    /// Kembali ke atas jendela lain yang juga selalu di atas.
    pub fn raise(&self) {
        let (top, flags) = (Some(HWND_TOPMOST), SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        // SAFETY: jendelanya milik struct ini. Gagal berarti urutannya tidak berubah.
        let _ = unsafe { SetWindowPos(self.window.handle, top, 0, 0, 0, 0, flags) };
    }

    /// Dipanggil berkala. Menutup popup yang tidak mendapat fokus saat pengguna mengeklik di tempat
    /// lain. Popup yang punya fokus diberi tahu Windows.
    pub fn watch(&self) {
        if !self.is_open() {
            return;
        }
        let handle = self.window.handle;
        let mut cursor = POINT::default();
        // SAFETY: `cursor` hidup selama ditulis.
        let elsewhere = unsafe {
            let down = |key: VIRTUAL_KEY| GetAsyncKeyState(i32::from(key.0)) < 0;
            (down(VK_LBUTTON) || down(VK_RBUTTON))
                && GetForegroundWindow() != handle
                && GetCursorPos(&mut cursor).is_ok()
                && WindowFromPoint(cursor) != handle
        };
        if elsewhere {
            self.close();
        }
    }

    /// Menangani pesan jendelanya, dan mengembalikan yang dipilih pengguna. Tanpa hasil berarti
    /// pesannya diteruskan ke Windows.
    pub fn receive(
        &self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<C>) {
        let handled = Some(LRESULT(0));
        let point = || self.point(lparam);
        let pick = match message {
            WM_PAINT => {
                // SAFETY: jendelanya milik struct ini.
                let _ = unsafe { ValidateRect(Some(self.window.handle), None) };
                self.draw(Instant::now());
                return (handled, None);
            }
            WM_ERASEBKGND => return (Some(LRESULT(1)), None),
            // Ukurannya sudah dihitung untuk layar tujuannya.
            WM_DPICHANGED => return (handled, None),
            WM_ACTIVATE if u32::from(wparam.0 as u16) == WA_INACTIVE => {
                self.close();
                return (handled, None);
            }
            WM_CLOSE | WM_DISPLAYCHANGE => {
                self.close();
                return (handled, None);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => self.change(|sheet| sheet.press(point())),
            WM_LBUTTONUP | WM_RBUTTONUP => self.change(|sheet| sheet.release(point())),
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    self.window.notify_leave();
                }
                self.change(|sheet| {
                    sheet.moved(point());
                    None
                })
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.change(|sheet| {
                    sheet.left();
                    None
                })
            }
            WM_MOUSEWHEEL => self.change(|sheet| {
                sheet.wheel(-window::notches(wparam) * WHEEL_STEP);
                None
            }),
            WM_KEYDOWN => match key(VIRTUAL_KEY(wparam.0 as u16), window::is_down(VK_SHIFT)) {
                Some(key) => self.change(|sheet| sheet.key(key)),
                None => return (None, None),
            },
            _ => return (None, None),
        };
        let Some(Pick { choice, closes }) = pick else {
            return (handled, None);
        };
        if closes {
            self.close();
        }
        (handled, choice)
    }

    fn change(&self, change: impl FnOnce(&mut Sheet<C>) -> Option<Pick<C>>) -> Option<Pick<C>> {
        let mut shown = self.shown.try_borrow_mut().ok()?;
        let pick = change(&mut shown.as_mut()?.sheet);
        // SAFETY: jendelanya milik struct ini. Gambarnya dibuat saat WM_PAINT berikutnya.
        let _ = unsafe { InvalidateRect(Some(self.window.handle), None, false) };
        pick
    }

    /// Titik di dalam popup dari sebuah pesan mouse.
    fn point(&self, lparam: LPARAM) -> Point {
        let (x, y) = corner(lparam);
        let pixels = self.extent().map_or(1.0, |extent| extent.pixels);
        Point::new(
            f64::from(x) / pixels - SHADOW,
            f64::from(y) / pixels - SHADOW,
        )
    }
}

impl<C: Clone + PartialEq> Popup<C> {
    pub fn is_moving(&self, now: Instant) -> bool {
        let shown = self.shown.try_borrow();
        shown.is_ok_and(|shown| {
            let moving =
                |shown: &Shown<C>| shown.opacity.is_moving(now) || shown.sheet.is_moving(now);
            shown.as_ref().is_some_and(moving)
        })
    }

    /// Menaruh jendelanya sesuai ukuran isinya, lalu menggambarnya.
    fn arrange(&self, now: Instant) {
        let area = self.shown.borrow().as_ref().map(|shown| {
            let size = shown.sheet.size();
            let whole = |points: f64| (points * shown.pixels).round() as i32;
            let size = (whole(size.width), whole(size.height));
            let (x, y) = fit(shown.place, shown.work, size, whole(EDGE));
            (x - whole(SHADOW), y - whole(SHADOW))
        });
        let (Some((x, y)), Some(Extent { width, height, .. })) = (area, self.extent()) else {
            return;
        };
        // SAFETY: jendelanya milik struct ini. Gagal berarti letaknya tidak berubah.
        unsafe {
            let (width, height) = (width as i32, height as i32);
            let top = Some(HWND_TOPMOST);
            let _ = SetWindowPos(self.window.handle, top, x, y, width, height, SWP_NOACTIVATE);
        }
        self.draw(now);
    }

    /// Ukuran jendelanya, termasuk tempat bayangannya.
    fn extent(&self) -> Option<Extent> {
        let shown = self.shown.try_borrow().ok()?;
        let Shown { sheet, pixels, .. } = shown.as_ref()?;
        let whole = |points: f64| ((points + 2.0 * SHADOW) * pixels).ceil() as u32;
        Some(Extent {
            width: whole(sheet.size().width),
            height: whole(sheet.size().height),
            origin: (0, 0),
            pixels: *pixels,
        })
    }

    /// Menggambar satu frame, dan menunggu giliran layarnya.
    pub fn draw(&self, now: Instant) {
        if let Err(error) = self.try_draw(now) {
            eprintln!("gambar popup dibuat ulang: {error}");
            self.surface.take();
        }
    }

    fn try_draw(&self, now: Instant) -> Result<()> {
        let (Some(extent), Ok(mut slot)) = (self.extent(), self.surface.try_borrow_mut()) else {
            return Ok(());
        };
        match &mut *slot {
            Some((_, old)) if *old == extent => {}
            Some((surface, old)) => {
                surface.resize(&extent)?;
                *old = extent;
            }
            None => *slot = Some((Surface::new(self.window.handle, &extent)?, extent)),
        }
        let shown = self.shown.borrow();
        let (Some((surface, _)), Some(shown)) = (&*slot, &*shown) else {
            return Ok(());
        };
        let Shown {
            sheet,
            palette,
            opacity,
            ..
        } = shown;
        surface.draw(|canvas| {
            let brush = Brush {
                canvas,
                writer: &self.writer,
            };
            draw(&brush, sheet, palette, opacity.at(now), now)
        })
    }
}

/// Popup beserta bayangannya, di jendela yang `SHADOW` lebih luas di semua sisi.
fn draw<C: Clone + PartialEq>(
    brush: &Brush,
    sheet: &Sheet<C>,
    palette: &Palette,
    opacity: f64,
    now: Instant,
) -> Result<()> {
    let origin = Point::new(SHADOW, SHADOW + (1.0 - opacity) * RISE);
    let size = sheet.size();
    let area = Rect::new(origin.x, origin.y, size.width, size.height);
    card::shadow(brush.canvas, area, opacity)?;
    brush.canvas.faded(opacity, |canvas| {
        card::fill(canvas, palette, area);
        sheet.draw(brush, palette, origin, now);
        Ok(())
    })
}

/// Sudut kiri atas popup seluas `(width, height)`, yang seluruhnya ada di `work` dan paling dekat
/// `edge` dari tepinya.
fn fit(place: Place, work: RECT, (width, height): (i32, i32), edge: i32) -> (i32, i32) {
    let (left, top) = (work.left + edge, work.top + edge);
    let (right, bottom) = (work.right - edge - width, work.bottom - edge - height);
    let (x, y) = match place {
        // Dibuka ke kanan bawah, atau ke arah sebaliknya bila tidak muat.
        Place::Corner(x, y) => (
            if x <= right { x } else { x - width },
            if y <= bottom { y } else { y - height },
        ),
        Place::Top(x, y) => (x - width / 2, y),
        Place::Beside {
            middle,
            above,
            below,
        } => {
            let fits = below <= bottom || above - height < top;
            (
                middle - width / 2,
                if fits { below } else { above - height },
            )
        }
    };
    (x.min(right).max(left), y.min(bottom).max(top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::features::shelf::actions::PLATFORM;
    use crate::notch::pictures::{bmp, folder};
    use crate::settings::{Color, Language, Settings};
    use crate::utils::drawing::Paint;
    use notch_tail_core::app::menu::{self, Choice};
    use notch_tail_core::features::shelf::conversion::{Change, Form, Format};
    use notch_tail_core::features::shelf::menu::Chosen;
    use notch_tail_core::features::update::{Status, Version};
    use notch_tail_core::notch::geometry::Size;
    use notch_tail_core::utils::palette::Theme;
    use windows::core::init_mta;

    const WORK: RECT = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    const SIZE: (i32, i32) = (300, 400);

    #[test]
    fn a_menu_opens_away_from_the_edges() {
        let at = |x, y| fit(Place::Corner(x, y), WORK, SIZE, 8);
        assert_eq!(at(-1000, 100), (-1000, 100), "ke kanan bawah");
        assert_eq!(at(-100, 100), (-400, 100), "ke kiri");
        assert_eq!(at(-1000, 900), (-1000, 500), "ke atas");
        // Ikon tray ada di taskbar, di luar daerah kerja.
        assert_eq!(at(-50, 1060), (-350, 632));
        assert_eq!(at(-1920, 0), (-1912, 8));
    }

    #[test]
    fn a_question_opens_below_the_notch() {
        let at = |x, y| fit(Place::Top(x, y), WORK, SIZE, 8);
        assert_eq!(at(-960, 200), (-1110, 200));
        assert_eq!(at(-960, 900), (-1110, 632), "tetap di layar");

        let beside = |above, below| {
            let place = Place::Beside {
                middle: -960,
                above,
                below,
            };
            fit(place, WORK, SIZE, 8)
        };
        assert_eq!(beside(-12, 200), (-1110, 200), "di bawah notch");
        assert_eq!(beside(900, 1030), (-1110, 500), "di atas notch");
        assert_eq!(beside(300, 700), (-1110, 632), "tidak muat di keduanya");
    }

    fn menu(language: Language, update: &Status) -> Vec<menu::Item> {
        let settings = Settings {
            language,
            offset_ms: -300,
            ..Settings::default()
        };
        let text = language.strings();
        menu::items(menu::Facts {
            settings: &settings,
            status: vec![
                "晴天 — 周杰倫".into(),
                format!("{} LRCLIB", text.lyrics_from),
            ],
            has_song: true,
            opens_at_login: false,
            update,
            updatable: true,
            portable: false,
        })
    }

    #[test]
    fn a_menu_fits_a_small_screen_without_scrolling() {
        let writer = Writer::new().unwrap();
        for language in Language::ALL {
            for update in [Status::Idle, Status::Ready(Version(0, 12, 345))] {
                let sheet = Sheet::new(&writer, menu(language, &update), f64::MAX);
                let Size { width, height } = sheet.size();
                // Layar 1920 × 1080 dengan skala 150%, tanpa taskbar.
                assert!(height <= 672.0 - 2.0 * EDGE, "{height}");
                assert!(width < 360.0, "ada nama yang terpotong: {width}");
            }
        }
    }

    /// Cek manual: melihat hasil gambarnya.
    /// `cargo test -p notch-tail-windows save_popups -- --ignored --nocapture`
    #[test]
    #[ignore = "hanya menyimpan gambar untuk dilihat"]
    fn save_popups() {
        init_mta().unwrap();
        let writer = Writer::new().unwrap();
        let language = Language::Indonesian;
        let question = menu::discard_question(language.strings());
        let unsaved = menu::unsaved_question(language.strings());
        let picture = Chosen {
            items: 1,
            files: 1,
            images: 1,
            opens: true,
        };
        let shelf = menu::shelf(picture, &PLATFORM, language.strings());
        let mut form = Form::new("Foto liburan di pantai.jpg".into(), Format::ALL.into());
        form.change(Change::Format(Format::Jpeg));
        form.change(Change::Smaller);
        let form = form.items(language.strings(), Choice::Convert);
        let failure = menu::failure(language.strings().shelf_failures[1]);
        for (name, dark, pixels) in [("gelap", true, 1.0), ("terang", false, 1.5)] {
            let palette = Palette::new(Theme {
                dark,
                accent: Color(0, 120, 212),
            });
            for (kind, items, keys) in [
                ("menu", menu(language, &Status::UpToDate), 4),
                (
                    "menu-inggris",
                    menu(Language::English, &Status::Checking),
                    7,
                ),
                ("pertanyaan", question.clone(), 0),
                ("belum-disimpan", unsaved.clone(), 0),
                ("rak", shelf.clone(), 1),
                ("ubah-format", form.clone(), 0),
                ("gagal", failure.clone(), 0),
            ] {
                let mut sheet = Sheet::new(&writer, items, 1_000.0);
                for _ in 0..keys {
                    sheet.key(notch_tail_core::components::Key::Down);
                }
                let Size { width, height } = sheet.size();
                let whole = |points: f64| ((points + 2.0 * SHADOW) * pixels) as u32;
                let extent = Extent {
                    width: whole(width),
                    height: whole(height),
                    origin: (0, 0),
                    pixels,
                };
                let style = WS_EX_NOREDIRECTIONBITMAP;
                let handler = Box::new(|_, _, _| None);
                let window = Window::new(w!("x"), WS_POPUP, style, handler).unwrap();
                let surface = Surface::new(window.handle, &extent).unwrap();
                let drawn = surface.picture(|canvas| {
                    let back = Rect::new(0.0, 0.0, 1_000.0, 1_000.0);
                    canvas.rounded(back, 0.0, Paint::gray(if dark { 0.25 } else { 0.8 }, 1.0));
                    let brush = Brush {
                        canvas,
                        writer: &writer,
                    };
                    draw(&brush, &sheet, &palette, 1.0, Instant::now())
                });
                let (pixels, width) = drawn.unwrap();
                let path = folder().join(format!("popup-{kind}-{name}.bmp"));
                fs::write(path, bmp(&pixels, width)).unwrap();
            }
        }
    }

    #[test]
    fn a_popup_taller_than_the_screen_starts_at_the_top() {
        let place = Place::Corner(-1000, 700);
        assert_eq!(fit(place, WORK, (300, 1030), 8), (-1000, 8));
    }
}
