//! Baris di samping notch asli saat notch terbuka: tab, tombol lirik dan pengaturan, dan baterai.

use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSEvent, NSFont, NSFontWeightRegular, NSFontWeightSemibold, NSImageView,
    NSLayoutAttribute, NSPopover, NSPopoverBehavior, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSViewController,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSRectEdge, NSSize, NSString};
use objc2_quartz_core::CALayer;

use crate::components::button::{IconButton, Ink, Look};
use crate::features::battery::{self, Battery};
use crate::notch::geometry::{self, InWindow, Point, Rect, Size, Tab, pad};
use crate::settings::Settings;
use crate::utils::animation::{SMOOTH, animate, change};
use crate::utils::drawing::symbol;
use notch_tail_core::features::music::sync::Lyrics;
use notch_tail_core::strings::Strings;

/// Jendela kecil baterai menutup setelah kursor pergi selama ini.
const POPOVER_DELAY: Duration = Duration::from_millis(350);
const TAB_ICONS: [&str; 2] = ["house.fill", "tray.fill"];

pub struct HeaderView {
    tabs: [Retained<IconButton>; 2],
    /// Latar tab yang dipilih.
    capsule: Retained<CALayer>,
    gear: Retained<IconButton>,
    mirror: Retained<IconButton>,
    refetch: Retained<IconButton>,
    battery: Retained<IconButton>,
    popover: Retained<NSPopover>,
    left_popover: Cell<Option<Instant>>,
    parts: Cell<geometry::Header>,
    window: Cell<NSSize>,
    tab: Cell<Option<Tab>>,
    /// Latar tab dan latar tombolnya, di tema yang hanya gelap di belakang objek.
    pads: Cell<[Option<Rect>; 2]>,
    /// Baterai yang sedang digambar, serta apakah persentase dan ikon dayanya tampil.
    drawn: Cell<Option<(Battery, (bool, bool))>>,
}

