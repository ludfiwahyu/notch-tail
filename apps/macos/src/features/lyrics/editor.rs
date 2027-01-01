//! Jendela lirik: mencari lirik lagu yang sedang diputar di semua layanan, lalu memilih salah satu
//! hasilnya atau mengeditnya sendiri.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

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

use crate::features::music::{Command, Playback, Track};
use crate::utils::drawing::symbol;
use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::lyrics::search::{self, Candidate, Service};
use notch_tail_core::features::music::sync::{self, Lyrics};
use notch_tail_core::strings::Strings;
use notch_tail_core::utils::time;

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
/// Geseran semua waktu, dari yang membuat lirik muncul lebih cepat.
const SHIFTS_MS: [isize; 4] = [-500, -100, 100, 500];

type Found = (Service, Result<Vec<Candidate>, ureq::Error>);
type Downloaded = Result<Option<String>, ureq::Error>;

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
    sync: Arc<Mutex<sync::State>>,
    commands: Sender<Command>,
    cache_dir: PathBuf,

    /// Lagu yang liriknya sedang diedit.
    track: RefCell<Option<Track>>,
    is_playing_track: Cell<bool>,
    /// Lirik lagu itu masih dicari di background.
    is_loading: Cell<bool>,
    /// Keadaan tombol putar yang sedang tampil.
    shows_pause: Cell<Option<bool>>,
    offset_ms: Cell<i64>,
    /// Isi editor saat terakhir dimuat atau disimpan.
    saved: RefCell<String>,
    /// Isi editor saat keterangannya terakhir diperbarui.
    described: RefCell<String>,
    /// Kabar terakhir untuk pengguna, sampai teksnya berubah.
    message: Cell<&'static str>,

    /// Hasil dari setiap layanan selama pencarian berjalan.
    found: RefCell<Option<Receiver<Found>>>,
    /// Judul dan artis yang dicari.
    wanted: RefCell<Option<Track>>,
    candidates: RefCell<Vec<Candidate>>,
    failed: RefCell<Vec<Service>>,
    chosen: RefCell<Option<Candidate>>,
    download: RefCell<Option<Receiver<Downloaded>>>,
    /// Teks dari hasil yang dipilih, untuk mengetahui apakah pengguna mengubahnya.
    picked: RefCell<Option<(Service, String)>>,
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

        #[unsafe(method(playLine:))]
        fn play_line(&self, _sender: &AnyObject) {
            let (_, line) = self.current_line();
            let Some(time) = lrc::time_of(&line) else {
                self.say(self.ivars().text.line_without_time);
                return;
            };
            let playing = {
                let mut state = self.ivars().sync.lock().unwrap();
                state.seek(time);
                state.playback().is_some_and(|playback| playback.playing)
            };
            self.send(Command::Seek(time));
            if !playing {
                self.send(Command::PlayPause);
            }
        }

        #[unsafe(method(stampLine:))]
        fn stamp_line(&self, _sender: &AnyObject) {
            let ivars = self.ivars();
            let position = ivars.sync.lock().unwrap().playback().map(Playback::position_ms);
            let Some(position) = position else {
                return;
            };
            let (range, line) = self.current_line();
            // Barisnya muncul di notch tepat saat tombol ini ditekan.
            self.replace(range, &lrc::stamp(&line, position + ivars.offset_ms.get()));
            let text = ivars.text_view.string().to_string();
            self.select(NSRange::new(next_line(&text, range.location), 0));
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
            self.ivars().candidates.borrow().len() as NSInteger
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
            let candidates = self.ivars().candidates.borrow();
            let candidate = candidates.get(row as usize);
            candidate.map(|candidate| result_view(self.mtm(), candidate, self.ivars().text))
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_did_change(&self, _notification: &NSNotification) {
            let ivars = self.ivars();
            if ivars.is_refilling.get() {
                return;
            }
            // -1 bila tidak ada yang dipilih.
            let row = ivars.table.selectedRow() as usize;
            let candidate = ivars.candidates.borrow().get(row).cloned();
            if candidate.is_some() && candidate != *ivars.chosen.borrow() {
                self.choose(candidate.expect("sudah dicek"));
            }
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
            button.setTag(shift);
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
            sync,
            commands,
            cache_dir,
            track: RefCell::default(),
            is_playing_track: Cell::default(),
            is_loading: Cell::default(),
            shows_pause: Cell::default(),
            offset_ms: Cell::default(),
            saved: RefCell::default(),
            described: RefCell::default(),
            message: Cell::default(),
            found: RefCell::default(),
            wanted: RefCell::default(),
            candidates: RefCell::default(),
            failed: RefCell::default(),
            chosen: RefCell::default(),
            download: RefCell::default(),
            picked: RefCell::default(),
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
            ivars
                .table
                .setDataSource(Some(ProtocolObject::from_ref(&*this)));
            ivars
                .table
                .setDelegate(Some(ProtocolObject::from_ref(&*this)));
        }
        this.refresh();
        this
    }

    pub fn is_open(&self) -> bool {
        self.ivars().window.isVisible()
    }

    pub fn owns(&self, window: &NSWindow) -> bool {
        *self.ivars().window == *window
    }

    pub fn is_editing(&self, track_id: &str) -> bool {
        let track = self.ivars().track.borrow();
        track.as_ref().is_some_and(|track| track.id == track_id)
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
        ivars.offset_ms.set(offset_ms);
        self.receive_candidates();
        self.receive_lyrics();
        // AppKit tidak memberi tahu delegate saat perubahan di-undo.
        if self.current_text() != *ivars.described.borrow() {
            self.say("");
        }

        let is_loading = matches!(lyrics, Lyrics::Searching | Lyrics::Offline);
        let is_same = |track: &Track| {
            let edited = ivars.track.borrow();
            edited.as_ref().is_some_and(|edited| edited.id == track.id)
        };
        let mut is_current = playback.is_some_and(|playback| is_same(&playback.track));
        if let Some(playback) = playback
            && !self.is_edited()
            && (!is_current || ivars.is_loading.get() != is_loading)
        {
            ivars.is_loading.set(is_loading);
            self.load(&playback.track, !is_current);
            is_current = true;
        }
        if ivars.is_playing_track.replace(is_current) != is_current {
            self.refresh();
        }

        let playback = playback.filter(|_| is_current);
        let position = playback.map_or(String::new(), |playback| {
            let position = playback.position_ms().max(0);
            format!("{}.{}", time::clock(position), position % 1000 / 100)
        });
        ivars
            .position
            .setStringValue(&NSString::from_str(&position));
        let playing = playback.is_some_and(|playback| playback.playing);
        if ivars.shows_pause.replace(Some(playing)) != Some(playing) {
            let (icon, name) = if playing {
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

    pub fn has_changes(&self) -> bool {
        self.is_open() && self.is_edited()
    }

    fn is_edited(&self) -> bool {
        self.current_text() != *self.ivars().saved.borrow()
    }

    /// Isi editor tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    pub fn discard(&self) {
        self.ivars().saved.replace(self.current_text());
        self.refresh();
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

    fn load(&self, track: &Track, is_new: bool) {
        let ivars = self.ivars();
        let lrc = lrc::saved(&ivars.cache_dir, &track.id).unwrap_or_default();
        let text = lrc::editable(&lrc);
        if is_new || text != self.current_text() {
            ivars.text_view.setString(&NSString::from_str(&text));
            if let Some(undo) = ivars.text_view.undoManager() {
                undo.removeAllActions();
            }
            self.select(NSRange::new(0, 0));
        }
        ivars.saved.replace(text);
        ivars.message.set("");
        if is_new {
            ivars.title.setStringValue(&NSString::from_str(&track.name));
            let artist = NSString::from_str(&track.artist);
            ivars.artist.setStringValue(&artist);
            ivars.found.take();
            ivars.download.take();
            ivars.candidates.take();
            ivars.failed.take();
            ivars.wanted.take();
            ivars.chosen.take();
            ivars.picked.take();
            self.refill_table();
            ivars.track.replace(Some(track.clone()));
        }
        self.refresh();
    }

    fn save(&self) {
        let ivars = self.ivars();
        let Some(id) = ivars.track.borrow().as_ref().map(|track| track.id.clone()) else {
            return;
        };
        let text = self.current_text();
        let picked = ivars.picked.borrow();
        let service = picked.as_ref().filter(|(_, picked)| *picked == text);
        let lrc = lrc::tagged(service.map(|(service, _)| *service), &text);
        let message = match sync::save_lyrics(id, lrc, &ivars.sync, &ivars.cache_dir) {
            Ok(()) => {
                let (lines, untimed) = lrc::count(&text);
                ivars.saved.replace(text);
                match lines {
                    0 => ivars.text.saved_empty,
                    _ if lines == untimed => ivars.text.saved_untimed,
                    _ => ivars.text.saved,
                }
            }
            Err(error) => {
                eprintln!("gagal menyimpan lirik: {error}");
                ivars.text.save_failed
            }
        };
        self.say(message);
    }

    fn start_search(&self) {
        let ivars = self.ivars();
        let typed = |field: &NSTextField| field.stringValue().to_string().trim().to_string();
        let (name, artist) = (typed(&ivars.title), typed(&ivars.artist));
        let Some(mut wanted) = ivars.track.borrow().clone() else {
            return;
        };
        if name.is_empty() {
            return;
        }
        (wanted.name, wanted.artist) = (name, artist);
        let query = search::query(&wanted);
        let (sender, receiver) = mpsc::channel();
        for service in Service::ALL {
            let (sender, query) = (sender.clone(), query.clone());
            // Penerimanya hilang bila pencarian baru dimulai.
            thread::spawn(move || sender.send((service, service.search(&query))));
        }
        ivars.found.replace(Some(receiver));
        ivars.wanted.replace(Some(wanted));
        ivars.candidates.take();
        ivars.failed.take();
        ivars.chosen.take();
        ivars.download.take();
        self.refill_table();
        self.show_search_status(ivars.text.searching);
    }

    fn receive_candidates(&self) {
        let ivars = self.ivars();
        let mut found = ivars.found.borrow_mut();
        let (Some(receiver), Some(wanted)) = (&*found, &*ivars.wanted.borrow()) else {
            return;
        };
        let mut has_changed = false;
        let is_done = loop {
            match receiver.try_recv() {
                Ok((_, Ok(candidates))) => ivars.candidates.borrow_mut().extend(candidates),
                Ok((service, Err(error))) => {
                    eprintln!("{service} gagal: {error}");
                    ivars.failed.borrow_mut().push(service);
                }
                Err(error) => break error == mpsc::TryRecvError::Disconnected,
            }
            has_changed = true;
        };
        if has_changed {
            search::rank(&mut ivars.candidates.borrow_mut(), wanted);
            self.refill_table();
        }
        if is_done {
            found.take();
            let mut status = match ivars.candidates.borrow().len() {
                0 => ivars.text.no_results.to_string(),
                count => format!("{count} {}", ivars.text.results),
            };
            for service in &*ivars.failed.borrow() {
                status += &format!(", {service} {}", ivars.text.unreachable);
            }
            self.show_search_status(&status);
        }
    }

    /// Mengisi ulang tabel tanpa mengubah hasil yang dipilih.
    fn refill_table(&self) {
        let ivars = self.ivars();
        ivars.is_refilling.set(true);
        ivars.table.reloadData();
        let row = ivars.chosen.borrow().as_ref().and_then(|chosen| {
            let candidates = ivars.candidates.borrow();
            candidates.iter().position(|candidate| candidate == chosen)
        });
        let rows = row.map_or_else(NSIndexSet::new, NSIndexSet::indexSetWithIndex);
        ivars
            .table
            .selectRowIndexes_byExtendingSelection(&rows, false);
        ivars.is_refilling.set(false);
    }

    fn choose(&self, candidate: Candidate) {
        let ivars = self.ivars();
        let (sender, receiver) = mpsc::channel();
        ivars.download.replace(Some(receiver));
        ivars.chosen.replace(Some(candidate.clone()));
        thread::spawn(move || sender.send(candidate.download()));
    }

    fn receive_lyrics(&self) {
        let ivars = self.ivars();
        let received = ivars
            .download
            .borrow()
            .as_ref()
            .and_then(|download| download.try_recv().ok());
        let Some(received) = received else {
            return;
        };
        ivars.download.take();
        let service = ivars.chosen.borrow().as_ref().map(|chosen| chosen.service);
        match received {
            Ok(Some(lrc)) => {
                let text = lrc::editable(&lrc);
                self.replace_all(&text);
                self.select(NSRange::new(0, 0));
                ivars.picked.replace(service.map(|service| (service, text)));
            }
            Ok(None) => self.say(ivars.text.no_lyrics_here),
            Err(error) => {
                eprintln!("gagal mengambil lirik pilihan: {error}");
                self.say(ivars.text.no_lyrics_here);
            }
        }
    }

    fn current_text(&self) -> String {
        self.ivars().text_view.string().to_string()
    }

    /// Baris tempat kursor berada, tanpa ganti barisnya.
    fn current_line(&self) -> (NSRange, String) {
        let view = &self.ivars().text_view;
        let text = view.string();
        let range = text.lineRangeForRange(NSRange::new(view.selectedRange().location, 0));
        let line = text.substringWithRange(range).to_string();
        let line = line.trim_end_matches(['\n', '\r']);
        let range = NSRange::new(range.location, line.encode_utf16().count());
        (range, line.to_string())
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

    fn send(&self, command: Command) {
        // Penerimanya hanya berhenti bersama aplikasi ini.
        let _ = self.ivars().commands.send(command);
    }

    fn say(&self, message: &'static str) {
        self.ivars().message.set(message);
        self.refresh();
    }

    fn show_search_status(&self, status: &str) {
        let status = NSString::from_str(status);
        let label = &self.ivars().search_status;
        label.setStringValue(&status);
        label.setToolTip(Some(&status));
    }

    fn refresh(&self) {
        let ivars = self.ivars();
        let text = ivars.text;
        let track = ivars.track.borrow();
        let song = track.as_ref().map(|track| {
            let duration = time::clock(track.duration_ms);
            format!("{} — {} ({duration})", track.name, track.artist)
        });
        let song = song.as_deref().unwrap_or(text.nothing_playing);
        ivars.song.setStringValue(&NSString::from_str(song));
        for button in &ivars.playing_only {
            button.setEnabled(ivars.is_playing_track.get());
        }
        ivars.save.setEnabled(self.is_edited());

        let current = self.current_text();
        let (lines, untimed) = lrc::count(&current);
        ivars.described.replace(current);
        let mut status = Vec::new();
        if !ivars.message.get().is_empty() {
            status.push(ivars.message.get().to_string());
        } else if track.is_some() && !ivars.is_playing_track.get() {
            status.push(text.other_song.to_string());
        } else if ivars.is_loading.get() && lines == 0 {
            status.push(text.searching.to_string());
        }
        if lines > 0 {
            let mut count = format!("{lines} {}", text.lines);
            if untimed > 0 {
                count += &format!(", {untimed} {}", text.untimed);
            }
            status.push(count);
        }
        let status = NSString::from_str(&status.join(". "));
        ivars.status.setStringValue(&status);
        ivars.status.setToolTip(Some(&status));
    }
}

/// Awal baris berisi pertama setelah baris di `position`, atau akhir teksnya. Satuannya UTF-16,
/// sama dengan NSRange.
fn next_line(text: &str, position: usize) -> usize {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if start > position && !line.trim().is_empty() {
            return start;
        }
        start += line.encode_utf16().count();
    }
    start
}

/// Satu hasil pencarian: judulnya, lalu artis, layanan, dan durasinya.
fn result_view(mtm: MainThreadMarker, candidate: &Candidate, text: &Strings) -> Retained<NSView> {
    let cell = NSTableCellView::new(mtm);
    cell.setFrameSize(NSSize::new(SIDE, RESULT_ROW));
    let form = Form {
        mtm,
        content: &cell,
    };
    let duration = time::clock(candidate.duration_ms);
    let mut details = format!("{duration}, {}, {}", candidate.service, candidate.artist);
    if candidate.is_unsynced() {
        details = format!("{}, {details}", text.no_times);
    }
    for (size, value, y, height) in [
        (13.0, &candidate.title, 21.0, LINE),
        (11.0, &details, 5.0, 14.0),
    ] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_next_line_to_stamp() {
        let text = "你好\n\nb\n[00:10.00]\n";
        assert_eq!(next_line(text, 0), 4, "baris kosong dilewati");
        assert_eq!(next_line(text, 4), 6, "baris jeda tidak dilewati");
        assert_eq!(next_line(text, 6), 17, "akhir teks");
        assert_eq!(next_line("a", 0), 1);
    }
}
