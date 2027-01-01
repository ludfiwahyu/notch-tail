//! Jendela pengaturan. Setiap perubahan langsung terlihat di notch.
//!
//! File ini mengurus jendela dan sidebar-nya, `sections.rs` isi setiap bagian, dan `form.rs` cara
//! menggambar kelompok dan barisnya.

mod form;
mod sections;

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSButton,
    NSCellImagePosition, NSColor, NSColorPanel, NSColorSpace, NSColorWell, NSFont,
    NSFontWeightMedium, NSFontWeightSemibold, NSImage, NSScrollView, NSTextAlignment, NSTextField,
    NSView, NSVisualEffectMaterial, NSVisualEffectView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::components::container::flipped;
use crate::features::calendar::{Access, List};
use crate::settings::{Color, Preview, Settings};
use crate::utils::drawing::{image, symbol};
use form::{Form, Linked, pin};
use notch_tail_core::strings::Strings;

const WINDOW: NSSize = NSSize::new(720.0, 520.0);
const SMALLEST: NSSize = NSSize::new(580.0, 340.0);
const MARGIN: f64 = 24.0;
const SIDEBAR_WIDTH: f64 = 180.0;
const SIDEBAR_MARGIN: f64 = 10.0;
const SIDEBAR_ROW: f64 = 30.0;
const SIDEBAR_TITLE: f64 = 26.0;
/// Tinggi title bar, yang isinya menyatu dengan jendela.
const TITLE_BAR: f64 = 38.0;

/// Bagian jendela pengaturan, dipilih di sidebar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    General,
    Behavior,
    Appearance,
    Player,
    Lyrics,
    Hud,
    Battery,
    Shelf,
    Calendar,
    Mirror,
    About,
}

impl Section {
    pub const ALL: [Self; 11] = [
        Self::General,
        Self::Behavior,
        Self::Appearance,
        Self::Player,
        Self::Lyrics,
        Self::Hud,
        Self::Battery,
        Self::Shelf,
        Self::Calendar,
        Self::Mirror,
        Self::About,
    ];

    fn icon(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Behavior => "hand.tap",
            Self::Appearance => "paintpalette",
            Self::Player => "play.laptopcomputer",
            Self::Lyrics => "music.note.list",
            Self::Hud => "speaker.wave.2",
            Self::Battery => "battery.100.bolt",
            Self::Shelf => "tray.full",
            Self::Calendar => "calendar",
            Self::Mirror => "web.camera",
            Self::About => "info.circle",
        }
    }

    fn title(self, text: &Strings) -> &'static str {
        match self {
            Self::General => text.general,
            Self::Behavior => text.behavior,
            Self::Appearance => text.appearance,
            Self::Player => text.player,
            Self::Lyrics => text.lyrics,
            Self::Hud => "HUD",
            Self::Battery => text.battery,
            Self::Shelf => text.tabs[1],
            Self::Calendar => text.calendar,
            Self::Mirror => text.mirror,
            Self::About => text.about,
        }
    }

    /// Judul kelompok di sidebar yang dimulai oleh bagian ini.
    fn heading(self, text: &Strings) -> Option<&'static str> {
        match self {
            Self::General => Some(text.groups.app),
            Self::Player => Some(text.groups.music),
            Self::Hud => Some(text.groups.features),
            Self::About => Some(""),
            _ => None,
        }
    }

    /// Yang diperlihatkan notch selama bagian ini tampil, sampai salah satu pengaturannya diubah.
    fn preview(self) -> Option<Preview> {
        match self {
            Self::General | Self::Behavior | Self::Hud | Self::About => None,
            _ => Some(Preview::Open),
        }
    }
}

/// Keadaan Mac yang ikut tampil di jendela pengaturan.
pub struct Facts {
    pub lists: Vec<List>,
    pub access: [Access; 2],
    /// UUID dan nama setiap layar.
    pub displays: Vec<(String, String)>,
    /// Aplikasi ini terbuka sendiri saat login.
    pub login: bool,
    /// Izin Accessibility sudah diberikan.
    pub accessibility: bool,
}

pub struct Preferences {
    window: Retained<NSWindow>,
    section: Cell<Section>,
    preview: Cell<Option<Preview>>,
    linked: RefCell<Vec<Linked>>,
    /// Isi yang sedang tampil, dan bagian mana itu.
    scroll: RefCell<Option<(Section, Retained<NSScrollView>)>>,
}

