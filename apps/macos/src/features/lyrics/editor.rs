//! Jendela lirik: mencari lirik lagu yang sedang diputar di semua layanan, lalu memilih salah satu
//! hasilnya atau mengeditnya sendiri.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSAlertThirdButtonReturn, NSApplication,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSButton, NSColor, NSControlTextEditingDelegate,
    NSEventModifierFlags, NSFont, NSFontWeightRegular, NSFontWeightSemibold, NSLineBreakMode,
    NSScrollView, NSTableCellView, NSTableColumn, NSTableView, NSTableViewDataSource,
    NSTableViewDelegate, NSTextField, NSTextView, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSIndexSet, NSInteger, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect,
    NSSize, NSString, ns_string,
};

use crate::features::music::{Command, Playback};
use crate::utils::drawing::symbol;
use notch_tail_core::features::lyrics::editor::{Draft, Row, SHIFTS_MS, Shown, next_line};
use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::music::sync::{self, Lyrics};
use notch_tail_core::strings::Strings;

const WINDOW: NSSize = NSSize::new(900.0, 560.0);
const MIN_WINDOW: NSSize = NSSize::new(860.0, 400.0);
const MARGIN: f64 = 20.0;
const SPACING: f64 = 8.0;
/// Lebar kolom pencarian.
const SIDE: f64 = 280.0;
const ROW: f64 = 24.0;
const LINE: f64 = 17.0;
const RESULT_ROW: f64 = 42.0;
const POSITION_WIDTH: f64 = 56.0;

pub struct Controls {
    window: Retained<NSWindow>,
    title: Retained<NSTextField>,
    artist: Retained<NSTextField>,
    search_status: Retained<NSTextField>,
    table: Retained<NSTableView>,
    song: Retained<NSTextField>,
    text_view: Retained<NSTextView>,
    play: Retained<NSButton>,
    position: Retained<NSTextField>,
    /// Hanya berguna selama lagu yang diedit masih diputar.
    playing_only: Vec<Retained<NSButton>>,
    save: Retained<NSButton>,
    status: Retained<NSTextField>,

    text: &'static Strings,
    draft: RefCell<Draft>,
    /// Tulisan yang sedang tampil.
    shown: RefCell<Option<Shown>>,
    /// Pilihan di tabel berubah karena isinya diurutkan lagi, bukan oleh pengguna.
    is_refilling: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject boleh di-subclass, dan Editor tidak mengimplementasikan Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Controls]
    pub struct Editor;

    unsafe impl NSObjectProtocol for Editor {}

    impl Editor {
        #[unsafe(method(searchLyrics:))]
        fn search(&self, _sender: &AnyObject) {
            self.start_search();
        }

        // Baris yang sudah terpilih bisa diklik lagi, misalnya setelah liriknya gagal diambil.
        #[unsafe(method(chooseAgain:))]
        fn choose_again(&self, table: &NSTableView) {
            // -1 di luar semua baris.
            let row = table.clickedRow() as usize;
            self.ivars().draft.borrow_mut().choose(row);
        }

        #[unsafe(method(playLine:))]
        fn play_line(&self, _sender: &AnyObject) {
            let mut draft = self.ivars().draft.borrow_mut();
            draft.play_from(&self.current_text(), self.cursor());
        }

        #[unsafe(method(stampLine:))]
        fn stamp_line(&self, _sender: &AnyObject) {
            let stamped = {
                let draft = self.ivars().draft.borrow();
                draft.stamped(&self.current_text(), self.cursor())
            };
            let Some((Range { start, end }, line)) = stamped else {
                return;
            };
            self.replace(NSRange::new(start, end - start), &line);
            let next = next_line(&self.current_text(), start);
            self.select(NSRange::new(next, 0));
        }

        // `tag` adalah geserannya dalam milidetik.
        #[unsafe(method(shiftLyrics:))]
        fn shift_lyrics(&self, button: &NSButton) {
            let selection = self.ivars().text_view.selectedRange();
            self.replace_all(&lrc::shift(&self.current_text(), button.tag() as i64));
            self.select(selection);
        }

        #[unsafe(method(saveLyrics:))]
        fn save_lyrics(&self, _sender: &AnyObject) {
            self.save();
        }
    }

    unsafe impl NSControlTextEditingDelegate for Editor {}

    unsafe impl NSTableViewDataSource for Editor {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table: &NSTableView) -> NSInteger {
            self.ivars().draft.borrow().rows().len() as NSInteger
        }
    }

    unsafe impl NSTableViewDelegate for Editor {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_row(
            &self,
            _table: &NSTableView,
            _column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            let draft = self.ivars().draft.borrow();
            let row = draft.rows().get(row as usize);
            row.map(|row| result_view(self.mtm(), row))
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_did_change(&self, _notification: &NSNotification) {
            let ivars = self.ivars();
            if ivars.is_refilling.get() {
                return;
            }
            // -1 bila tidak ada yang dipilih.
            let row = ivars.table.selectedRow() as usize;
            ivars.draft.borrow_mut().choose(row);
        }
    }
);

