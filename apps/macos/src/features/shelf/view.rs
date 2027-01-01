//! Tampilan rak file: kotak untuk berbagi di kiri, dan file yang dititipkan di kanannya.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class,
    msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertStyle, NSApplication, NSBezierPath, NSButton, NSColor,
    NSControl, NSControlStateValueOn, NSDragOperation, NSDraggingContext, NSDraggingItem,
    NSDraggingSession, NSDraggingSource, NSEvent, NSEventModifierFlags, NSFont,
    NSFontWeightRegular, NSFontWeightSemibold, NSImage, NSImageScaling, NSImageView,
    NSLineBreakMode, NSMenu, NSMenuItem, NSModalResponseOK, NSOpenPanel, NSPasteboard,
    NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPasteboardTypeURL, NSPasteboardWriting,
    NSSavePanel, NSScrollElasticity, NSScrollView, NSSharingService, NSSharingServicePicker,
    NSTextAlignment, NSTextField, NSView, NSWorkspace, NSWorkspaceOpenConfiguration,
};
use objc2_core_graphics::CGImage;
use objc2_foundation::{
    NSArray, NSError, NSObjectProtocol, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL,
    ns_string,
};
use objc2_quartz_core::{CALayer, CAShapeLayer};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};
use objc2_uniform_type_identifiers::UTTypeApplication;

use crate::components::button::IconButton;
use crate::components::label::Label;
use crate::features::shelf::conversion;
use crate::features::shelf::images;
use crate::features::shelf::quick_look::QuickLook;
use crate::features::shelf::{self, Item, file_url, free_path};
use crate::notch::geometry::{self, InWindow, Size};
use crate::utils::animation::change;
use crate::utils::drawing::medium;
use crate::utils::drawing::{draw_text, image, rounded, symbol, text_size};
use notch_tail_core::strings::Strings;

const ITEM: NSSize = NSSize::new(115.0, 108.0);
const ITEM_GAP: f64 = 8.0;
const ICON: f64 = 56.0;
const PANEL_PADDING: f64 = 8.0;
const DASH_WIDTH: f64 = 3.0;
/// Kursor harus bergeser sejauh ini sebelum item ikut terbawa.
const DRAG_DISTANCE: f64 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    /// Aplikasi tujuan hanya boleh menyalin.
    pub copy_only: bool,
    pub remove_after_drag: bool,
}

pub struct ItemState {
    shelf: Weak<Shelf>,
    id: u64,
    pressed: RefCell<Option<Retained<NSEvent>>>,
}

define_class!(
    /// Satu item di rak.
    // SAFETY: NSControl boleh di-subclass, dan ItemView tidak mengimplementasikan Drop.
    #[unsafe(super(NSControl))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ItemState]
    pub struct ItemView;

    impl ItemView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        // Ikon dan label di dalamnya tidak menerima klik sendiri.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: signature `hitTest:` milik NSView.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| {
                let view: &NSView = self;
                objc2::Message::retain(view)
            })
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars()
                .pressed
                .replace(Some(objc2::Message::retain(event)));
            let Some(shelf) = self.ivars().shelf.upgrade() else {
                return;
            };
            let command = event.modifierFlags().contains(NSEventModifierFlags::Command);
            shelf.select(self.ivars().id, command);
            if event.clickCount() == 2 {
                shelf.open_selected();
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let pressed = self.ivars().pressed.borrow().clone();
            let Some(pressed) = pressed else {
                return;
            };
            let (from, to) = (pressed.locationInWindow(), event.locationInWindow());
            if (to.x - from.x).hypot(to.y - from.y) > DRAG_DISTANCE {
                self.ivars().pressed.take();
                self.start_drag(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.ivars().pressed.take();
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            let shelf = self.ivars().shelf.upgrade();
            shelf.map(|shelf| {
                if !shelf.selected.borrow().contains(&self.ivars().id) {
                    shelf.select(self.ivars().id, false);
                }
                self.menu(&shelf)
            })
        }

        #[unsafe(method(openItems:))]
        fn open_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| shelf.open_selected());
        }

        #[unsafe(method(openWith:))]
        fn open_with(&self, item: &NSMenuItem) {
            let app = item.representedObject().and_then(|app| app.downcast().ok());
            if let Some(app) = app {
                self.with_shelf(|shelf| shelf.open_selected_with(&app));
            }
        }

        #[unsafe(method(chooseApp:))]
        fn choose_app(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| shelf.choose_app(self.ivars().id));
        }

        #[unsafe(method(removeBackground:))]
        fn remove_background(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let images = shelf.selected_images();
                shelf.process(0, move || images::remove_background(images.first()?));
            });
        }

        #[unsafe(method(convertImage:))]
        fn convert_image(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                if let Some(conversion) = conversion::ask(self.mtm(), shelf.text.get()) {
                    let images = shelf.selected_images();
                    shelf.process(1, move || images::convert(images.first()?, conversion));
                }
            });
        }

        #[unsafe(method(createPdf:))]
        fn create_pdf(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let images = shelf.selected_images();
                shelf.process(2, move || images::create_pdf(&images));
            });
        }

        #[unsafe(method(renameItem:))]
        fn rename_item(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| shelf.rename(self.ivars().id));
        }

        #[unsafe(method(revealItems:))]
        fn reveal_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let urls: Vec<_> = shelf.selected_paths().iter().map(|p| file_url(p)).collect();
                NSWorkspace::sharedWorkspace()
                    .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
            });
        }

        #[unsafe(method(previewItems:))]
        fn preview_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| shelf.quick_look.show(&shelf.selected_paths()));
        }

        #[unsafe(method(shareItems:))]
        fn share_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                show_share_menu(&shelf.selected_objects(), self);
            });
        }

        #[unsafe(method(copyItems:))]
        fn copy_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let writers: Vec<_> = shelf.selected_items().iter().map(writer).collect();
                let pasteboard = NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                pasteboard.writeObjects(&NSArray::from_retained_slice(&writers));
            });
        }

        #[unsafe(method(copyPaths:))]
        fn copy_paths(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let paths = shelf.selected_paths();
                let paths: Vec<_> = paths.iter().map(|path| path.to_string_lossy()).collect();
                let pasteboard = NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                // SAFETY: konstanta AppKit.
                let kind = unsafe { NSPasteboardTypeString };
                pasteboard.setString_forType(&NSString::from_str(&paths.join("\n")), kind);
            });
        }

        #[unsafe(method(compressItems:))]
        fn compress_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                if let Some(archive) = compress(&shelf.selected_paths()) {
                    shelf.add(vec![Item::file(archive)]);
                }
            });
        }

        #[unsafe(method(removeItems:))]
        fn remove_items(&self, _sender: &AnyObject) {
            self.with_shelf(|shelf| {
                let ids = shelf.selected.borrow().clone();
                shelf.remove(&ids);
            });
        }
    }

    unsafe impl NSObjectProtocol for ItemView {}

    unsafe impl NSDraggingSource for ItemView {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operation_mask(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            let shelf = self.ivars().shelf.upgrade();
            if shelf.is_some_and(|shelf| shelf.options.get().copy_only) {
                NSDragOperation::Copy
            } else {
                NSDragOperation::Copy | NSDragOperation::Move | NSDragOperation::Link
                    | NSDragOperation::Generic
            }
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn drag_ended(
            &self,
            _session: &NSDraggingSession,
            _point: NSPoint,
            operation: NSDragOperation,
        ) {
            self.with_shelf(|shelf| {
                let dragged = shelf.dragged.take();
                if shelf.options.get().remove_after_drag && operation != NSDragOperation::None {
                    shelf.remove(&dragged);
                } else {
                    // File yang dipindah oleh aplikasi tujuan tidak lagi di tempatnya.
                    shelf.clean_up();
                }
            });
        }
    }
);

