//! Jendela editor lirik: mencari lirik lagu yang sedang diputar di semua layanan, lalu memilih salah
//! satu hasilnya atau mengeditnya sendiri.
//!
//! Kelakuannya ada di `Host`, dan yang digambar di `Page`, keduanya di `core`. File ini memasang
//! ketiga kotak teksnya, dan meneruskan mouse, keyboard, serta papan klip ke sana.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertThirdButtonReturn, NSAppearanceCustomization,
    NSApplication, NSBackingStoreType, NSControl, NSControlTextEditingDelegate, NSEvent,
    NSEventModifierFlags, NSResponder, NSText, NSTextFieldDelegate, NSTextView, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSObjectProtocol, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize,
    NSString, NSTimer,
};

use crate::components;
use crate::components::brush::Brush;
use crate::components::text_box::TextBox;
use crate::features::music::Command;
use crate::notch::geometry::{Point, Size};
use crate::utils::drawing::native;
use crate::utils::{clipboard, theme};
use notch_tail_core::components::Key;
use notch_tail_core::features::lyrics::editor::Draft;
use notch_tail_core::features::lyrics::editor::host::{Host, Parts, Press};
use notch_tail_core::features::lyrics::editor::page::{
    Action, Field, Page, Platform, SMALLEST, WINDOW,
};
use notch_tail_core::features::music::sync;
use notch_tail_core::strings::Strings;
use notch_tail_core::utils::palette::Palette;

const PLATFORM: Platform = Platform {
    stamp: "⌘↩",
    save: "⌘S",
    title_bar: false,
};
/// Ukuran huruf di kotak teksnya. Baris liriknya sebesar tulisan di daftarnya.
const TEXT_SIZE: f64 = 13.0;
const LINE_SIZE: f64 = 15.0;
/// Gulungan satu baris roda mouse. Trackpad menyebut gulungannya sendiri dalam poin.
const WHEEL_LINE: f64 = 16.0;
/// Jarak antar gambar selama isinya bergerak.
const FRAME_SECONDS: f64 = 1.0 / 60.0;

pub struct Contents {
    /// Judul, artis, dan baris yang diedit, dengan urutan yang sama dengan `Field::ALL`.
    boxes: [TextBox; 3],
    parts: Parts,
    palette: Cell<Palette>,
    /// Berdetak selama isinya bergerak.
    clock: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    /// Seluruh isi jendelanya.
    // SAFETY: NSView boleh di-subclass, dan Canvas tidak mengimplementasikan Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Contents]
    struct Canvas;

    impl Canvas {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: signature `setFrameSize:` milik NSView.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.change_page(|page| page.resize(Size::new(size.width, size.height)));
            self.redraw();
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let Contents { parts, palette, .. } = self.ivars();
            if let Ok(page) = parts.page.try_borrow() {
                page.draw(&Brush, &palette.get());
            }
        }

        #[unsafe(method(nextFrame:))]
        fn next_frame(&self, _clock: &NSTimer) {
            self.redraw();
        }

        #[unsafe(method(mouseDown:))]
        fn pressed(&self, event: &NSEvent) {
            self.mouse_down(self.point(event));
        }

        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, event: &NSEvent) {
            self.mouse_moved(self.point(event));
        }

        #[unsafe(method(mouseMoved:))]
        fn hovered(&self, event: &NSEvent) {
            self.mouse_moved(self.point(event));
        }

        #[unsafe(method(mouseUp:))]
        fn released(&self, event: &NSEvent) {
            let action = self.mouse_up(self.point(event));
            self.grant(action);
        }

        #[unsafe(method(mouseExited:))]
        fn exited(&self, _event: &NSEvent) {
            self.mouse_left();
        }

        // Juga saat mouse di atas kotak teks, yang meneruskannya ke sini.
        #[unsafe(method(scrollWheel:))]
        fn scrolled(&self, event: &NSEvent) {
            let unit = if event.hasPreciseScrollingDeltas() {
                1.0
            } else {
                WHEEL_LINE
            };
            self.wheel(self.point(event), -event.scrollingDeltaY() * unit);
        }

        // Selama tidak ada kotak teks yang dipakai.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let press = components::key(event).map(Press::Key);
            if !press.is_some_and(|press| self.take(press)) {
                // SAFETY: signature `keyDown:` milik NSResponder.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        // Sebelum sampai ke menu, yang punya undo, salin, dan tempel untuk kotak teks biasa.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            shortcut(event).is_some_and(|press| self.take(press))
                // SAFETY: signature `performKeyEquivalent:` milik NSView.
                || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }

    unsafe impl NSObjectProtocol for Canvas {}

    unsafe impl NSControlTextEditingDelegate for Canvas {
        #[unsafe(method(controlTextDidChange:))]
        fn text_did_change(&self, notification: &NSNotification) {
            let from = notification.object();
            let field = from.and_then(|from| self.field_of(&from));
            if let Some(field) = field
                && !self.text_box(field).is_composing()
            {
                self.typed(field);
            }
        }

        #[unsafe(method(control:textShouldEndEditing:))]
        fn should_end_editing(&self, control: &NSControl, editor: &NSText) -> bool {
            if let Some(field) = self.field_of(control) {
                self.text_box(field).did_leave(editor);
            }
            true
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn do_command(&self, control: &NSControl, _editor: &NSTextView, command: Sel) -> bool {
            if let Some(field) = self.field_of(control)
                && let Some(press) = meaning(command)
            {
                self.focused(field);
                self.take(press)
            } else {
                false
            }
        }
    }

    unsafe impl NSTextFieldDelegate for Canvas {}
);

