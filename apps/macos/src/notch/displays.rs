//! Layar tempat notch tampil.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_foundation::{NSNumber, NSPoint, NSRect, NSSize, ns_string};

use crate::notch::geometry::{
    Point, Rect, Size, Spot, closed_size, largest_size, notch_size, stage_origin, window_frame,
    window_size,
};
use crate::notch::tallest_lyrics;
use crate::settings::Settings;

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *mut CFUUID;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// UUID layarnya, yang tetap sama setelah layarnya dicabut dan dipasang lagi.
    pub id: String,
    pub screen: NSRect,
    /// Ukuran notch asli, atau notch tiruan di layar yang tidak punya. Isi notch yang terbuka
    /// berada di bawahnya.
    pub notch: Size,
    /// Notch yang tertutup, menurut pilihan pengguna.
    pub closed: Size,
    /// Notch-nya menutupi notch asli.
    pub has_notch: bool,
    /// Letak notch di layar itu, menurut pilihan pengguna.
    pub spot: Spot,
    pub window: NSRect,
    /// Ukuran view yang memuat semua isi notch, dengan notch di tengah atasnya.
    pub stage: NSSize,
    /// Piksel per poin.
    pub pixels: f64,
}

impl Place {
    fn new(screen: &NSScreen, settings: &Settings) -> Self {
        let (frame, visible) = (screen.frame(), screen.visibleFrame());
        let sides = (
            screen.auxiliaryTopLeftArea().size.width,
            screen.auxiliaryTopRightArea().size.width,
        );
        let top = |rect: NSRect| rect.origin.y + rect.size.height;
        let menu_bar = top(frame) - top(visible);
        // Di tempat lain, notch-nya sama seperti di layar yang tidak punya notch asli.
        let inset = if settings.is_notch_moved() {
            0.0
        } else {
            screen.safeAreaInsets().top
        };
        let has_notch = inset > 0.0;
        let real = notch_size(frame.size.width, sides, inset, menu_bar);
        let height = if has_notch {
            (settings.notch_height, settings.custom_height)
        } else {
            (settings.plain_height, settings.custom_plain_height)
        };
        let closed = closed_size(real, has_notch, menu_bar, height);
        let notch = Size::new(real.width, real.height.max(closed.height));
        let size = Size::new(frame.size.width, frame.size.height);
        // Tanpa menu bar dan Dock.
        let free = Rect::new(
            visible.origin.x - frame.origin.x - size.width / 2.0,
            menu_bar,
            visible.size.width,
            visible.size.height,
        );
        let pixels = screen.backingScaleFactor();
        let spot = Spot::new(size, free, closed, settings.spot(), pixels);
        // Ukurannya tetap untuk semua pengaturan lirik, supaya isinya tidak pernah bergeser.
        let lyrics = tallest_lyrics();
        let Size { width, height } = window_size(notch, lyrics);
        Self {
            id: uuid(screen).unwrap_or_default(),
            screen: frame,
            notch,
            closed,
            has_notch,
            spot,
            window: window_frame(frame, spot.window(largest_size(notch, lyrics))),
            stage: NSSize::new(width, height),
            pixels,
        }
    }

    /// Letak panggungnya di jendela, selama notch-nya di `at`.
    pub fn stage_origin(&self, at: Point) -> NSPoint {
        stage_origin(self.screen, self.window, self.stage, at)
    }
}

/// Layar yang menampilkan notch menurut pengaturan. Kosong bila layar pilihannya dicabut.
pub fn places(mtm: MainThreadMarker, settings: &Settings) -> Vec<Place> {
    let screens = NSScreen::screens(mtm);
    if settings.all_displays {
        return screens
            .iter()
            .map(|screen| Place::new(&screen, settings))
            .collect();
    }
    let usual = || {
        let mut screens = screens.iter();
        screens
            .find(|screen| screen.safeAreaInsets().top > 0.0)
            .or_else(|| NSScreen::screens(mtm).firstObject())
    };
    let screen = match &settings.display {
        None => usual(),
        Some(id) => screens
            .iter()
            .find(|screen| uuid(screen).as_ref() == Some(id))
            .or_else(|| settings.switch_display.then(usual).flatten()),
    };
    screen
        .map(|screen| Place::new(&screen, settings))
        .into_iter()
        .collect()
}

/// UUID dan nama setiap layar yang terpasang.
pub fn list(mtm: MainThreadMarker) -> Vec<(String, String)> {
    NSScreen::screens(mtm)
        .iter()
        .filter_map(|screen| Some((uuid(&screen)?, screen.localizedName().to_string())))
        .collect()
}

/// UUID layar yang memuat titik itu.
pub fn at(mtm: MainThreadMarker, NSPoint { x, y }: NSPoint) -> Option<String> {
    let screen = NSScreen::screens(mtm).iter().find(|screen| {
        let NSRect { origin, size } = screen.frame();
        (origin.x..=origin.x + size.width).contains(&x)
            && (origin.y..=origin.y + size.height).contains(&y)
    });
    screen.and_then(|screen| uuid(&screen))
}

/// UUID layar yang sedang dipakai, yaitu tempat jendela yang menerima ketikan.
pub fn used(mtm: MainThreadMarker) -> Option<String> {
    uuid(&*NSScreen::mainScreen(mtm)?)
}

fn uuid(screen: &NSScreen) -> Option<String> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    let number: Retained<NSNumber> = number.downcast().ok()?;
    // SAFETY: fungsinya mengembalikan objek baru, atau null untuk layar yang tidak dikenal.
    let uuid = unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(number.as_u32());
        CFRetained::from_raw(std::ptr::NonNull::new(uuid)?)
    };
    CFUUID::new_string(None, Some(&uuid)).map(|uuid| uuid.to_string())
}