impl ItemView {
    fn new(shelf: &Rc<Shelf>, id: u64, item: &Item) -> Retained<Self> {
        let mtm = shelf.root.mtm();
        let this = Self::alloc(mtm).set_ivars(ItemState {
            shelf: Rc::downgrade(shelf),
            id,
            pressed: RefCell::default(),
        });
        let frame = NSRect::new(NSPoint::ZERO, ITEM);
        // SAFETY: signature init milik NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setWantsLayer(true);
        this.setRefusesFirstResponder(true);

        let picture = NSImageView::imageViewWithImage(&shelf.store.picture(item), mtm);
        picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        picture.setFrame(NSRect::new(
            NSPoint::new((ITEM.width - ICON) / 2.0, ITEM.height - 10.0 - ICON),
            NSSize::new(ICON, ICON),
        ));
        this.addSubview(&picture);
        let name = item.name();
        let string = NSString::from_str(&name);
        let label = NSTextField::wrappingLabelWithString(&string, mtm);
        label.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, medium())));
        label.setTextColor(Some(&NSColor::whiteColor()));
        label.setAlignment(NSTextAlignment::Center);
        label.setMaximumNumberOfLines(2);
        label.setLineBreakMode(NSLineBreakMode::ByCharWrapping);
        if let Some(cell) = label.cell() {
            cell.setTruncatesLastVisibleLine(true);
        }
        label.setSelectable(false);
        label.setFrame(NSRect::new(
            NSPoint::new(5.0, 8.0),
            NSSize::new(ITEM.width - 10.0, 32.0),
        ));
        this.addSubview(&label);
        this.setToolTip(Some(&string));
        this.setAccessibilityElement(true);
        this.setAccessibilityLabel(Some(&string));
        this
    }

    fn with_shelf(&self, act: impl FnOnce(&Rc<Shelf>)) {
        if let Some(shelf) = self.ivars().shelf.upgrade() {
            act(&shelf);
        }
    }

    fn set_selected(&self, selected: bool, accent: &NSColor) {
        let Some(layer) = self.layer() else {
            return;
        };
        change(None, || {
            layer.setCornerRadius(12.0);
            layer.setBorderWidth(if selected { 2.0 } else { 0.0 });
            layer.setBorderColor(Some(&accent.colorWithAlphaComponent(0.8).CGColor()));
            let fill = accent.colorWithAlphaComponent(if selected { 0.15 } else { 0.0 });
            layer.setBackgroundColor(Some(&fill.CGColor()));
        });
    }

    fn start_drag(&self, event: &NSEvent) {
        let Some(shelf) = self.ivars().shelf.upgrade() else {
            return;
        };
        shelf.dragged.replace(shelf.selected.borrow().clone());
        let items: Vec<_> = shelf
            .selected_items()
            .iter()
            .map(|item| {
                let dragged = NSDraggingItem::initWithPasteboardWriter(
                    NSDraggingItem::alloc(),
                    &writer(item),
                );
                let picture = shelf.store.picture(item);
                let NSSize { width, height } = picture.size();
                let scale = ICON / width.max(height).max(1.0);
                let size = NSSize::new(width * scale, height * scale);
                let place = NSPoint::new(
                    (ITEM.width - size.width) / 2.0,
                    ITEM.height - 10.0 - (ICON + size.height) / 2.0,
                );
                let frame = NSRect::new(place, size);
                // SAFETY: isi gambar drag boleh berupa NSImage.
                unsafe { dragged.setDraggingFrame_contents(frame, Some(&picture)) };
                dragged
            })
            .collect();
        self.beginDraggingSessionWithItems_event_source(
            &NSArray::from_retained_slice(&items),
            event,
            ProtocolObject::from_ref(self),
        );
    }

    fn menu(&self, shelf: &Shelf) -> Retained<NSMenu> {
        let text = shelf.text.get();
        let has_files = !shelf.selected_paths().is_empty();
        let images = shelf.selected_images().len();
        let menu = NSMenu::new(self.mtm());
        let add = |title: &str, action: Sel| self.add_to(&menu, title, Some(action));
        let [
            open,
            open_with,
            reveal,
            preview,
            share,
            image,
            remove_background,
            convert,
            create_pdf,
            compress,
            rename,
            copy,
            copy_path,
            remove,
        ] = text.shelf_menu;
        add(open, sel!(openItems:));
        if let Some(url) = shelf.url_to_open(self.ivars().id) {
            self.add_to(&menu, open_with, None)
                .setSubmenu(Some(&self.apps_menu(&url, text)));
        }
        if has_files {
            add(reveal, sel!(revealItems:));
            add(preview, sel!(previewItems:));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        add(share, sel!(shareItems:));
        if images > 0 {
            let submenu = NSMenu::new(self.mtm());
            if images == 1 {
                self.add_to(&submenu, remove_background, Some(sel!(removeBackground:)));
                self.add_to(&submenu, convert, Some(sel!(convertImage:)));
            }
            self.add_to(&submenu, create_pdf, Some(sel!(createPdf:)));
            self.add_to(&menu, image, None).setSubmenu(Some(&submenu));
        }
        if has_files {
            add(compress, sel!(compressItems:));
            if shelf.selected.borrow().len() == 1 {
                add(rename, sel!(renameItem:));
            }
        }
        add(copy, sel!(copyItems:));
        if has_files {
            add(copy_path, sel!(copyPaths:));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        add(remove, sel!(removeItems:));
        menu
    }

    fn add_to(&self, menu: &NSMenu, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        // SAFETY: semua action yang dipakai di `menu` milik ItemView dan menerima pengirimnya.
        unsafe {
            let title = NSString::from_str(title);
            let item = menu.addItemWithTitle_action_keyEquivalent(&title, action, ns_string!(""));
            item.setTarget(Some(self));
            item
        }
    }

    /// Aplikasi yang bisa membuka `url`, dengan aplikasi bawaannya lebih dulu.
    fn apps_menu(&self, url: &NSURL, text: &Strings) -> Retained<NSMenu> {
        let workspace = NSWorkspace::sharedWorkspace();
        let menu = NSMenu::new(self.mtm());
        let usual = workspace.URLForApplicationToOpenURL(url);
        let add = |app: &NSURL, note: &str| {
            let path = app.path().map(|path| path.to_string()).unwrap_or_default();
            let item = self.add_to(&menu, &(app_name(&path) + note), Some(sel!(openWith:)));
            // SAFETY: `openWith:` mengharapkan NSURL.
            unsafe { item.setRepresentedObject(Some(app)) };
            let icon = workspace.iconForFile(&NSString::from_str(&path));
            icon.setSize(NSSize::new(16.0, 16.0));
            item.setImage(Some(&icon));
        };
        if let Some(app) = &usual {
            add(app, &format!(" ({})", text.default_app));
        }
        let mut others: Vec<_> = workspace
            .URLsForApplicationsToOpenURL(url)
            .iter()
            .filter(|app| Some(app) != usual.as_ref())
            .collect();
        others.sort_by_key(|app| {
            app.path()
                .map(|path| app_name(&path.to_string()).to_lowercase())
        });
        if usual.is_some() && !others.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        }
        for app in &others {
            add(app, "");
        }
        if menu.numberOfItems() == 0 {
            self.add_to(&menu, text.no_apps, None);
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        self.add_to(&menu, text.other_app, Some(sel!(chooseApp:)));
        menu
    }
}

/// Nama aplikasi menurut nama bundelnya.
fn app_name(path: &str) -> String {
    let name = Path::new(path).file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Isi rak, dipakai bersama oleh rak di semua layar.
pub struct Store {
    path: PathBuf,
    items: RefCell<Vec<(u64, Item)>>,
    next_id: Cell<u64>,
    /// Bertambah setiap kali isinya berubah.
    version: Cell<u64>,
    /// Gambar isi setiap file. `None` selama masih dibuat, atau bila tidak bisa dibuat.
    thumbnails: RefCell<HashMap<PathBuf, Option<Retained<NSImage>>>>,
    /// Gambar yang baru jadi, dibuat di thread lain.
    drawn: Channel<(PathBuf, Retained<CGImage>)>,
    /// File hasil aksi di thread lain.
    finished: Channel<PathBuf>,
}

type Channel<T> = (Sender<T>, Receiver<T>);

impl Store {
    pub fn load(path: PathBuf) -> Rc<Self> {
        let items: Vec<_> = (0..).zip(shelf::load(&path)).collect();
        Rc::new(Self {
            path,
            next_id: Cell::new(items.len() as u64),
            items: RefCell::new(items),
            version: Cell::new(1),
            thumbnails: RefCell::default(),
            drawn: mpsc::channel(),
            finished: mpsc::channel(),
        })
    }

    /// Gambar isi file bila sudah jadi, atau ikonnya.
    fn picture(&self, item: &Item) -> Retained<NSImage> {
        let Some(path) = item.path() else {
            return icon(item);
        };
        let mut thumbnails = self.thumbnails.borrow_mut();
        if let Some(known) = thumbnails.get(path) {
            return known.clone().unwrap_or_else(|| icon(item));
        }
        thumbnails.insert(path.to_path_buf(), None);
        draw_thumbnail(path.to_path_buf(), self.drawn.0.clone());
        icon(item)
    }

    /// Memasang gambar yang baru jadi.
    fn receive_thumbnails(&self) {
        for (path, image) in self.drawn.1.try_iter() {
            // Ukuran nol berarti sebesar pikselnya.
            let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, NSSize::ZERO);
            self.thumbnails.borrow_mut().insert(path, Some(image));
            self.version.set(self.version.get() + 1);
        }
    }
}

/// Mengirim gambar isi `path` ke `drawn`.
fn draw_thumbnail(path: PathBuf, drawn: Sender<(PathBuf, Retained<CGImage>)>) {
    let url = file_url(&path);
    let done = RcBlock::new(
        move |thumbnail: *mut QLThumbnailRepresentation, _error: *mut NSError| {
            // SAFETY: Quick Look mengirim gambar yang valid, atau null bila gagal.
            if let Some(thumbnail) = unsafe { thumbnail.as_ref() } {
                // SAFETY: tanpa syarat.
                let image = unsafe { thumbnail.CGImage() };
                // Penerimanya hanya berhenti bersama aplikasi ini.
                let _ = drawn.send((path.clone(), image));
            }
        },
    );
    // SAFETY: `done` boleh dipanggil di thread mana pun, karena semua isinya bisa dikirim.
    unsafe {
        let request =
            QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                QLThumbnailGenerationRequest::alloc(),
                &url,
                NSSize::new(ICON, ICON),
                2.0,
                QLThumbnailGenerationRequestRepresentationTypes::All,
            );
        request.setIconMode(true);
        QLThumbnailGenerator::sharedGenerator()
            .generateBestRepresentationForRequest_completionHandler(&request, &done);
    }
}