impl Host for Canvas {
    fn parts(&self) -> &Parts {
        &self.ivars().parts
    }

    fn text(&self, field: Field) -> String {
        self.text_box(field).text()
    }

    fn load(&self, field: Field, text: &str) {
        self.text_box(field).load(text);
    }

    fn selection(&self, field: Field) -> Range<usize> {
        self.text_box(field).selection()
    }

    fn select(&self, field: Field, range: Range<usize>) {
        self.text_box(field).select(range);
    }

    fn replace(&self, field: Field, range: Range<usize>, text: &str) {
        self.text_box(field).replace(range, text);
    }

    fn letter_at(&self, field: Field, x: f64) -> usize {
        self.text_box(field).letter_at(x)
    }

    fn focus(&self, field: Option<Field>) {
        let own: &NSResponder = self;
        match (field, self.window()) {
            (Some(field), _) => self.text_box(field).focus(),
            (None, Some(window)) => {
                window.makeFirstResponder(Some(own));
            }
            (None, None) => {}
        }
    }

    fn copied(&self) -> String {
        clipboard::read().unwrap_or_default()
    }

    fn copy(&self, text: &str) -> bool {
        clipboard::write(text)
    }

    /// Kotak teksnya berpindah di sini, karena tidak boleh dipindahkan selama isinya digambar.
    fn redraw(&self) {
        let now = Instant::now();
        let is_moving = self.change_page(|page| page.advance(now));
        self.place_boxes();
        NSView::setNeedsDisplay(self, true);
        self.run_clock(is_moving == Some(true));
    }
}

