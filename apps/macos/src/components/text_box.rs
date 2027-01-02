//! Kotak teks satu baris tanpa bingkai, untuk ditaruh di atas gambar sebuah view.
//!
//! Selama dipakai, isi dan kursornya ada di `NSTextView` yang dipinjamkan jendelanya, bukan di
//! `NSTextField`-nya.

use std::cell::Cell;
use std::ops::Range;
use std::ptr;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSAccessibility, NSFocusRingType, NSLineBreakMode, NSResponder, NSText, NSTextField,
    NSTextFieldDelegate, NSTextInputClient, NSTextView, NSView,
};
use objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString, ns_string};

use crate::components::brush::font;
use crate::components::container::flipped;
use crate::utils::drawing::{color, text_size};
use notch_tail_core::utils::drawing::Font;
use notch_tail_core::utils::palette::Palette;

/// Jarak teks dari tepi kiri dan kanan `NSTextField`.
const PADDING: f64 = 2.0;
/// Jarak dari garis tepi yang digambar di sekelilingnya.
const EDGE: f64 = 3.0;
/// Kotak yang disembunyikan ada di luar jendela, karena kotak yang benar-benar hilang kehilangan
/// keyboard-nya.
const HIDDEN_X: f64 = -10_000.0;

pub struct TextBox {
    /// Menutupi tulisan yang digambar di bawahnya.
    back: Retained<NSView>,
    field: Retained<NSTextField>,
    /// Yang dipilih saat kotaknya terakhir dipakai.
    chosen: Cell<NSRange>,
}

impl TextBox {
    /// `name` dibacakan oleh VoiceOver.
    pub fn new(mtm: MainThreadMarker, name: &str) -> Self {
        let field = NSTextField::textFieldWithString(ns_string!(""), mtm);
        field.setBezeled(false);
        field.setBordered(false);
        field.setDrawsBackground(false);
        field.setFocusRingType(NSFocusRingType::None);
        field.setAccessibilityLabel(Some(&NSString::from_str(name)));
        if let Some(cell) = field.cell() {
            cell.setUsesSingleLineMode(true);
            cell.setLineBreakMode(NSLineBreakMode::ByClipping);
            cell.setScrollable(true);
        }
        let back = flipped(mtm);
        back.setWantsLayer(true);
        back.addSubview(&field);
        let text = Self {
            back,
            field,
            chosen: Cell::new(NSRange::new(0, 0)),
        };
        text.hide();
        text
    }

    pub fn put_on(&self, parent: &NSView, delegate: &ProtocolObject<dyn NSTextFieldDelegate>) {
        // SAFETY: `parent` memiliki kotak ini, dan delegate-nya adalah `parent` sendiri.
        unsafe { self.field.setDelegate(Some(delegate)) };
        parent.addSubview(&self.back);
    }

    /// `object` adalah kotak ini.
    pub fn is(&self, object: &AnyObject) -> bool {
        let own: &AnyObject = &self.field;
        ptr::eq(own, object)
    }

    /// Pemilik isi dan kursornya, selama kotaknya dipakai.
    fn editor(&self) -> Option<Retained<NSTextView>> {
        self.field.currentEditor()?.downcast().ok()
    }

    pub fn is_used(&self) -> bool {
        self.editor().is_some()
    }

    /// Hurufnya masih dirangkai, misalnya pinyin yang akan menjadi huruf Mandarin.
    pub fn is_composing(&self) -> bool {
        self.editor().is_some_and(|editor| editor.hasMarkedText())
    }

    pub fn text(&self) -> String {
        let text = match self.editor() {
            Some(editor) => editor.string(),
            None => self.field.stringValue(),
        };
        text.to_string()
    }

    /// Mengganti isinya tanpa mengabarkannya ke delegate. Riwayat undo-nya dikosongkan.
    pub fn load(&self, text: &str) {
        let text = NSString::from_str(text);
        self.chosen.set(NSRange::new(0, 0));
        match self.editor() {
            Some(editor) => {
                editor.setString(&text);
                if let Some(undo) = editor.undoManager() {
                    undo.removeAllActions();
                }
            }
            None => self.field.setStringValue(&text),
        }
    }