pub struct Shelf {
    store: Rc<Store>,
    /// `Store::version` yang sedang tampil.
    version: Cell<u64>,
    views: RefCell<Vec<Retained<ItemView>>>,
    selected: RefCell<HashSet<u64>>,
    /// Yang sedang dibawa ke aplikasi lain.
    dragged: RefCell<HashSet<u64>>,
    pub options: Cell<Options>,
    accent: RefCell<Retained<NSColor>>,
    /// `Settings::share_service`.
    service: RefCell<Option<String>>,
    text: Cell<&'static Strings>,

    root: Retained<NSView>,
    tile: Retained<IconButton>,
    /// Garis putus-putus di sekeliling kotak berbagi dan rak.
    borders: [Retained<CAShapeLayer>; 2],
    empty_icon: Retained<NSImageView>,
    empty: Label,
    scroll: Retained<NSScrollView>,
    strip: Retained<NSView>,
    quick_look: Retained<QuickLook>,
}

impl Shelf {
    pub fn new(
        parent: &NSView,
        layers: &CALayer,
        store: Rc<Store>,
        text: &'static Strings,
    ) -> Rc<Self> {
        let mtm = parent.mtm();
        let root = NSView::new(mtm);
        root.setHidden(true);
        parent.addSubview(&root);
        let borders = [(); 2].map(|()| {
            let border = CAShapeLayer::new();
            border.setFillColor(None);
            border.setLineWidth(DASH_WIDTH);
            border.setLineCap(ns_string!("round"));
            border.setLineDashPattern(Some(&NSArray::from_retained_slice(&[
                objc2_foundation::NSNumber::new_f64(10.0),
            ])));
            border.setHidden(true);
            layers.addSublayer(&border);
            border
        });
        // SAFETY: konstanta AppKit.
        let regular = unsafe { NSFontWeightRegular };
        let gray = NSColor::colorWithWhite_alpha(1.0, 0.55);
        let tray = symbol("tray.and.arrow.down.fill", 20.0, regular, &gray);
        let empty_icon = NSImageView::imageViewWithImage(&tray, mtm);
        root.addSubview(&empty_icon);
        let font = NSFont::systemFontOfSize_weight(15.0, medium());
        let empty = Label::new(&root, &font, NSTextAlignment::Center, &gray);

        let tile = IconButton::new(&root, sel!(shareFiles:));
        let (scroll, strip) = (NSScrollView::new(mtm), NSView::new(mtm));
        scroll.setDrawsBackground(false);
        scroll.setVerticalScrollElasticity(NSScrollElasticity::None);
        scroll.setDocumentView(Some(&strip));
        root.addSubview(&scroll);

        let shelf = Rc::new(Self {
            store,
            version: Cell::default(),
            views: RefCell::default(),
            selected: RefCell::default(),
            dragged: RefCell::default(),
            options: Cell::default(),
            accent: RefCell::new(NSColor::controlAccentColor()),
            service: RefCell::default(),
            text: Cell::new(text),
            root,
            tile,
            borders,
            empty_icon,
            empty,
            scroll,
            strip,
            quick_look: QuickLook::new(mtm),
        });
        shelf.follow();
        shelf
    }

