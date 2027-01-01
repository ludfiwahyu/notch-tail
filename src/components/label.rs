//! Teks satu baris.

use std::cell::RefCell;

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSFont, NSLineBreakMode, NSTextAlignment, NSTextField, NSView};
use objc2_foundation::NSString;

/// Teks satu baris yang dipotong dengan elipsis bila terlalu panjang.
pub struct Label {
    pub field: Retained<NSTextField>,
    text: RefCell<String>,
}

impl Label {
    pub fn new(
        parent: &NSView,
        font: &NSFont,
        alignment: NSTextAlignment,
        color: &NSColor,
    ) -> Self {
        let field = NSTextField::labelWithString(&NSString::new(), parent.mtm());
        field.setFont(Some(font));
        field.setTextColor(Some(color));
        field.setAlignment(alignment);
        field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        // Label kosong tidak perlu ditemukan VoiceOver.
        field.setHidden(true);
        parent.addSubview(&field);
        Self {
            field,
            text: RefCell::default(),
        }
    }

    /// Mengembalikan `true` bila teksnya berubah.
    pub fn set(&self, text: &str) -> bool {
        let changed = *self.text.borrow() != text;
        if changed {
            self.text.replace(text.to_string());
            self.field.setStringValue(&NSString::from_str(text));
            self.field.setHidden(text.is_empty());
        }
        changed
    }
}