    /// Huruf yang dipilih, dalam satuan UTF-16.
    pub fn selection(&self) -> Range<usize> {
        let chosen = self.editor().map(|editor| editor.selectedRange());
        let NSRange { location, length } = chosen.unwrap_or_else(|| self.chosen.get());
        location..location + length
    }

    pub fn select(&self, range: Range<usize>) {
        let length = NSString::from_str(&self.text()).length();
        let (start, end) = (range.start.min(length), range.end.min(length));
        let range = NSRange::new(start, end.saturating_sub(start));
        self.chosen.set(range);
        if let Some(editor) = self.editor() {
            editor.setSelectedRange(range);
            editor.scrollRangeToVisible(range);
        }
    }

    /// Mengganti isi `range` seperti diketik, jadi delegate-nya ikut dikabari.
    pub fn replace(&self, range: Range<usize>, text: &str) {
        let Some(editor) = self.editor() else {
            return;
        };
        let text = NSString::from_str(text);
        let end = range.start + text.length();
        let range = NSRange::new(range.start, range.len());
        if editor.shouldChangeTextInRange_replacementString(range, Some(&text)) {
            editor.replaceCharactersInRange_withString(range, &text);
            editor.setSelectedRange(NSRange::new(end, 0));
            editor.didChangeText();
        }
    }

    /// Celah antar huruf yang paling dekat dengan titik sejauh `x` dari awal hurufnya.
    pub fn letter_at(&self, x: f64) -> usize {
        self.editor().map_or(0, |editor| {
            let start = editor.textContainerOrigin().x + PADDING;
            let middle = editor.bounds().size.height / 2.0;
            editor.characterIndexForInsertionAtPoint(NSPoint::new(start + x, middle))
        })
    }

    /// Mulai mengetik di sini, di tempat kursornya terakhir kali.
    pub fn focus(&self) {
        let window = self.field.window().filter(|_| !self.is_used());
        let Some(window) = window else {
            return;
        };
        // macOS memilih seluruh isinya.
        let NSRange { location, length } = self.chosen.get();
        let field: &NSResponder = &self.field;
        window.makeFirstResponder(Some(field));
        self.select(location..location + length);
    }

    /// Kotaknya berhenti dipakai, dan `editor` segera mengurus kotak lain.
    pub fn did_leave(&self, editor: &NSText) {
        self.chosen.set(editor.selectedRange());
    }

    pub fn dress(&self, palette: &Palette, size: f64) {
        let (font, label) = (font(Font::Regular(size)), color(palette.label));
        self.field.setFont(Some(&font));
        self.field.setTextColor(Some(&label));
        if let Some(editor) = self.editor() {
            editor.setFont(Some(&font));
            editor.setTextColor(Some(&label));
        }
        if let Some(layer) = self.back.layer() {
            layer.setBackgroundColor(Some(&color(palette.field).CGColor()));
        }
    }

    /// `area` adalah bagian dalam kotak yang digambar di sekelilingnya. Teksnya dimulai di tepi
    /// kirinya, di tengah tingginya.
    pub fn place(&self, area: NSRect) {
        let back = NSRect::new(
            NSPoint::new(area.origin.x - PADDING, area.origin.y + EDGE),
            NSSize::new(
                area.size.width + 2.0 * PADDING,
                area.size.height - 2.0 * EDGE,
            ),
        );
        let text = self.text();
        let text = if text.is_empty() { "X" } else { &text };
        let height = self.field.font().map(|font| text_size(text, &font).height);
        let height = height.unwrap_or(back.size.height).ceil();
        let y = (back.size.height - height) / 2.0;
        let field = NSRect::new(NSPoint::new(0.0, y), NSSize::new(back.size.width, height));
        for (view, frame) in [(&*self.back, back), (&**self.field, field)] {
            if view.frame() != frame {
                view.setFrame(frame);
            }
        }
    }

    /// Menyembunyikan kotaknya. Yang diketik tetap masuk ke sana.
    pub fn hide(&self) {
        let y = self.back.frame().origin.y;
        self.back.setFrameOrigin(NSPoint::new(HIDDEN_X, y));
    }
}