    /// Dipanggil tiap tick. Isinya bisa berubah lewat rak di layar lain.
    pub fn follow(self: &Rc<Self>) {
        let finished: Vec<_> = self.store.finished.1.try_iter().map(Item::file).collect();
        if !finished.is_empty() {
            self.add(finished);
        }
        self.store.receive_thumbnails();
        let version = self.store.version.get();
        if self.version.replace(version) != version {
            self.rebuild();
        }
    }

    pub fn set_accent(&self, color: Retained<NSColor>) {
        if *self.accent.borrow() != color {
            self.accent.replace(color);
            self.show_selection();
        }
    }

    pub fn set_service(&self, name: &str, text: &'static Strings) {
        let same_text = std::ptr::eq(self.text.replace(text), text);
        if same_text && self.service.borrow().as_deref() == Some(name) {
            return;
        }
        self.service.replace(Some(name.into()));
        let image = match service(name) {
            Some(service) => tile_image(&service.image(), name),
            None => {
                let gray = NSColor::colorWithWhite_alpha(1.0, 0.65);
                let icon = symbol("square.and.arrow.up", 24.0, medium(), &gray);
                tile_image(&icon, text.share_menu)
            }
        };
        self.tile.setImage(Some(&image));
    }

    /// Membagikan lewat layanan pilihan, atau lewat menu Bagikan bila layanannya tidak bisa.
    fn share(&self, items: &NSArray) {
        let name = self.service.borrow().clone().unwrap_or_default();
        // SAFETY: isinya NSURL dan NSString, yang diterima semua layanan berbagi.
        let able = |service: &Retained<NSSharingService>| unsafe {
            service.canPerformWithItems(Some(items))
        };
        match service(&name).filter(able) {
            // SAFETY: sama seperti di atas.
            Some(service) => unsafe { service.performWithItems(items) },
            None => show_share_menu(items, &self.tile),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.store.items.borrow().is_empty()
    }

    pub fn place(&self, notch: Size, window: NSSize) {
        self.root.setFrame(NSRect::new(NSPoint::ZERO, window));
        let [tile, panel] = geometry::shelf(notch).map(|rect| rect.in_window(window));
        self.tile.setFrame(tile);
        change(None, || {
            for (border, rect, radius) in [
                (&self.borders[0], tile, 12.0),
                (&self.borders[1], panel, 16.0),
            ] {
                let inset = DASH_WIDTH / 2.0;
                let rect = NSRect::new(
                    NSPoint::new(rect.origin.x + inset, rect.origin.y + inset),
                    NSSize::new(rect.size.width - DASH_WIDTH, rect.size.height - DASH_WIDTH),
                );
                border.setPath(Some(&rounded(rect, radius)));
            }
        });
        self.scroll.setFrame(NSRect::new(
            NSPoint::new(
                panel.origin.x + PANEL_PADDING,
                panel.origin.y + PANEL_PADDING,
            ),
            NSSize::new(
                panel.size.width - 2.0 * PANEL_PADDING,
                panel.size.height - 2.0 * PANEL_PADDING,
            ),
        ));
        let middle = panel.origin.x + panel.size.width / 2.0;
        self.empty_icon.setFrame(NSRect::new(
            NSPoint::new(middle - 20.0, panel.origin.y + panel.size.height / 2.0),
            NSSize::new(40.0, 28.0),
        ));
        self.empty.field.setFrame(NSRect::new(
            NSPoint::new(
                panel.origin.x,
                panel.origin.y + panel.size.height / 2.0 - 30.0,
            ),
            NSSize::new(panel.size.width, 20.0),
        ));
        self.arrange();
    }

    /// Dipanggil tiap tick selama notch terbuka. `target` adalah kotak yang akan menerima drop.
    pub fn show(&self, visible: bool, text: &'static Strings, target: Option<Target>) {
        self.root.setHidden(!visible);
        self.text.set(text);
        self.tile.set_label_once(text.share_files);
        // `Label::set` memunculkan labelnya, juga saat raknya berisi.
        if self.empty.set(text.drop_here) {
            self.empty.field.setHidden(!self.is_empty());
        }
        change(None, || {
            for (border, own) in self.borders.iter().zip([Target::Share, Target::Shelf]) {
                border.setHidden(!visible);
                let color = if target == Some(own) {
                    self.accent.borrow().clone()
                } else {
                    NSColor::colorWithWhite_alpha(1.0, 0.14)
                };
                border.setStrokeColor(Some(&color.CGColor()));
            }
        });
    }

    /// `true` bila isinya diterima.
    pub fn drop_on(self: &Rc<Self>, target: Target, pasteboard: &NSPasteboard) -> bool {
        let items = read(pasteboard);
        if items.is_empty() {
            return false;
        }
        match target {
            Target::Shelf => self.add(items),
            Target::Share => self.share(&objects(&items)),
        }
        true
    }

    fn add(self: &Rc<Self>, new: Vec<Item>) {
        {
            let mut items = self.store.items.borrow_mut();
            for item in new {
                if !items.iter().any(|(_, old)| old.is_same(&item)) {
                    let id = self.store.next_id.get();
                    self.store.next_id.set(id + 1);
                    items.push((id, item));
                }
            }
        }
        self.changed();
    }

    fn remove(self: &Rc<Self>, ids: &HashSet<u64>) {
        let mut items = self.store.items.borrow_mut();
        items.retain(|(id, _)| !ids.contains(id));
        drop(items);
        self.changed();
    }

    /// Mengikuti file yang dipindah, dan membuang yang sudah tidak ada.
    pub fn clean_up(self: &Rc<Self>) {
        let changed = {
            let mut items = self.store.items.borrow_mut();
            let before = items.clone();
            items.retain_mut(|(_, item)| item.locate());
            *items != before
        };
        if changed {
            self.changed();
        }
    }

    fn changed(self: &Rc<Self>) {
        let store = &self.store;
        let items = store.items.borrow();
        shelf::save(
            &store.path,
            items.iter().map(|(_, item)| item.clone()).collect(),
        );
        drop(items);
        store.version.set(store.version.get() + 1);
        self.follow();
    }

    fn rebuild(self: &Rc<Self>) {
        for view in self.views.take() {
            view.removeFromSuperview();
        }
        let items = self.store.items.borrow();
        let views: Vec<_> = items
            .iter()
            .map(|(id, item)| {
                let view = ItemView::new(self, *id, item);
                self.strip.addSubview(&view);
                view
            })
            .collect();
        self.views.replace(views);
        self.selected
            .borrow_mut()
            .retain(|selected| items.iter().any(|(id, _)| id == selected));
        self.empty.field.setHidden(!items.is_empty());
        self.empty_icon.setHidden(!items.is_empty());
        self.scroll.setHidden(items.is_empty());
        drop(items);
        self.arrange();
        self.show_selection();
    }

    fn arrange(&self) {
        let height = self.scroll.frame().size.height;
        let views = self.views.borrow();
        let y = (height - ITEM.height) / 2.0;
        for (index, view) in views.iter().enumerate() {
            view.setFrameOrigin(NSPoint::new(index as f64 * (ITEM.width + ITEM_GAP), y));
        }
        let width = views.len() as f64 * (ITEM.width + ITEM_GAP) - ITEM_GAP;
        self.strip.setFrameSize(NSSize::new(width.max(0.0), height));
    }

    fn select(&self, id: u64, add: bool) {
        {
            let mut selected = self.selected.borrow_mut();
            if add {
                if !selected.remove(&id) {
                    selected.insert(id);
                }
            } else if !selected.contains(&id) {
                // Item yang sudah terpilih tetap terpilih bersama yang lain, supaya semuanya bisa
                // dibawa sekaligus.
                *selected = HashSet::from([id]);
            }
        }
        self.show_selection();
    }

    pub fn clear_selection(&self) {
        self.selected.borrow_mut().clear();
        self.show_selection();
    }

    fn show_selection(&self) {
        let selected = self.selected.borrow();
        for view in self.views.borrow().iter() {
            view.set_selected(selected.contains(&view.ivars().id), &self.accent.borrow());
        }
    }

    fn selected_items(&self) -> Vec<Item> {
        let selected = self.selected.borrow();
        let items = self.store.items.borrow();
        let chosen = items.iter().filter(|(id, _)| selected.contains(id));
        chosen.map(|(_, item)| item.clone()).collect()
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let items = self.selected_items();
        let paths = items.iter().filter_map(Item::path);
        paths.map(Path::to_path_buf).collect()
    }

    fn selected_images(&self) -> Vec<PathBuf> {
        let mut paths = self.selected_paths();
        paths.retain(|path| images::is_image(path));
        paths
    }

    /// File dan tautan terpilih yang bisa dibuka aplikasi lain. Folder tidak termasuk.
    fn urls_to_open(&self) -> Vec<Retained<NSURL>> {
        self.selected_items().iter().filter_map(to_open).collect()
    }

    /// Penentu pilihan aplikasi: item `id`, atau item terpilih pertama yang bisa dibuka.
    fn url_to_open(&self, id: u64) -> Option<Retained<NSURL>> {
        let items = self.store.items.borrow();
        let clicked = items.iter().find(|(item, _)| *item == id);
        clicked
            .and_then(|(_, item)| to_open(item))
            .or_else(|| self.urls_to_open().into_iter().next())
    }

    fn open_selected_with(&self, app: &NSURL) {
        NSWorkspace::sharedWorkspace()
            .openURLs_withApplicationAtURL_configuration_completionHandler(
                &NSArray::from_retained_slice(&self.urls_to_open()),
                app,
                &NSWorkspaceOpenConfiguration::configuration(),
                None,
            );
    }

    /// Memilih aplikasi yang tidak ada di menu.
    fn choose_app(&self, id: u64) {
        let Some(url) = self.url_to_open(id) else {
            return;
        };
        let mtm = self.root.mtm();
        let text = self.text.get();
        let panel = NSOpenPanel::openPanel(mtm);
        // SAFETY: konstanta UniformTypeIdentifiers.
        panel.setAllowedContentTypes(&NSArray::from_slice(&[unsafe { UTTypeApplication }]));
        panel.setDirectoryURL(Some(&file_url(Path::new("/Applications"))));
        panel.setPrompt(Some(&NSString::from_str(text.shelf_menu[0])));
        // SAFETY: tanpa target dan action.
        let always = unsafe {
            let title = NSString::from_str(text.always_open_with);
            NSButton::checkboxWithTitle_target_action(&title, None, None, mtm)
        };
        panel.setAccessoryView(Some(&always));
        panel.setAccessoryViewDisclosed(true);
        let Some(app) = run(&panel).then(|| panel.URL()).flatten() else {
            return;
        };
        if always.state() == NSControlStateValueOn {
            let workspace = NSWorkspace::sharedWorkspace();
            if url.isFileURL() {
                workspace
                    .setDefaultApplicationAtURL_toOpenContentTypeOfFileAtURL_completionHandler(
                        &app, &url, None,
                    );
            } else if let Some(scheme) = url.scheme() {
                workspace.setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
                    &app, &scheme, None,
                );
            }
        }
        self.open_selected_with(&app);
    }

