//! Jendela tanpa bingkai yang melayang di atas aplikasi lain, di semua space.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSBackingStoreType, NSColor,
    NSMainMenuWindowLevel, NSPanel, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode,
    NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{NSRect, ns_string};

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

/// Menaruh panel tepat di belakang jendela itu. Tanpa jendela, panelnya kembali ke `level` di atas
/// menu bar, di depan semua jendela lain.
pub fn stay_behind(panel: &NSPanel, window: Option<&NSWindow>, level: isize) {
    if let Some(window) = window {
        panel.setLevel(window.level());
        panel.orderWindow_relativeTo(NSWindowOrderingMode::Below, window.windowNumber());
    } else {
        panel.setLevel(NSMainMenuWindowLevel + level);
        panel.orderFrontRegardless();
    }
}

/// Menyembunyikan panel dari rekaman dan tangkapan layar, atau menampilkannya lagi.
pub fn hide_in_recordings(panel: &NSPanel, hidden: bool) {
    panel.setSharingType(if hidden {
        NSWindowSharingType::None
    } else {
        NSWindowSharingType::ReadOnly
    });
}