impl Canvas {
    fn new(mtm: MainThreadMarker, text: &'static Strings, draft: Draft) -> Retained<Self> {
        let appearance = NSApplication::sharedApplication(mtm).effectiveAppearance();
        let names = [text.song_title, text.artist, text.this_line];
        let this = Self::alloc(mtm).set_ivars(Contents {
            boxes: names.map(|name| TextBox::new(mtm, name)),
            parts: Parts::new(draft, Rc::new(Brush), PLATFORM),
            palette: Cell::new(Palette::new(theme::read(&appearance))),
            clock: RefCell::default(),
        });
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WINDOW.width, WINDOW.height));
        // SAFETY: signature init milik NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        for text in &this.ivars().boxes {
            text.put_on(&this, ProtocolObject::from_ref(&*this));
        }
        // SAFETY: area ini dimiliki view yang dikabarinya, dan tidak membawa data tambahan.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseMoved
                    | NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveInKeyWindow
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&area);
        this.dress();
        this
    }

    fn text_box(&self, field: Field) -> &TextBox {
        let index = Field::ALL.iter().position(|other| *other == field);
        &self.ivars().boxes[index.expect("semua kolom ada di Field::ALL")]
    }

    /// Kotak teks yang mengirim kabar.
    fn field_of(&self, control: &AnyObject) -> Option<Field> {
        let mut fields = Field::ALL.into_iter();
        fields.find(|field| self.text_box(*field).is(control))
    }

    fn point(&self, event: &NSEvent) -> Point {
        let NSPoint { x, y } = self.convertPoint_fromView(event.locationInWindow(), None);
        Point::new(x, y)
    }

    fn follow(&self, offset_ms: i64) {
        let palette = Palette::new(theme::read(&self.effectiveAppearance()));
        if self.ivars().palette.replace(palette) != palette {
            self.dress();
            self.redraw();
        }
        // Kotak yang dipilih dengan mouse tidak mengabarkannya.
        let mut fields = Field::ALL.into_iter();
        if let Some(field) = fields.find(|field| self.text_box(*field).is_used()) {
            self.focused(field);
        }
        self.follow_song(offset_ms);
    }

    /// Menjalankan sebuah tombol. `false` berarti tombolnya untuk kotak teks yang sedang dipakai.
    fn take(&self, press: Press) -> bool {
        let (taken, action) = self.press(press);
        self.grant(action);
        taken
    }

    /// Yang diminta pengguna di luar mengubah isi editornya.
    fn grant(&self, action: Option<Action>) {
        if action == Some(Action::Refetch) {
            let app = NSApplication::sharedApplication(self.mtm());
            // SAFETY: tanpa target, action-nya sampai ke delegate aplikasi, yang menerima objek apa
            // pun sebagai pengirimnya.
            unsafe { app.sendAction_to_from(sel!(refetchLyrics:), None, Some(self)) };
        }
    }

    /// Warna dan font kotak teksnya.
    fn dress(&self) {
        let Contents { boxes, palette, .. } = self.ivars();
        for (text, size) in boxes.iter().zip([TEXT_SIZE, TEXT_SIZE, LINE_SIZE]) {
            text.dress(&palette.get(), size);
        }
    }

    /// Kotak teksnya mengikuti isi yang digambar, yang bisa sedang bergerak.
    fn place_boxes(&self) {
        let fields = |page: &mut Page| Field::ALL.map(|field| page.field(field));
        let Some(areas) = self.change_page(fields) else {
            return;
        };
        for (area, text) in areas.into_iter().zip(&self.ivars().boxes) {
            match area {
                Some(area) => text.place(native(area)),
                None => text.hide(),
            }
        }
    }

    fn run_clock(&self, is_moving: bool) {
        let mut clock = self.ivars().clock.borrow_mut();
        if !is_moving {
            if let Some(clock) = clock.take() {
                clock.invalidate();
            }
            return;
        }
        clock.get_or_insert_with(|| {
            // SAFETY: `nextFrame:` ada di Canvas dan menerima NSTimer. Mode common: tetap jalan
            // selama jendelanya diubah ukurannya.
            unsafe {
                let clock = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                    FRAME_SECONDS,
                    self,
                    sel!(nextFrame:),
                    None,
                    true,
                );
                NSRunLoop::mainRunLoop().addTimer_forMode(&clock, NSRunLoopCommonModes);
                clock
            }
        });
    }
}

pub struct Editor {
    window: Retained<NSWindow>,
    canvas: Retained<Canvas>,
    text: &'static Strings,
}

impl Editor {
    /// Jendelanya belum tampil.
    pub fn new(
        mtm: MainThreadMarker,
        delegate: &ProtocolObject<dyn NSWindowDelegate>,
        text: &'static Strings,
        sync: Arc<Mutex<sync::State>>,
        commands: Sender<Command>,
        cache_dir: PathBuf,
    ) -> Self {
        let canvas = Canvas::new(mtm, text, Draft::new(text, sync, commands, cache_dir));
        // SAFETY: jendela dimiliki oleh Retained, jadi jangan dilepas AppKit saat ditutup.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                canvas.frame(),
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
        window.setContentMinSize(NSSize::new(SMALLEST.width, SMALLEST.height));
        window.setDelegate(Some(delegate));
        window.setContentView(Some(&canvas));
        // Tanpa ini, macOS mulai mengetik di kotak teks yang pertama.
        window.setInitialFirstResponder(Some(&canvas));
        Self {
            window,
            canvas,
            text,
        }
    }

    pub fn is_open(&self) -> bool {
        self.window.isVisible()
    }

    /// Jendelanya, selama dipakai.
    pub fn in_use(&self) -> Option<&NSWindow> {
        self.window.isMainWindow().then_some(&*self.window)
    }

    pub fn owns(&self, window: &NSWindow) -> bool {
        *self.window == *window
    }