    fn rename(self: &Rc<Self>, id: u64) {
        let items = self.store.items.borrow();
        let item = items.iter().find(|(item, _)| *item == id);
        let Some(old) = item.and_then(|(_, item)| Some(item.path()?.to_path_buf())) else {
            return;
        };
        drop(items);
        let mtm = self.root.mtm();
        let text = self.text.get();
        let panel = NSSavePanel::savePanel(mtm);
        let title = NSString::from_str(text.shelf_menu[10].trim_end_matches('…'));
        panel.setTitle(Some(&title));
        panel.setPrompt(Some(&title));
        let name = old.file_name().unwrap_or_default().to_string_lossy();
        panel.setNameFieldStringValue(&NSString::from_str(&name));
        panel.setDirectoryURL(old.parent().map(file_url).as_deref());
        let new = run(&panel)
            .then(|| panel.URL()?.path())
            .flatten()
            .map(|path| PathBuf::from(path.to_string()));
        let Some(new) = new.filter(|new| *new != old) else {
            return;
        };
        if let Err(error) = fs::rename(&old, &new) {
            eprintln!("gagal mengganti nama {}: {error}", old.display());
            warn(mtm, text.shelf_failures[3]);
            return;
        }
        let mut items = self.store.items.borrow_mut();
        if let Some((_, item)) = items.iter_mut().find(|(item, _)| *item == id) {
            *item = Item::file(new);
        }
        drop(items);
        self.changed();
    }

