//! Teks di papan klip.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// `None` bila isinya bukan teks.
pub fn read() -> Option<String> {
    // SAFETY: konstanta AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    let text = NSPasteboard::generalPasteboard().stringForType(kind)?;
    Some(text.to_string())
}

/// `false` bila gagal disalin.
pub fn write(text: &str) -> bool {
    // SAFETY: konstanta AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    pasteboard.setString_forType(&NSString::from_str(text), kind)
}