impl Editor {
    pub fn new(
        mtm: MainThreadMarker,
        delegate: &ProtocolObject<dyn NSWindowDelegate>,
        text: &'static Strings,
        sync: Arc<Mutex<sync::State>>,
        commands: Sender<Command>,
        cache_dir: PathBuf,
    ) -> Retained<Self> {
        // SAFETY: jendela dimiliki oleh Retained, jadi jangan dilepas AppKit saat ditutup.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::ZERO, WINDOW),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Resizable,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str(text.editor_title));
        window.setContentMinSize(MIN_WINDOW);
        window.setDelegate(Some(delegate));
        let content = window.contentView().expect("jendela baru punya isi");
        let form = Form {
            mtm,
            content: &content,
        };

        // Kolom pencarian.
        let top = WINDOW.height - MARGIN;
        let above = NSAutoresizingMaskOptions::ViewMinYMargin;
        let title = form.field(text.song_title, top - ROW);
        let artist = form.field(text.artist, top - 2.0 * ROW - SPACING);
        let y = top - 3.0 * ROW - 2.0 * SPACING;
        let search = form.button(text.search, sel!(searchLyrics:));
        let width = search.frame().size.width;
        form.put(&search, MARGIN + SIDE - width, y, width, ROW, above);
        let search_status = form.label(11.0, false);
        let room = SIDE - width - SPACING;
        form.put(&search_status, MARGIN, y + 4.0, room, 15.0, above);
        let table = NSTableView::new(mtm);
        let column = NSTableColumn::new(mtm);
        column.setWidth(SIDE);
        table.addTableColumn(&column);
        table.setHeaderView(None);
        table.setRowHeight(RESULT_ROW);
        let results = NSScrollView::new(mtm);
        results.setHasVerticalScroller(true);
        results.setDocumentView(Some(&table));
        form.border(&results);
        let height = y - SPACING - MARGIN;
        let tall = NSAutoresizingMaskOptions::ViewHeightSizable;
        form.put(&results, MARGIN, MARGIN, SIDE, height, tall);

        // Kolom editor, dari bawah ke atas.
        let left = MARGIN + SIDE + MARGIN;
        let right = WINDOW.width - MARGIN;
        let wide = NSAutoresizingMaskOptions::ViewWidthSizable;
        let fixed = NSAutoresizingMaskOptions::empty();
        let save = form.button(text.save, sel!(saveLyrics:));
        command_key(&save, "s");
        let refetch = form.button(text.fetch_again, sel!(refetchLyrics:));
        let mut x = right;
        for button in [&save, &refetch] {
            let width = button.frame().size.width;
            x -= width;
            let mask = NSAutoresizingMaskOptions::ViewMinXMargin;
            form.put(button, x, MARGIN, width, ROW, mask);
            x -= SPACING;
        }
        let status = form.label(11.0, false);
        form.put(&status, left, MARGIN + 4.0, x - left, 15.0, wide);

        let mut y = MARGIN + ROW + MARGIN;
        let mut x = left;
        for (index, shift) in SHIFTS_MS.into_iter().enumerate() {
            if index % 2 == 0 {
                let label = form.label(13.0, false);
                let title = [text.appear_sooner, text.appear_later][index / 2];
                label.setStringValue(&NSString::from_str(title));
                label.sizeToFit();
                let width = label.frame().size.width;
                form.put(&label, x, y + 4.0, width, LINE, fixed);
                x += width + SPACING;
            }
            let title = text.seconds[usize::from(shift.abs() < 500)];
            let button = form.button(title, sel!(shiftLyrics:));
            button.setTag(shift as isize);
            let width = button.frame().size.width;
            form.put(&button, x, y, width, ROW, fixed);
            x += width + if index == 1 { MARGIN } else { SPACING };
        }

        y += ROW + SPACING;
        let play = form.button("", sel!(playPause:));
        form.put(&play, left, y, 36.0, ROW, fixed);
        let position = form.label(13.0, false);
        // SAFETY: konstanta AppKit.
        let regular = unsafe { NSFontWeightRegular };
        let digits = NSFont::monospacedDigitSystemFontOfSize_weight(13.0, regular);
        position.setFont(Some(&digits));
        let mut x = left + 36.0 + SPACING;
        form.put(&position, x, y + 4.0, POSITION_WIDTH, LINE, fixed);
        x += POSITION_WIDTH + SPACING;
        let play_line = form.button(text.play_line, sel!(playLine:));
        let stamp = form.button(text.stamp_line, sel!(stampLine:));
        command_key(&stamp, "\r");
        for button in [&play_line, &stamp] {
            let width = button.frame().size.width;
            form.put(button, x, y, width, ROW, fixed);
            x += width + SPACING;
        }

        y += ROW + 12.0;
        let song = form.label(13.0, true);
        // Durasinya di ujung kanan harus tetap terbaca.
        song.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        form.put(&song, left, top - 20.0, right - left, LINE, wide | above);
        let scroll = NSTextView::scrollableTextView(mtm);
        form.border(&scroll);
        let height = top - 20.0 - SPACING - y;
        form.put(&scroll, left, y, right - left, height, wide | tall);
        let text_view = scroll
            .documentView()
            .and_then(|view| view.downcast::<NSTextView>().ok())
            .expect("isinya text view");
        text_view.setRichText(false);
        text_view.setFont(Some(&digits));
        text_view.setAllowsUndo(true);
        text_view.setTextContainerInset(NSSize::new(4.0, 8.0));
        // Teks lirik harus persis seperti yang diketik.
        text_view.setAutomaticQuoteSubstitutionEnabled(false);
        text_view.setAutomaticDashSubstitutionEnabled(false);
        text_view.setAutomaticTextReplacementEnabled(false);
        text_view.setAutomaticSpellingCorrectionEnabled(false);
        text_view.setContinuousSpellCheckingEnabled(false);
        let name = NSString::from_str(text.editor_title);
        text_view.setAccessibilityLabel(Some(&name));

        let this = Self::alloc(mtm).set_ivars(Controls {
            window,
            title,
            artist,
            search_status,
            table,
            song,
            text_view,
            play: play.clone(),
            position,
            playing_only: vec![play, play_line, stamp, refetch],
            save,
            status,
            text,
            draft: RefCell::new(Draft::new(text, sync, commands, cache_dir)),
            shown: RefCell::default(),
            is_refilling: Cell::default(),
        });
        // SAFETY: signature init milik NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let ivars = this.ivars();
        // SAFETY: semua kontrol ini dimiliki Editor, yang punya action dan delegate-nya. Tombol
        // putar dan ambil ulang tanpa target, jadi action-nya sampai ke delegate aplikasi.
        unsafe {
            for view in content.subviews().iter() {
                let button = view.downcast::<NSButton>().ok();
                let own = |action: Sel| this.class().instance_method(action).is_some();
                if let Some(button) = button.filter(|button| button.action().is_some_and(own)) {
                    button.setTarget(Some(&this));
                }
            }
            for field in [&ivars.title, &ivars.artist] {
                field.setTarget(Some(&this));
                field.setAction(Some(sel!(searchLyrics:)));
            }
            ivars.table.setTarget(Some(&this));
            ivars.table.setAction(Some(sel!(chooseAgain:)));
            ivars
                .table
                .setDataSource(Some(ProtocolObject::from_ref(&*this)));
            ivars
                .table
                .setDelegate(Some(ProtocolObject::from_ref(&*this)));
        }
        this.refresh(None);
        this
    }