    /// Menjalankan `make` di thread lain, lalu menitipkan hasilnya di rak. `failure` indeks di
    /// `Strings::shelf_failures`.
    fn process(&self, failure: usize, make: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        let finished = self.store.finished.0.clone();
        let failure = self.text.get().shelf_failures[failure];
        thread::spawn(move || {
            autoreleasepool(|_| match make() {
                // Penerimanya hanya berhenti bersama aplikasi ini.
                Some(path) => drop(finished.send(path)),
                None => DispatchQueue::main().exec_async(move || {
                    let mtm = MainThreadMarker::new().expect("antrean utama ada di main thread");
                    warn(mtm, failure);
                }),
            });
        });
    }

    fn selected_objects(&self) -> Retained<NSArray> {
        objects(&self.selected_items())
    }

    fn open_selected(&self) {
        let workspace = NSWorkspace::sharedWorkspace();
        for item in self.selected_items() {
            match &item {
                Item::File { path, .. } => {
                    workspace.openURL(&file_url(path));
                }
                Item::Link { url } => {
                    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
                        workspace.openURL(&url);
                    }
                }
                Item::Text { .. } => {}
            }
        }
    }

    /// Memilih file untuk dibagikan.
    pub fn choose_files(&self) {
        let panel = NSOpenPanel::openPanel(self.root.mtm());
        panel.setAllowsMultipleSelection(true);
        panel.setCanChooseDirectories(true);
        if run(&panel) {
            let urls: Vec<Retained<AnyObject>> =
                panel.URLs().iter().map(|url| url.into()).collect();
            self.share(&NSArray::from_retained_slice(&urls));
        }
    }
}

