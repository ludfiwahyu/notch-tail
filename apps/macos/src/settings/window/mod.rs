//! Jendela pengaturan. Setiap perubahan langsung terlihat di notch.
//!
//! File ini mengurus jendela dan sidebar-nya, `form.rs` cara menggambar kelompok serta barisnya, dan
//! `board.rs` kisi tempat ukuran sampul dan pemutar diubah. Isi setiap bagian ada di
//! `settings/page.rs` di `core`, sama untuk semua platform.

mod board;
mod form;

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSButton,
    NSCellImagePosition, NSColor, NSColorPanel, NSControl, NSEvent, NSEventTrackingRunLoopMode,
    NSFloatingWindowLevel, NSFont, NSFontWeightMedium, NSFontWeightSemibold, NSImage, NSScrollView,
    NSTextAlignment, NSTextField, NSView, NSVisualEffectMaterial, NSVisualEffectView, NSWindow,
    NSWindowCollectionBehavior, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect, NSRunLoop, NSSize, NSString};

use crate::components::container::flipped;
use crate::components::panel::Order;
use crate::features::music::Tab;
use crate::settings::page::{Facts, Form, Request, Section};
use crate::settings::{Language, PLATFORM, Preview, Settings};
use crate::utils::drawing::{image, symbol};
use form::{Linked, pin};
use notch_tail_core::strings::Strings;

const WINDOW: NSSize = NSSize::new(740.0, 600.0);
const SMALLEST: NSSize = NSSize::new(600.0, 340.0);
const MARGIN: f64 = 24.0;
const SIDEBAR_WIDTH: f64 = 200.0;
const SIDEBAR_MARGIN: f64 = 10.0;
const SIDEBAR_ROW: f64 = 30.0;
const SIDEBAR_TITLE: f64 = 26.0;
/// Tinggi title bar, yang isinya menyatu dengan jendela.
const TITLE_BAR: f64 = 38.0;

/// Yang sedang tampil di jendelanya.
struct Page {
    section: Section,
    language: Language,
    form: Form,
    /// Satu untuk setiap baris di `form`.
    linked: Vec<Linked>,
    scroll: Retained<NSScrollView>,
}

pub struct Preferences {
    window: Retained<NSWindow>,
    order: Order,
    section: Cell<Section>,
    preview: Cell<Option<Preview>>,
    facts: RefCell<Facts>,
    page: RefCell<Option<Page>>,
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
        // Dibuka dari notch di atas permainan atau film, jendelanya tidak boleh hilang di belakangnya.
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        // Panel pemilih warna tetap di depannya.
        let level = NSFloatingWindowLevel - 1;
        window.setLevel(level);
        Self {
            window,
            order: Order::new(level),
            section: Cell::new(Section::General),
            preview: Cell::default(),
            facts: RefCell::new(Facts::new(&PLATFORM)),
            page: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.window.isVisible()
    }

    /// Jendelanya, selama terlihat.
    pub fn shown(&self) -> Option<&NSWindow> {
        self.is_open().then_some(&*self.window)
    }

    /// Mengalah pada editor lirik selama editornya dipakai.
    pub fn make_way(&self, editor: Option<&NSWindow>) {
        self.order.stay_behind(&self.window, editor);
    }

    /// Keadaan notch yang harus diperlihatkan sekarang.
    pub fn preview(&self) -> Option<Preview> {
        self.preview.get().filter(|_| self.is_open())
    }

    /// Lirik yang melayang ikut diperlihatkan.
    pub fn shows_lyrics(&self) -> bool {
        let section = self.section.get();
        self.is_open() && matches!(section, Section::Lyrics | Section::Overlay)
    }