    /// `top` adalah batas atas jendela, supaya tidak tertutup notch.
    pub fn open(&self, top: f64) {
        let window = &self.window;
        if !self.is_open() {
            window.center();
            let NSRect { origin, size } = window.frame();
            let y = origin.y.min(top - size.height).max(0.0);
            window.setFrameOrigin(NSPoint::new(origin.x, y));
        }
        // Alasannya sama dengan jendela pengaturan.
        #[expect(deprecated)]
        NSApplication::sharedApplication(self.canvas.mtm()).activateIgnoringOtherApps(true);
        window.makeKeyAndOrderFront(None);
    }

    /// Jendelanya sedang ditutup. Notch kembali menampilkan lirik yang tersimpan.
    pub fn did_close(&self) {
        self.canvas.change_page(Page::release_all);
        self.discard();
    }

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.canvas.parts().draft.borrow().is_editing(track_id)
    }

    pub fn has_changes(&self) -> bool {
        self.is_open() && self.canvas.parts().draft.borrow().is_edited()
    }

    /// Dipanggil tiap tick.
    pub fn follow(&self, offset_ms: i64) {
        self.canvas.follow(offset_ms);
    }

    /// Isinya tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    pub fn discard(&self) {
        self.canvas.discard();
    }

    /// Menawarkan untuk menyimpan perubahan. `false` bila jendelanya harus tetap terbuka.
    pub fn may_close(&self) -> bool {
        if !self.has_changes() {
            return true;
        }
        let text = self.text;
        let alert = NSAlert::new(self.canvas.mtm());
        alert.setMessageText(&NSString::from_str(text.unsaved));
        for title in [text.save, text.cancel, text.do_not_save] {
            alert.addButtonWithTitle(&NSString::from_str(title));
        }
        let answer = alert.runModal();
        if answer == NSAlertFirstButtonReturn {
            self.canvas.save();
            !self.has_changes()
        } else {
            answer == NSAlertThirdButtonReturn
        }
    }
}

/// Pintasan dengan tombol Command.
fn shortcut(event: &NSEvent) -> Option<Press> {
    let held = event.modifierFlags();
    let others = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
    if !held.contains(NSEventModifierFlags::Command) || held.intersects(others) {
        return None;
    }
    let shift = held.contains(NSEventModifierFlags::Shift);
    let key = event.charactersIgnoringModifiers()?.to_string();
    command(&key, shift)
}

fn command(key: &str, shift: bool) -> Option<Press> {
    Some(match key.to_lowercase().as_str() {
        // Return, dan Enter di papan angka.
        "\r" | "\u{3}" => Press::Stamp,
        "s" => Press::Save,
        "z" if shift => Press::Redo,
        "z" => Press::Undo,
        "c" => Press::Copy,
        "v" => Press::Paste,
        _ => return None,
    })
}

/// Arti perintah yang diterima kotak teks, setelah papan ketik untuk bahasa lain mengurus tombolnya.
fn meaning(command: Sel) -> Option<Press> {
    let known = [
        (sel!(insertNewline:), Press::Key(Key::Enter)),
        (sel!(insertTab:), Press::Key(Key::Next)),
        (sel!(insertBacktab:), Press::Key(Key::Previous)),
        (sel!(moveUp:), Press::Key(Key::Up)),
        (sel!(moveDown:), Press::Key(Key::Down)),
        (sel!(cancelOperation:), Press::Key(Key::Escape)),
        (sel!(deleteBackward:), Press::Backspace),
    ];
    let found = known.into_iter().find(|(name, _)| *name == command);
    found.map(|(_, press)| press)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_mean_the_same_as_on_windows() {
        for (key, shift, press) in [
            ("\r", false, Some(Press::Stamp)),
            ("s", false, Some(Press::Save)),
            ("z", false, Some(Press::Undo)),
            ("Z", true, Some(Press::Redo)),
            ("v", false, Some(Press::Paste)),
            ("c", false, Some(Press::Copy)),
            ("w", false, None),
        ] {
            assert_eq!(command(key, shift), press, "{key:?}");
        }
    }

    #[test]
    fn only_keys_with_a_meaning_leave_the_text_box() {
        assert_eq!(meaning(sel!(deleteBackward:)), Some(Press::Backspace));
        assert_eq!(meaning(sel!(insertTab:)), Some(Press::Key(Key::Next)));
        assert_eq!(meaning(sel!(moveLeft:)), None);
    }
}