/// `true` bila pengguna memilih, bukan membatalkan.
fn run(panel: &NSSavePanel) -> bool {
    // Lihat `Preferences::open`.
    #[expect(deprecated)]
    NSApplication::sharedApplication(panel.mtm()).activateIgnoringOtherApps(true);
    panel.runModal() == NSModalResponseOK
}

fn warn(mtm: MainThreadMarker, message: &str) {
    // Lihat `Preferences::open`.
    #[expect(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(message));
    alert.runModal();
}

/// Alamat yang diberikan ke aplikasi lain. `None` untuk folder dan teks.
fn to_open(item: &Item) -> Option<Retained<NSURL>> {
    match item {
        Item::File { path, .. } => (!path.is_dir()).then(|| file_url(path)),
        Item::Link { url } => NSURL::URLWithString(&NSString::from_str(url)),
        Item::Text { .. } => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Share,
    Shelf,
}

/// Jenis isi yang bisa dititipkan.
pub fn accepted_types() -> [&'static NSString; 3] {
    // SAFETY: konstanta AppKit.
    unsafe {
        [
            NSPasteboardTypeFileURL,
            NSPasteboardTypeURL,
            NSPasteboardTypeString,
        ]
    }
}

/// Isi pasteboard sebagai item. Setiap bagiannya dibaca sebagai file, lalu tautan, lalu teks.
fn read(pasteboard: &NSPasteboard) -> Vec<Item> {
    let Some(parts) = pasteboard.pasteboardItems() else {
        return Vec::new();
    };
    let [file, link, text] = accepted_types();
    parts
        .iter()
        .filter_map(|part| {
            if let Some(url) = part.stringForType(file) {
                let path = NSURL::URLWithString(&url)?.filePathURL()?.path()?;
                return Some(Item::file(path.to_string().into()));
            }
            if let Some(url) = part.stringForType(link) {
                return Some(Item::Link {
                    url: url.to_string(),
                });
            }
            let text = part.stringForType(text)?.to_string();
            if text.trim().is_empty() {
                return None;
            }
            let address = text.trim();
            let is_link = ["http://", "https://"]
                .iter()
                .any(|scheme| address.starts_with(scheme))
                && !address.contains(char::is_whitespace);
            Some(if is_link {
                Item::Link {
                    url: address.to_string(),
                }
            } else {
                Item::Text { text }
            })
        })
        .collect()
}

fn writer(item: &Item) -> Retained<ProtocolObject<dyn NSPasteboardWriting>> {
    let link = |url: &str| NSURL::URLWithString(&NSString::from_str(url));
    let url = match item {
        Item::File { path, .. } => Some(file_url(path)),
        Item::Link { url } => link(url),
        Item::Text { .. } => None,
    };
    match (url, item) {
        (Some(url), _) => ProtocolObject::from_retained(url),
        (None, Item::Text { text } | Item::Link { url: text }) => {
            ProtocolObject::from_retained(NSString::from_str(text))
        }
        (None, Item::File { .. }) => unreachable!("file selalu punya URL"),
    }
}

/// Untuk layanan berbagi.
fn objects(items: &[Item]) -> Retained<NSArray> {
    let objects: Vec<Retained<AnyObject>> = items
        .iter()
        .map(|item| {
            let url = match item {
                Item::File { path, .. } => Some(file_url(path)),
                Item::Link { url } => NSURL::URLWithString(&NSString::from_str(url)),
                Item::Text { .. } => None,
            };
            match (url, item) {
                (Some(url), _) => url.into(),
                (None, Item::Text { text }) => NSString::from_str(text).into(),
                (None, item) => NSString::from_str(&item.name()).into(),
            }
        })
        .collect();
    NSArray::from_retained_slice(&objects)
}

/// Layanan berbagi untuk tautan dan teks. Urutannya dari macOS.
fn services() -> Vec<Retained<NSSharingService>> {
    let link = NSURL::URLWithString(ns_string!("https://example.com"));
    let link = link.expect("alamatnya valid");
    let items = NSArray::from_retained_slice(&[link.into(), ns_string!("Teks").retain().into()]);
    // SAFETY: isinya NSURL dan NSString. Penggantinya hanya memberi menu, bukan daftar layanannya.
    #[expect(deprecated)]
    let services = unsafe { NSSharingService::sharingServicesForItems(&items) };
    services.to_vec()
}

/// Isi pilihan "Bagikan lewat". Nama kosong di akhir berarti menu Bagikan.
pub fn service_names() -> Vec<String> {
    let services = services();
    let names = services.iter().map(|service| service.title().to_string());
    names.chain([String::new()]).collect()
}

fn service(name: &str) -> Option<Retained<NSSharingService>> {
    services()
        .into_iter()
        .find(|service| service.title().to_string() == name)
}

fn show_share_menu(items: &NSArray, view: &NSView) {
    // SAFETY: isinya NSURL dan NSString, yang diterima semua layanan berbagi.
    let picker =
        unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), items) };
    picker.showRelativeToRect_ofView_preferredEdge(view.bounds(), view, NSRectEdge::MinY);
}