impl Preferences {
    pub fn new(mtm: MainThreadMarker, delegate: &ProtocolObject<dyn NSWindowDelegate>) -> Self {
        // SAFETY: jendela dimiliki oleh Retained, jadi jangan dilepas AppKit saat ditutup.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::ZERO, WINDOW),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Resizable
                    | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setContentMinSize(SMALLEST);
        window.setDelegate(Some(delegate));
        Self {
            window,
            section: Cell::new(Section::General),
            preview: Cell::default(),
            linked: RefCell::default(),
            scroll: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.window.isVisible()
    }

    /// Keadaan notch yang harus diperlihatkan sekarang.
    pub fn preview(&self) -> Option<Preview> {
        self.preview.get().filter(|_| self.is_open())
    }

    /// Lirik yang melayang ikut diperlihatkan.
    pub fn shows_lyrics(&self) -> bool {
        self.is_open() && self.section.get() == Section::Lyrics
    }

    /// Memperlihatkan hasil pengaturan yang baru diubah.
    pub fn show_result(&self, preview: Option<Preview>) {
        if preview.is_some() {
            self.preview.set(preview);
        }
    }

    /// `top` adalah batas atas jendela, supaya tidak tertutup notch yang ikut terbuka.
    pub fn open(&self, top: f64) {
        if !self.is_open() {
            self.window.center();
            let NSRect { origin, size } = self.window.frame();
            let screen = self.window.screen().map(|screen| screen.visibleFrame());
            let bottom = screen.map_or(0.0, |screen| screen.origin.y);
            let height = size.height.min(top - bottom).max(SMALLEST.height);
            let y = origin.y.min(top - height).max(bottom);
            let frame = NSRect::new(NSPoint::new(origin.x, y), NSSize::new(size.width, height));
            self.window.setFrame_display(frame, true);
        }
        // Penggantinya, `activate`, bisa ditolak macOS. Jendelanya lalu terbuka di belakang aplikasi
        // lain.
        #[expect(deprecated)]
        NSApplication::sharedApplication(self.window.mtm()).activateIgnoringOtherApps(true);
        self.window.makeKeyAndOrderFront(None);
    }

    /// Tampil setelah `fill` berikutnya.
    pub fn set_section(&self, section: Section) {
        self.section.set(section);
        self.preview.set(section.preview());
    }

    /// Mengisi jendela dalam bahasa yang dipilih. `target` menerima semua action.
    pub fn fill(&self, target: &AnyObject, settings: &Settings, facts: &Facts) {
        let mtm = self.window.mtm();
        let section = self.section.get();
        let mut form = Form::new(mtm, target, settings);
        form.section(section, facts);
        let text = form.text;
        self.window
            .setTitle(&NSString::from_str(text.settings_title));

        let content = NSView::new(mtm);
        let size = self
            .window
            .contentView()
            .map_or(WINDOW, |view| view.frame().size);
        content.setFrame(NSRect::new(NSPoint::ZERO, size));
        let (sidebar, selected) = sidebar(mtm, target, section, text, size.height);
        content.addSubview(&sidebar);
        content.addSubview(&title(mtm, section.title(text), size.height));
        let scroll = scroll_view(mtm);
        scroll.setFrame(NSRect::new(
            NSPoint::new(SIDEBAR_WIDTH, 0.0),
            NSSize::new(size.width - SIDEBAR_WIDTH, size.height - TITLE_BAR),
        ));
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        let page = flipped(mtm);
        pin(&page, &form.groups, NSSize::new(MARGIN, 8.0), MARGIN);
        page.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.setDocumentView(Some(&page));
        // Selebar jendelanya, dan setinggi isinya.
        let clip = scroll.contentView();
        for constraint in [
            page.leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            page.trailingAnchor()
                .constraintEqualToAnchor(&clip.trailingAnchor()),
            page.topAnchor().constraintEqualToAnchor(&clip.topAnchor()),
        ] {
            constraint.setActive(true);
        }
        content.addSubview(&scroll);

        // Isi ulang di bagian yang sama tidak mengembalikan gulirannya ke atas.
        let old = self.scroll.replace(Some((section, scroll.clone())));
        let old = old.filter(|(old, _)| *old == section);
        self.window.setContentView(Some(&content));
        content.layoutSubtreeIfNeeded();
        if let Some((_, old)) = old {
            clip.scrollToPoint(old.contentView().bounds().origin);
            scroll.reflectScrolledClipView(&clip);
        }
        selected.scrollRectToVisible(selected.bounds());
        self.linked.replace(form.linked);
    }

    /// Menyamakan kontrol dengan pengaturan.
    pub fn refresh(&self, settings: &Settings) {
        for linked in &*self.linked.borrow() {
            linked.refresh(settings);
        }
    }
}

fn scroll_view(mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll
}

/// Nama bagian yang sedang tampil, sejajar dengan title bar.
fn title(mtm: MainThreadMarker, text: &str, height: f64) -> Retained<NSTextField> {
    let title = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    // SAFETY: konstanta AppKit.
    let bold = unsafe { NSFontWeightSemibold };
    title.setFont(Some(&NSFont::systemFontOfSize_weight(15.0, bold)));
    title.sizeToFit();
    title.setFrameOrigin(NSPoint::new(
        SIDEBAR_WIDTH + MARGIN,
        height - (TITLE_BAR + title.frame().size.height) / 2.0,
    ));
    title.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
    title
}

/// Daftar bagian, dan baris yang sedang dipilih.
fn sidebar(
    mtm: MainThreadMarker,
    target: &AnyObject,
    selected: Section,
    text: &Strings,
    height: f64,
) -> (Retained<NSVisualEffectView>, Retained<NSView>) {
    let sidebar = NSVisualEffectView::new(mtm);
    sidebar.setMaterial(NSVisualEffectMaterial::Sidebar);
    sidebar.setFrame(NSRect::new(
        NSPoint::ZERO,
        NSSize::new(SIDEBAR_WIDTH, height),
    ));
    sidebar.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
    let scroll = scroll_view(mtm);
    scroll.setFrame(NSRect::new(
        NSPoint::ZERO,
        NSSize::new(SIDEBAR_WIDTH, height - TITLE_BAR),
    ));
    scroll.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
    let list = flipped(mtm);
    let mut current = list.clone();
    let mut y = 0.0;
    for (index, section) in Section::ALL.into_iter().enumerate() {
        if let Some(heading) = section.heading(text) {
            if !heading.is_empty() {
                let label = heading_label(mtm, heading);
                label.setFrameOrigin(NSPoint::new(SIDEBAR_MARGIN + 8.0, y + 8.0));
                list.addSubview(&label);
            }
            y += SIDEBAR_TITLE;
        }
        let on = section == selected;
        let row = sidebar_row(mtm, target, section, index, on, text);
        row.setFrameOrigin(NSPoint::new(SIDEBAR_MARGIN, y));
        list.addSubview(&row);
        if on {
            current = row;
        }
        y += SIDEBAR_ROW;
    }
    list.setFrame(NSRect::new(
        NSPoint::ZERO,
        NSSize::new(SIDEBAR_WIDTH, y + SIDEBAR_MARGIN),
    ));
    scroll.setDocumentView(Some(&list));
    sidebar.addSubview(&scroll);
    (sidebar, current)
}

fn heading_label(mtm: MainThreadMarker, text: &str) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    // SAFETY: konstanta AppKit.
    let bold = unsafe { NSFontWeightSemibold };
    label.setFont(Some(&NSFont::systemFontOfSize_weight(11.0, bold)));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.sizeToFit();
    label
}