    /// Yang diminta lewat kontrol di sebuah baris. Notch memperlihatkan hasilnya.
    pub fn request(&self, sender: &NSControl) -> Option<Request> {
        let page = self.page.borrow();
        let page = page.as_ref()?;
        let index = usize::try_from(sender.tag()).ok()?;
        let (linked, row) = (page.linked.get(index)?, page.form.rows().nth(index)?);
        let request = linked.request(row);
        if request.is_none() {
            // Slider yang digeser kurang dari satu langkah kembali ke tempatnya.
            linked.refresh(row);
        } else if row.preview.is_some() {
            self.preview.set(row.preview);
        }
        request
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

    /// Tampil setelah `refresh` berikutnya.
    pub fn set_section(&self, section: Section) {
        self.section.set(section);
        self.preview.set(section.preview());
    }

    /// Isinya harus disamakan lagi, karena tab YouTube yang terbuka sekarang adalah `tabs`. Ditunda
    /// selama sebuah kontrol sedang dipakai, karena semua kontrolnya akan dibuat ulang.
    pub fn has_old_tabs(&self, tabs: &[Tab]) -> bool {
        self.is_open() && self.facts.borrow().tabs != tabs && !is_used()
    }

    /// Dipakai mulai `refresh` berikutnya.
    pub fn set_facts(&self, facts: Facts) {
        self.facts.replace(facts);
    }

    /// Menyamakan isi jendela dengan pengaturan. `target` menerima semua action.
    pub fn refresh(&self, target: &AnyObject, settings: &Settings) {
        let section = self.section.get();
        let form = Form::new(section, settings, &self.facts.borrow());
        if let Some(page) = &mut *self.page.borrow_mut()
            && (page.section, page.language) == (section, settings.language)
            && form.continues(&page.form)
        {
            for (linked, row) in page.linked.iter().zip(form.rows()) {
                linked.refresh(row);
            }
            page.form = form;
            return;
        }
        self.fill(target, settings.language, form);
    }

    /// Menyusun isi jendela dari awal.
    fn fill(&self, target: &AnyObject, language: Language, form: Form) {
        let mtm = self.window.mtm();
        let section = self.section.get();
        let text = language.strings();
        let (groups, linked) = form::build(mtm, target, text, &form);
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
        pin(&page, &groups, NSSize::new(MARGIN, 8.0), MARGIN);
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
        let old = self.page.replace(Some(Page {
            section,
            language,
            form,
            linked,
            scroll: scroll.clone(),
        }));
        let old = old.filter(|old| old.section == section);
        self.window.setContentView(Some(&content));
        content.layoutSubtreeIfNeeded();
        if let Some(old) = old {
            clip.scrollToPoint(old.scroll.contentView().bounds().origin);
            scroll.reflectScrolledClipView(&clip);
        }
        selected.scrollRectToVisible(selected.bounds());
    }
}

/// Sebuah menu sedang terbuka, atau tombol mouse sedang ditahan.
fn is_used() -> bool {
    // SAFETY: konstanta AppKit.
    let tracking = unsafe { NSEventTrackingRunLoopMode };
    let mode = NSRunLoop::currentRunLoop().currentMode();
    NSEvent::pressedMouseButtons() != 0 || mode.is_some_and(|mode| &*mode == tracking)
}

/// Ikon bagian itu di sidebar.
fn icon(section: Section) -> &'static str {
    match section {
        Section::General => "gearshape",
        Section::Appearance => "paintpalette",
        Section::Placement => "arrow.up.and.down.and.arrow.left.and.right",
        Section::Behavior => "hand.tap",
        Section::Games => "gamecontroller",
        Section::Player => "play.laptopcomputer",
        Section::Lyrics => "music.note.list",
        Section::Overlay => "macwindow.on.rectangle",
        Section::Hud => "speaker.wave.2",
        Section::Battery => "battery.100.bolt",
        Section::Shelf => "tray.full",
        Section::Calendar => "calendar",
        Section::Mirror => "web.camera",
        Section::About => "info.circle",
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
    for (index, section) in PLATFORM.sections().enumerate() {
        if let Some(heading) = section.heading(&PLATFORM, text) {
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
            &sidebar_icon(&symbol(icon(section), 13.0, weight, &color)),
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