/// Arsip ZIP di folder file pertamanya.
fn compress(paths: &[PathBuf]) -> Option<PathBuf> {
    let first = paths.first()?;
    let dir = first.parent()?;
    let stem = if paths.len() == 1 {
        first.file_stem()?.to_string_lossy().into_owned()
    } else {
        "Archive".to_string()
    };
    let archive = free_path(dir, &stem, "zip");
    // `zip` menyimpan path relatif, jadi dijalankan dari folder setiap filenya.
    for path in paths {
        let status = Command::new("/usr/bin/zip")
            .args(["-qry", "-X"])
            .arg(&archive)
            .arg(path.file_name()?)
            .current_dir(path.parent()?)
            .status();
        if !status.is_ok_and(|status| status.success()) {
            eprintln!("gagal mengompres {}", path.display());
            return None;
        }
    }
    Some(archive)
}

fn icon(item: &Item) -> Retained<NSImage> {
    let name = match item {
        Item::File { path, .. } => {
            let path = NSString::from_str(&path.to_string_lossy());
            return NSWorkspace::sharedWorkspace().iconForFile(&path);
        }
        Item::Link { .. } => "link",
        Item::Text { .. } => "text.alignleft",
    };
    image(NSSize::new(ICON, ICON), || {
        NSColor::colorWithWhite_alpha(1.0, 0.12).setFill();
        let square = NSRect::new(NSPoint::ZERO, NSSize::new(ICON, ICON));
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(square, 12.0, 12.0).fill();
        let icon = symbol(name, 24.0, medium(), &NSColor::whiteColor());
        let size = icon.size();
        icon.drawInRect(NSRect::new(
            NSPoint::new((ICON - size.width) / 2.0, (ICON - size.height) / 2.0),
            size,
        ));
    })
}

/// Isi kotak berbagi: ikon layanannya di dalam lingkaran, dan namanya.
fn tile_image(icon: &NSImage, name: &str) -> Retained<NSImage> {
    const CIRCLE: f64 = 55.0;
    const SERVICE_ICON: f64 = 34.0;
    // SAFETY: konstanta AppKit.
    let font = NSFont::systemFontOfSize_weight(13.0, unsafe { NSFontWeightSemibold });
    let text = text_size(name, &font);
    let size = NSSize::new(CIRCLE.max(text.width), CIRCLE + 5.0 + text.height);
    image(size, || {
        let left = (size.width - CIRCLE) / 2.0;
        let circle = NSRect::new(
            NSPoint::new(left, size.height - CIRCLE),
            NSSize::new(CIRCLE, CIRCLE),
        );
        NSColor::colorWithWhite_alpha(1.0, 0.09).setFill();
        NSBezierPath::bezierPathWithOvalInRect(circle).fill();
        let NSSize { width, height } = icon.size();
        let scale = SERVICE_ICON / width.max(height);
        let shape = NSSize::new(width * scale, height * scale);
        icon.drawInRect(NSRect::new(
            NSPoint::new(
                left + (CIRCLE - shape.width) / 2.0,
                circle.origin.y + (CIRCLE - shape.height) / 2.0,
            ),
            shape,
        ));
        let color = NSColor::colorWithWhite_alpha(1.0, 0.8);
        let origin = NSPoint::new((size.width - text.width) / 2.0, 0.0);
        draw_text(name, &font, &color, origin);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_files_links_and_text() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        let file = std::env::temp_dir().join(format!("notch-tail-drop-{}", std::process::id()));
        fs::write(&file, "isi").unwrap();
        let items = [
            Item::file(file.clone()),
            Item::Link {
                url: "https://example.com/".into(),
            },
            Item::Text {
                text: "catatan".into(),
            },
        ];
        let writers: Vec<_> = items.iter().map(writer).collect();
        pasteboard.clearContents();
        assert!(pasteboard.writeObjects(&NSArray::from_retained_slice(&writers)));
        let result = read(&pasteboard);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].name(), items[0].name());
        assert_eq!(result[1..], items[1..]);
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn copied_addresses_become_links() {
        let pasteboard = NSPasteboard::pasteboardWithUniqueName();
        for (text, is_link) in [
            ("https://example.com/a", true),
            ("https://example.com lihat ini", false),
            ("example.com", false),
        ] {
            pasteboard.clearContents();
            pasteboard.setString_forType(&NSString::from_str(text), accepted_types()[2]);
            let item = &read(&pasteboard)[0];
            assert_eq!(matches!(item, Item::Link { .. }), is_link, "{text}");
        }
        pasteboard.clearContents();
        pasteboard.setString_forType(ns_string!("  \n"), accepted_types()[2]);
        assert!(read(&pasteboard).is_empty());
    }

    #[test]
    fn archives_do_not_overwrite_each_other() {
        let dir = std::env::temp_dir().join(format!("notch-tail-zip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("catatan.txt");
        fs::write(&file, "isi").unwrap();
        let first = compress(std::slice::from_ref(&file)).unwrap();
        let second = compress(&[file]).unwrap();
        assert_eq!(first, dir.join("catatan.zip"));
        assert_eq!(second, dir.join("catatan 2.zip"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