fn sidebar_row(
    mtm: MainThreadMarker,
    target: &AnyObject,
    section: Section,
    index: usize,
    on: bool,
    text: &Strings,
) -> Retained<NSView> {
    // SAFETY: konstanta AppKit.
    let weight = unsafe { NSFontWeightMedium };
    let color = if on {
        NSColor::alternateSelectedControlTextColor()
    } else {
        NSColor::labelColor()
    };
    let title = NSString::from_str(section.title(text));
    // SAFETY: `target` punya action ini.
    let button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &title,
            &sidebar_icon(&symbol(section.icon(), 13.0, weight, &color)),
            Some(target),
            Some(sel!(chooseSection:)),
            mtm,
        )
    };
    button.setTag(index as isize);
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageLeading);
    button.setAlignment(NSTextAlignment::Left);
    button.setContentTintColor(Some(&color));
    button.setAccessibilitySelected(on);
    let size = NSSize::new(SIDEBAR_WIDTH - 2.0 * SIDEBAR_MARGIN, SIDEBAR_ROW - 2.0);
    let row = NSView::new(mtm);
    row.setFrameSize(size);
    row.setWantsLayer(true);
    if let Some(layer) = row.layer().filter(|_| on) {
        layer.setCornerRadius(6.0);
        let accent = NSColor::selectedContentBackgroundColor();
        layer.setBackgroundColor(Some(&accent.CGColor()));
    }
    button.setFrame(NSRect::new(
        NSPoint::new(8.0, 0.0),
        NSSize::new(size.width - 16.0, size.height),
    ));
    row.addSubview(&button);
    row
}

/// Semua ikon selebar ini, supaya judul di sampingnya sejajar.
fn sidebar_icon(icon: &NSImage) -> Retained<NSImage> {
    let size = NSSize::new(24.0, 18.0);
    image(size, || {
        let NSSize { width, height } = icon.size();
        icon.drawInRect(NSRect::new(
            NSPoint::new((size.width - width) / 2.0, (size.height - height) / 2.0),
            icon.size(),
        ));
    })
}

fn position<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|item| *item == value).unwrap_or(0)
}

/// Warna yang dipilih pengguna.
pub fn color_of(well: &NSColorWell) -> Color {
    let (mut red, mut green, mut blue, mut alpha) = (0.0, 0.0, 0.0, 0.0);
    let color = well
        .color()
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
        .expect("warna dari color well bisa diubah ke sRGB");
    // SAFETY: keempat pointer menunjuk variabel lokal.
    unsafe { color.getRed_green_blue_alpha(&mut red, &mut green, &mut blue, &mut alpha) };
    let [red, green, blue] = [red, green, blue].map(|value| (value * 255.0).round() as u8);
    Color(red, green, blue)
}

/// Dipanggil saat jendela pengaturan ditutup.
/// `is_last` bila tidak ada jendela lain yang masih terbuka.
pub fn did_close(mtm: MainThreadMarker, is_last: bool) {
    // Panel warna milik sistem tidak ikut tertutup.
    if NSColorPanel::sharedColorPanelExists(mtm) {
        NSColorPanel::sharedColorPanel(mtm).close();
    }
    // Mengembalikan fokus ke aplikasi sebelumnya. Notch tetap tampil karena `canHide` mati.
    if is_last {
        NSApplication::sharedApplication(mtm).hide(None);
    }
}
