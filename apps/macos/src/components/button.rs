//! Tombol berisi ikon.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSButton, NSCellImagePosition, NSColor, NSEvent, NSView};
use objc2_foundation::{NSRect, NSString};

use crate::utils::animation::{SMOOTH, animate};
use crate::utils::drawing::medium;
use crate::utils::drawing::symbol;

const ICON_SIZE: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    White,
    Gray,
    /// Acak atau ulang sedang menyala.
    Red,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub icon: &'static str,
    pub size: f64,
    pub label: &'static str,
    pub ink: Ink,
}

impl Look {
    pub fn new(icon: &'static str, label: &'static str) -> Self {
        Self {
            icon,
            size: ICON_SIZE,
            label,
            ink: Ink::White,
        }
    }
}

#[derive(Default)]
pub struct ButtonState {
    look: Cell<Option<Look>>,
    hovered: Cell<bool>,
}

define_class!(
    // SAFETY: NSButton boleh di-subclass, dan IconButton tidak mengimplementasikan Drop.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ButtonState]
    pub struct IconButton;

    impl IconButton {
        // Aplikasi ini tidak pernah aktif, jadi klik pertama harus langsung diterima.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }
    }
);

impl IconButton {
    /// Tanpa target, `action` sampai ke delegate aplikasi.
    pub fn new(parent: &NSView, action: Sel) -> Retained<Self> {
        let this = Self::alloc(parent.mtm()).set_ivars(ButtonState::default());
        // SAFETY: signature init milik NSView, dan delegate aplikasi punya semua action di sini.
        let this: Retained<Self> = unsafe {
            let this: Retained<Self> = msg_send![super(this), initWithFrame: NSRect::ZERO];
            this.setAction(Some(action));
            this
        };
        this.setBordered(false);
        this.setImagePosition(NSCellImagePosition::ImageOnly);
        this.setRefusesFirstResponder(true);
        this.setWantsLayer(true);
        parent.addSubview(&this);
        this
    }

    /// Dipanggil tiap tick selama notch terbuka.
    pub fn show(&self, look: Look, hovered: bool) {
        let old = self.ivars().look.replace(Some(look));
        if old != Some(look) {
            let color = match look.ink {
                Ink::White => NSColor::whiteColor(),
                Ink::Gray => NSColor::colorWithWhite_alpha(1.0, 0.55),
                Ink::Red => NSColor::systemRedColor(),
            };
            self.setImage(Some(&symbol(look.icon, look.size, medium(), &color)));
        }
        if old.map(|old| old.label) != Some(look.label) {
            self.set_label(look.label);
        }
        self.highlight(hovered);
    }

    /// Untuk tombol tanpa ikon.
    pub fn set_label_once(&self, label: &'static str) {
        let look = Look::new("", label);
        if self.ivars().look.replace(Some(look)) != Some(look) {
            self.set_label(label);
        }
    }

    pub fn set_label(&self, label: &str) {
        let label = NSString::from_str(label);
        self.setAccessibilityLabel(Some(&label));
        self.setToolTip(Some(&label));
    }

    fn highlight(&self, hovered: bool) {
        if self.ivars().hovered.replace(hovered) != hovered
            && let Some(layer) = self.layer()
        {
            let alpha = if hovered { 0.2 } else { 0.0 };
            let color = NSColor::colorWithWhite_alpha(0.7, alpha);
            animate(&layer, &["backgroundColor"], Some(SMOOTH), || {
                layer.setCornerRadius(self.frame().size.height / 2.0);
                layer.setBackgroundColor(Some(&color.CGColor()));
            });
        }
    }
}