impl HeaderView {
    /// `layers` adalah layer di belakang tombol-tombolnya.
    pub fn new(parent: &NSView, layers: &CALayer) -> Self {
        let capsule = CALayer::new();
        capsule.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.14).CGColor()));
        layers.addSublayer(&capsule);
        let popover = NSPopover::new(parent.mtm());
        popover.setBehavior(NSPopoverBehavior::Transient);
        Self {
            tabs: [
                IconButton::new(parent, sel!(showPlayer:)),
                IconButton::new(parent, sel!(showShelf:)),
            ],
            capsule,
            gear: IconButton::new(parent, sel!(openSettings:)),
            mirror: IconButton::new(parent, sel!(toggleMirror:)),
            refetch: IconButton::new(parent, sel!(refetchLyrics:)),
            battery: IconButton::new(parent, sel!(showBattery:)),
            popover,
            left_popover: Cell::default(),
            parts: Cell::new(geometry::Header::new(Size::ZERO)),
            window: Cell::default(),
            tab: Cell::default(),
            pads: Cell::default(),
            drawn: Cell::default(),
        }
    }

    pub fn place(&self, notch: Size, window: NSSize) {
        let parts = geometry::Header::new(notch);
        self.parts.set(parts);
        self.window.set(window);
        self.tab.take();
        self.drawn.take();
        for (button, rect) in self.tabs.iter().zip(parts.tabs) {
            button.setFrame(rect.in_window(window));
        }
    }

    /// Dipanggil tiap tick selama notch terbuka. `lyrics` kosong bila tidak ada lagu, dan `hud`
    /// menggantikan tombol-tombol di kanan.
    #[expect(clippy::too_many_arguments)]
    pub fn show(
        &self,
        text: &'static Strings,
        settings: &Settings,
        tab: Tab,
        lyrics: Option<Lyrics>,
        battery: Option<Battery>,
        mouse: Point,
        tabs: bool,
        hud: bool,
    ) {
        let battery = battery.filter(|_| settings.battery);
        let parts = self.parts.get();
        let parts = parts.with(battery.is_some(), settings.gear, settings.mirror);
        let window = self.window.get();
        change(None, || self.capsule.setHidden(!tabs));
        for (index, button) in self.tabs.iter().enumerate() {
            button.setHidden(!tabs);
            let ink = if index == tab as usize {
                Ink::White
            } else {
                Ink::Gray
            };
            let look = Look {
                ink,
                ..Look::new(TAB_ICONS[index], text.tabs[index])
            };
            button.show(look, false);
        }
        let old = self.tab.replace(Some(tab));
        if old != Some(tab) {
            let frame = parts.tabs[tab as usize].in_window(window);
            let spring = old.is_some().then_some(SMOOTH);
            animate(&self.capsule, &["position"], spring, || {
                self.capsule.setFrame(frame);
                self.capsule.setCornerRadius(frame.size.height / 2.0);
            });
        }

        self.gear.setHidden(hud || !settings.gear);
        let gear = Look::new("gearshape", text.settings.trim_end_matches('…'));
        self.gear.setFrame(parts.gear.in_window(window));
        self.gear.show(gear, parts.gear.contains(mouse));

        self.mirror.setHidden(hud || !settings.mirror);
        let mirror = Look::new("web.camera", text.mirror);
        self.mirror.setFrame(parts.mirror.in_window(window));
        self.mirror.show(mirror, parts.mirror.contains(mouse));

        let lyrics = lyrics.filter(|_| tab == Tab::Player);
        self.refetch.setHidden(hud || lyrics.is_none());
        let refetch = Look {
            // Abu-abu selama liriknya sedang dicari.
            ink: if lyrics == Some(Lyrics::Searching) {
                Ink::Gray
            } else {
                Ink::White
            },
            ..Look::new("arrow.clockwise", text.refetch_lyrics)
        };
        self.refetch.setFrame(parts.refetch.in_window(window));
        self.refetch.show(refetch, parts.refetch.contains(mouse));

        self.battery.setHidden(hud || battery.is_none());
        let shown = [
            (&self.gear, parts.gear),
            (&self.mirror, parts.mirror),
            (&self.refetch, parts.refetch),
            (&self.battery, parts.battery),
        ];
        let shown = shown.into_iter().filter(|(button, _)| !button.isHidden());
        let tabs = tabs.then(|| pad(parts.tabs)).flatten();
        self.pads.set([tabs, pad(shown.map(|(_, area)| area))]);
        let drawn = battery.map(|battery| {
            let options = (settings.battery_percentage, settings.power_icons);
            (battery, options)
        });
        if self.drawn.replace(drawn) != drawn
            && let Some((battery, (percentage, icons))) = drawn
        {
            let image = battery::image(battery, percentage, icons);
            let mut frame = parts.battery.in_window(window);
            // Rata kanan, berapa pun lebar persentasenya.
            let width = image.size().width;
            frame.origin.x += frame.size.width - width;
            frame.size.width = width;
            change(None, || self.battery.setFrame(frame));
            self.battery.setImage(Some(&image));
            self.battery.set_label(&battery.title(text));
        }
    }

    /// Latar di belakang tab dan di belakang tombol-tombol di kanannya.
    pub fn pads(&self) -> [Option<Rect>; 2] {
        self.pads.get()
    }

    /// Membuka atau menutup rincian baterai.
    pub fn toggle_popover(&self, text: &Strings) {
        if self.popover.isShown() {
            self.popover.close();
            return;
        }
        let Some((battery, _)) = self.drawn.get() else {
            return;
        };
        let controller = NSViewController::new(self.battery.mtm());
        controller.setView(&details(&self.battery, battery, text));
        self.popover.setContentViewController(Some(&controller));
        self.left_popover.take();
        self.popover.showRelativeToRect_ofView_preferredEdge(
            self.battery.bounds(),
            &self.battery,
            NSRectEdge::MinY,
        );
    }

    /// Rincian baterai menahan notch tetap terbuka, dan menutup setelah kursor pergi dari
    /// keduanya. `inside` berarti kursor di atas notch.
    pub fn follow_popover(&self, inside: bool, now: Instant) -> bool {
        if !self.popover.isShown() {
            return false;
        }
        let window = self
            .popover
            .contentViewController()
            .and_then(|controller| controller.view().window());
        let over = window.is_some_and(|window| contains(window.frame(), NSEvent::mouseLocation()));
        if inside || over {
            self.left_popover.take();
            return true;
        }
        let left = self.left_popover.get().unwrap_or(now);
        self.left_popover.set(Some(left));
        if now - left >= POPOVER_DELAY {
            self.popover.close();
            return false;
        }
        true
    }

    pub fn close_popover(&self) {
        self.popover.close();
    }
}

fn contains(rect: NSRect, point: NSPoint) -> bool {
    (rect.origin.x..=rect.origin.x + rect.size.width).contains(&point.x)
        && (rect.origin.y..=rect.origin.y + rect.size.height).contains(&point.y)
}

/// Isi jendela kecil baterai.
fn details(parent: &NSView, battery: Battery, text: &Strings) -> Retained<NSStackView> {
    let mtm = parent.mtm();
    // SAFETY: konstanta AppKit.
    let (regular, bold) = unsafe { (NSFontWeightRegular, NSFontWeightSemibold) };
    let label = |text: &str, weight| {
        let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, weight)));
        label
    };
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(8.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 14.0,
        left: 16.0,
        bottom: 14.0,
        right: 16.0,
    });
    stack.addArrangedSubview(&label(&battery.title(text), bold));
    for (sign, detail) in battery.details(text) {
        let icon = symbol(
            battery::symbol_name(sign),
            13.0,
            regular,
            &NSColor::labelColor(),
        );
        let icon = NSImageView::imageViewWithImage(&icon, mtm);
        let detail = label(&detail, regular);
        let row =
            NSStackView::stackViewWithViews(&NSArray::from_slice(&[&***icon, &***detail]), mtm);
        row.setSpacing(6.0);
        stack.addArrangedSubview(&row);
    }
    // SAFETY: tanpa target, action sampai ke delegate aplikasi, yang memilikinya.
    let settings = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(text.battery_settings),
            None,
            Some(sel!(openBatterySettings:)),
            mtm,
        )
    };
    stack.addArrangedSubview(&settings);
    let size = stack.fittingSize();
    stack.setFrame(NSRect::new(NSPoint::ZERO, size));
    stack
}