    pub fn is_open(&self) -> bool {
        self.ivars().window.isVisible()
    }

    /// Jendelanya, selama dipakai.
    pub fn in_use(&self) -> Option<&NSWindow> {
        let window = &*self.ivars().window;
        window.isMainWindow().then_some(window)
    }

    pub fn owns(&self, window: &NSWindow) -> bool {
        *self.ivars().window == *window
    }

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.ivars().draft.borrow().is_editing(track_id)
    }

    /// `top` adalah batas atas jendela, supaya tidak tertutup notch.
    pub fn open(&self, top: f64) {
        let window = &self.ivars().window;
        if !self.is_open() {
            window.center();
            let NSRect { origin, size } = window.frame();
            let y = origin.y.min(top - size.height).max(0.0);
            window.setFrameOrigin(NSPoint::new(origin.x, y));
        }
        // Alasannya sama dengan jendela pengaturan.
        #[expect(deprecated)]
        NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None);
    }

    /// Mengikuti lagu yang sedang diputar, kecuali masih ada perubahan yang belum disimpan.
    pub fn follow(&self, playback: Option<&Playback>, lyrics: Lyrics, offset_ms: i64) {
        let ivars = self.ivars();
        let current = self.current_text();
        let changes = {
            let mut draft = ivars.draft.borrow_mut();
            draft.follow(&current, playback, lyrics, offset_ms)
        };
        if let Some(track) = changes.track {
            ivars.title.setStringValue(&NSString::from_str(&track.name));
            let artist = NSString::from_str(&track.artist);
            ivars.artist.setStringValue(&artist);
        }
        if let Some(text) = changes.loaded {
            ivars.text_view.setString(&NSString::from_str(&text));
            if let Some(undo) = ivars.text_view.undoManager() {
                undo.removeAllActions();
            }
            self.select(NSRange::new(0, 0));
        }
        if let Some(text) = changes.picked {
            self.replace_all(&text);
            self.select(NSRange::new(0, 0));
        }
        if changes.results {
            self.refill_table();
        }
        self.refresh(playback);
    }

    pub fn has_changes(&self) -> bool {
        self.is_open() && self.is_edited()
    }

    fn is_edited(&self) -> bool {
        self.ivars().draft.borrow().is_edited(&self.current_text())
    }

    /// Isi editor tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    pub fn discard(&self) {
        let current = self.current_text();
        self.ivars().draft.borrow_mut().discard(&current);
    }

    /// Menawarkan untuk menyimpan perubahan. `false` bila jendelanya harus tetap terbuka.
    pub fn may_close(&self) -> bool {
        if !self.has_changes() {
            return true;
        }
        let text = self.ivars().text;
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(text.unsaved));
        for title in [text.save, text.cancel, text.do_not_save] {
            alert.addButtonWithTitle(&NSString::from_str(title));
        }
        let answer = alert.runModal();
        if answer == NSAlertFirstButtonReturn {
            self.save();
            !self.has_changes()
        } else {
            answer == NSAlertThirdButtonReturn
        }
    }

    fn save(&self) {
        let current = self.current_text();
        self.ivars().draft.borrow_mut().save(&current);
    }

    fn start_search(&self) {
        let ivars = self.ivars();
        let [name, artist] =
            [&ivars.title, &ivars.artist].map(|field| field.stringValue().to_string());
        ivars.draft.borrow_mut().search(&name, &artist);
        self.refill_table();
    }

    /// Mengisi ulang tabel tanpa mengubah hasil yang dipilih.
    fn refill_table(&self) {
        let ivars = self.ivars();
        ivars.is_refilling.set(true);
        ivars.table.reloadData();
        let row = ivars.draft.borrow().chosen();
        let rows = row.map_or_else(NSIndexSet::new, NSIndexSet::indexSetWithIndex);
        ivars
            .table
            .selectRowIndexes_byExtendingSelection(&rows, false);
        ivars.is_refilling.set(false);
    }

    fn current_text(&self) -> String {
        self.ivars().text_view.string().to_string()
    }

    /// Letak kursor teksnya. Satuan NSRange sama dengan satuan `Draft`.
    fn cursor(&self) -> usize {
        self.ivars().text_view.selectedRange().location
    }

    fn select(&self, range: NSRange) {
        let view = &self.ivars().text_view;
        view.setSelectedRange(range);
        view.scrollRangeToVisible(range);
    }

    fn replace_all(&self, text: &str) {
        let length = self.ivars().text_view.string().length();
        self.replace(NSRange::new(0, length), text);
    }

    /// Lewat jalur yang sama dengan ketikan, supaya bisa di-undo.
    fn replace(&self, range: NSRange, text: &str) {
        let view = &self.ivars().text_view;
        let text = NSString::from_str(text);
        view.breakUndoCoalescing();
        if view.shouldChangeTextInRange_replacementString(range, Some(&text)) {
            view.replaceCharactersInRange_withString(range, &text);
            view.didChangeText();
        }
    }

    /// Menyamakan tulisan dan tombolnya. Yang tidak berubah tidak disentuh.
    fn refresh(&self, playback: Option<&Playback>) {
        let ivars = self.ivars();
        let shown = ivars.draft.borrow().shown(&self.current_text(), playback);
        let old = ivars.shown.replace(Some(shown.clone()));
        let old = old.as_ref();
        if old == Some(&shown) {
            return;
        }
        let song = format!("{} {}", shown.song, shown.duration);
        for (label, value) in [
            (&ivars.song, song.trim_end()),
            (&ivars.position, &shown.position),
            (&ivars.status, &shown.status),
            (&ivars.search_status, &shown.search_status),
        ] {
            let value = NSString::from_str(value);
            if label.stringValue() != value {
                label.setStringValue(&value);
            }
        }
        for (label, value) in [
            (&ivars.status, &shown.status),
            (&ivars.search_status, &shown.search_status),
        ] {
            label.setToolTip(Some(&NSString::from_str(value)));
        }
        for button in &ivars.playing_only {
            button.setEnabled(shown.is_current);
        }
        ivars.save.setEnabled(shown.is_edited);
        if old.is_none_or(|old| old.playing != shown.playing) {
            let (icon, name) = if shown.playing {
                ("pause.fill", ivars.text.pause)
            } else {
                ("play.fill", ivars.text.play)
            };
            // SAFETY: konstanta AppKit.
            let regular = unsafe { NSFontWeightRegular };
            let icon = symbol(icon, 12.0, regular, &NSColor::labelColor());
            ivars.play.setImage(Some(&icon));
            let name = NSString::from_str(name);
            ivars.play.setAccessibilityLabel(Some(&name));
        }
    }
}

