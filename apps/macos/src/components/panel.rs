//! Jendela tanpa bingkai yang melayang di atas aplikasi lain, di semua space, dan urutannya terhadap
//! jendela lain milik aplikasi ini.

use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSBackingStoreType, NSColor,
    NSEvent, NSMainMenuWindowLevel, NSPanel, NSWindow, NSWindowCollectionBehavior, NSWindowLevel,
    NSWindowOrderingMode, NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, ns_string};

use notch_tail_core::utils::time::Brief;

/// Setelah pengaturannya diubah, panel tetap di depan jendela pengaturan selama ini.
const CHANGE_DURATION: Duration = Duration::from_secs(1);

/// Panel yang belum tampil dan tidak menerima klik. `level` adalah tingkatnya di atas menu bar.
pub fn floating_panel(mtm: MainThreadMarker, level: isize) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::ZERO,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: panel dimiliki oleh Retained, jadi jangan dilepas AppKit saat ditutup. Nama tampilan
    // adalah konstanta AppKit.
    unsafe {
        panel.setReleasedWhenClosed(false);
        panel.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref());
    }
    panel.setTitle(ns_string!("Notch Tail"));
    panel.setLevel(NSMainMenuWindowLevel + level);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setHidesOnDeactivate(false);
    panel.setCanHide(false);
    panel.setMovable(false);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setAllowsToolTipsWhenApplicationIsInactive(true);
    panel
}

/// Urutan sebuah jendela terhadap jendela lain milik aplikasi ini.
pub struct Order {
    /// Tingkatnya selama tidak mengalah.
    level: NSWindowLevel,
    /// Nomor jendela yang tidak boleh tertutup.
    behind: Cell<Option<isize>>,
    /// Pengaturannya baru saja diubah, jadi hasilnya harus terlihat.
    changed: Brief,
}

impl Order {
    pub fn new(level: NSWindowLevel) -> Self {
        Self {
            level,
            behind: Cell::default(),
            changed: Brief::default(),
        }
    }

    /// Urutan panel yang tingkatnya dihitung dari menu bar.
    pub fn above_menu_bar(level: isize) -> Self {
        Self::new(NSMainMenuWindowLevel + level)
    }

    /// Menampilkan jendelanya di depan. Bila harus mengalah, urutannya menyusul di tick berikutnya.
    pub fn show(&self, window: &NSWindow) {
        self.behind.take();
        window.setLevel(self.level);
        window.orderFrontRegardless();
    }

    /// Menaruhnya tepat di belakang jendela `other`. Tanpa `other`, jendelanya kembali ke depan.
    pub fn stay_behind(&self, window: &NSWindow, other: Option<&NSWindow>) {
        let number = other.map(|other| other.windowNumber());
        // Mengurutkan jendela yang tersembunyi akan menampilkannya lagi.
        if self.behind.get() == number || !window.isVisible() {
            return;
        }
        if let (Some(other), Some(number)) = (other, number) {
            window.setLevel(other.level());
            window.orderWindow_relativeTo(NSWindowOrderingMode::Below, number);
            self.behind.set(Some(number));
        } else {
            self.show(window);
        }
    }

    /// Pengaturannya baru saja diubah. Panelnya sebentar di depan, walaupun sedang mengalah.
    pub fn show_change(&self, now: Instant) {
        self.changed.start(CHANGE_DURATION, now);
    }

    /// Mengalah pada jendela aplikasi ini, supaya semua isinya bisa dilihat dan diklik. Mengembalikan
    /// `true` selama kursor berada di atas jendela itu.
    pub fn make_way(&self, panel: &NSPanel, window: Option<&NSWindow>, now: Instant) -> bool {
        // Slider yang masih digeser terus mengubah pengaturannya.
        if self.changed.is_active(now) && NSEvent::pressedMouseButtons() != 0 {
            self.show_change(now);
        }
        self.stay_behind(panel, window.filter(|_| !self.changed.is_active(now)));
        window.is_some_and(|window| has_cursor(window.frame()))
    }
}

/// Kursor berada di dalam `area`, dalam koordinat layar AppKit.
pub fn has_cursor(NSRect { origin, size }: NSRect) -> bool {
    let NSPoint { x, y } = NSEvent::mouseLocation();
    (origin.x..=origin.x + size.width).contains(&x)
        && (origin.y..=origin.y + size.height).contains(&y)
}

/// Menyembunyikan panel dari rekaman dan tangkapan layar, atau menampilkannya lagi.
pub fn hide_in_recordings(panel: &NSPanel, hidden: bool) {
    panel.setSharingType(if hidden {
        NSWindowSharingType::None
    } else {
        NSWindowSharingType::ReadOnly
    });
}