/// Satu hasil pencarian: judulnya, lalu durasi, layanan, dan artisnya.
fn result_view(mtm: MainThreadMarker, Row { title, details }: &Row) -> Retained<NSView> {
    let cell = NSTableCellView::new(mtm);
    cell.setFrameSize(NSSize::new(SIDE, RESULT_ROW));
    let form = Form {
        mtm,
        content: &cell,
    };
    for (size, value, y, height) in [(13.0, title, 21.0, LINE), (11.0, details, 5.0, 14.0)] {
        let label = form.label(size, false);
        if size < 13.0 {
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        let value = NSString::from_str(value);
        label.setStringValue(&value);
        label.setToolTip(Some(&value));
        let wide = NSAutoresizingMaskOptions::ViewWidthSizable;
        form.put(&label, 2.0, y, SIDE - 4.0, height, wide);
    }
    Retained::into_super(cell)
}

fn command_key(button: &NSButton, key: &str) {
    button.setKeyEquivalent(&NSString::from_str(key));
    button.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    let shown = if key == "\r" { "↩" } else { "S" };
    button.setToolTip(Some(&NSString::from_str(&format!("⌘{shown}"))));
}

struct Form<'a> {
    mtm: MainThreadMarker,
    content: &'a NSView,
}

impl Form<'_> {
    fn put(
        &self,
        view: &NSView,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        mask: NSAutoresizingMaskOptions,
    ) {
        view.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)));
        view.setAutoresizingMask(mask);
        self.content.addSubview(view);
    }

    fn field(&self, name: &str, y: f64) -> Retained<NSTextField> {
        let field = NSTextField::textFieldWithString(ns_string!(""), self.mtm);
        let name = NSString::from_str(name);
        field.setPlaceholderString(Some(&name));
        field.setAccessibilityLabel(Some(&name));
        if let Some(cell) = field.cell() {
            // Hanya tombol Return yang memulai pencarian, bukan setiap pindah ke kolom lain.
            cell.setSendsActionOnEndEditing(false);
            cell.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            cell.setScrollable(true);
        }
        let above = NSAutoresizingMaskOptions::ViewMinYMargin;
        self.put(&field, MARGIN, y, SIDE, ROW, above);
        field
    }

    fn label(&self, size: f64, bold: bool) -> Retained<NSTextField> {
        let label = NSTextField::labelWithString(ns_string!(""), self.mtm);
        // SAFETY: konstanta AppKit.
        let weight = unsafe {
            if bold {
                NSFontWeightSemibold
            } else {
                NSFontWeightRegular
            }
        };
        label.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        label
    }

    /// Belum punya target.
    fn button(&self, title: &str, action: Sel) -> Retained<NSButton> {
        // SAFETY: action-nya ada di Editor atau di delegate aplikasi.
        let button = unsafe {
            let title = NSString::from_str(title);
            NSButton::buttonWithTitle_target_action(&title, None, Some(action), self.mtm)
        };
        button.sizeToFit();
        button
    }

    fn border(&self, scroll: &NSScrollView) {
        scroll.setBorderType(objc2_app_kit::NSBorderType::LineBorder);
    }
}
