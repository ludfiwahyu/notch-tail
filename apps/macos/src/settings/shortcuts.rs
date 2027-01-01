//! Pintasan keyboard yang berlaku di semua aplikasi, dan tombol untuk merekamnya di pengaturan.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSBeep, NSBezelStyle, NSButton, NSEvent, NSEventModifierFlags};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::settings::{Shortcut, ShortcutAction};
use notch_tail_core::strings::Strings;

const SIGNATURE: u32 = u32::from_be_bytes(*b"ntcT");
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const ESCAPE: u16 = 53;
const DELETE: u16 = 51;

/// Bit ke-n berarti `ShortcutAction::ALL[n]` baru saja ditekan.
static PRESSED: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Reference = *mut c_void;
type Handler = unsafe extern "C" fn(Reference, Reference, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Reference;
    fn InstallEventHandler(
        target: Reference,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        installed: *mut Reference,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Reference,
        options: u32,
        registered: *mut Reference,
    ) -> i32;
    fn UnregisterEventHotKey(registered: Reference) -> i32;
    fn GetEventParameter(
        event: Reference,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
}

unsafe extern "C" fn pressed(_call: Reference, event: Reference, _data: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: `event` dari macOS, dan `id` cukup besar untuk isinya.
    let status = unsafe {
        GetEventParameter(
            event,
            DIRECT_OBJECT,
            HOT_KEY_ID,
            ptr::null_mut(),
            size_of::<HotKeyId>(),
            ptr::null_mut(),
            ptr::from_mut(&mut id).cast(),
        )
    };
    if status == 0 && id.signature == SIGNATURE {
        PRESSED.fetch_or(1 << id.id, Ordering::Relaxed);
    }
    status
}

/// Pintasan yang ditekan sejak panggilan sebelumnya.
pub fn take() -> impl Iterator<Item = ShortcutAction> {
    let pressed = PRESSED.swap(0, Ordering::Relaxed);
    let actions = ShortcutAction::ALL.into_iter();
    actions.filter(move |action| pressed & 1 << *action as u32 != 0)
}

/// Pintasan yang sedang terdaftar di macOS.
#[derive(Default)]
pub struct Shortcuts {
    shortcuts: RefCell<Vec<Shortcut>>,
    registered: RefCell<Vec<Reference>>,
}

impl Shortcuts {
    /// Urutannya sama dengan `ShortcutAction::ALL`. Kosong berarti tidak ada yang berlaku.
    pub fn set(&self, _mtm: MainThreadMarker, shortcuts: &[Shortcut]) {
        if *self.shortcuts.borrow() == shortcuts {
            return;
        }
        self.shortcuts.replace(shortcuts.to_vec());
        // SAFETY: semua pointer di sini dari macOS, dan fungsinya dipanggil di main thread.
        unsafe {
            install_handler();
            for registered in self.registered.take() {
                UnregisterEventHotKey(registered);
            }
            for (id, shortcut) in (0..).zip(shortcuts) {
                let Some(key) = shortcut.key else {
                    continue;
                };
                let mut registered = ptr::null_mut();
                let status = RegisterEventHotKey(
                    key.into(),
                    modifiers(shortcut),
                    HotKeyId {
                        signature: SIGNATURE,
                        id,
                    },
                    GetApplicationEventTarget(),
                    0,
                    &raw mut registered,
                );
                if status == 0 {
                    self.registered.borrow_mut().push(registered);
                } else {
                    eprintln!("pintasan {} sudah dipakai: {status}", shortcut.name);
                }
            }
        }
    }
}

/// # Safety
/// Hanya di main thread.
unsafe fn install_handler() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let kind = EventType {
            class: KEYBOARD,
            kind: HOT_KEY_PRESSED,
        };
        // SAFETY: `kind` hidup selama fungsi ini berjalan, dan handlernya tidak memakai data.
        unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(),
                pressed,
                1,
                &raw const kind,
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
    });
}

/// Kode modifier milik Carbon.
fn modifiers(shortcut: &Shortcut) -> u32 {
    let parts = [
        (shortcut.command, 0x0100),
        (shortcut.shift, 0x0200),
        (shortcut.option, 0x0800),
        (shortcut.control, 0x1000),
    ];
    let parts = parts.iter().filter(|(on, _)| *on);
    parts.map(|(_, code)| code).sum()
}

pub struct RecorderState {
    /// Tulisan untuk pintasan yang sekarang.
    name: RefCell<String>,
    /// Yang baru direkam, sampai diambil oleh `take`.
    recorded: RefCell<Option<Shortcut>>,
    recording: Cell<bool>,
    text: &'static Strings,
}

define_class!(
    /// Tombol yang menunggu kombinasi tombol setelah diklik, lalu mengirim `changeShortcut:`.
    // SAFETY: NSButton boleh di-subclass, dan Recorder tidak mengimplementasikan Drop.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RecorderState]
    pub struct Recorder;

    impl Recorder {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if self.ivars().recording.get() {
                self.record(event);
            } else {
                // SAFETY: signature `keyDown:` milik NSResponder.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        // Kombinasi dengan Command datang lewat sini.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            if self.ivars().recording.get() {
                self.record(event);
                true
            } else {
                // SAFETY: signature `performKeyEquivalent:` milik NSView.
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            self.finish();
            // SAFETY: signature `resignFirstResponder` milik NSResponder.
            unsafe { msg_send![super(self), resignFirstResponder] }
        }
    }
);

impl Recorder {
    pub fn new(
        mtm: MainThreadMarker,
        name: &str,
        target: &AnyObject,
        action: Sel,
        text: &'static Strings,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RecorderState {
            name: RefCell::new(name.to_string()),
            recorded: RefCell::default(),
            recording: Cell::default(),
            text,
        });
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(120.0, 24.0));
        // SAFETY: signature init milik NSView, dan `target` punya `action`.
        let this: Retained<Self> = unsafe {
            let this: Retained<Self> = msg_send![super(this), initWithFrame: frame];
            this.setTarget(Some(target));
            this.setAction(Some(action));
            this
        };
        this.setBezelStyle(NSBezelStyle::Push);
        this.show();
        this
    }

    /// Pintasan yang baru direkam. `None` bila rekamannya dibatalkan.
    pub fn take(&self) -> Option<Shortcut> {
        self.ivars().recorded.take()
    }

    pub fn set_name(&self, name: &str) {
        self.ivars().name.replace(name.to_string());
        self.show();
    }

    /// Kombinasi berikutnya yang ditekan menggantikan yang sekarang.
    pub fn start(&self) {
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self));
        }
        self.ivars().recording.set(true);
        self.show();
    }

    fn finish(&self) {
        if self.ivars().recording.replace(false) {
            self.show();
            // SAFETY: target tombol ini punya `changeShortcut:`.
            unsafe {
                self.sendAction_to(Some(sel!(changeShortcut:)), self.target().as_deref());
            }
        }
    }

    fn record(&self, event: &NSEvent) {
        let flags = event.modifierFlags();
        let has = |flag| flags.contains(flag);
        let shortcut = Shortcut {
            key: Some(event.keyCode()),
            command: has(NSEventModifierFlags::Command),
            shift: has(NSEventModifierFlags::Shift),
            option: has(NSEventModifierFlags::Option),
            control: has(NSEventModifierFlags::Control),
            name: name(event),
        };
        let plain = !(shortcut.command || shortcut.option || shortcut.control);
        match event.keyCode() {
            ESCAPE if plain => {}
            DELETE if plain => {
                self.ivars().recorded.replace(Some(Shortcut::default()));
            }
            // Tanpa modifier, tombolnya tidak bisa lagi dipakai mengetik di aplikasi lain.
            _ if plain => {
                NSBeep();
                return;
            }
            _ => {
                self.ivars().recorded.replace(Some(shortcut));
            }
        }
        self.finish();
    }

    fn show(&self) {
        let state = self.ivars();
        let title = if state.recording.get() {
            state.text.press_keys.to_string()
        } else {
            state.name.borrow().clone()
        };
        self.setTitle(&NSString::from_str(&title));
    }
}

fn name(event: &NSEvent) -> String {
    let special = match event.keyCode() {
        36 => "↩",
        48 => "⇥",
        49 => "Space",
        DELETE => "⌫",
        ESCAPE => "⎋",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        _ => "",
    };
    if !special.is_empty() {
        return special.into();
    }
    let characters = event.charactersByApplyingModifiers(NSEventModifierFlags::empty());
    let characters = characters.map_or(String::new(), |text| text.to_string());
    match characters.chars().next() {
        // F1 dan seterusnya.
        Some(key @ '\u{F704}'..='\u{F71B}') => format!("F{}", key as u32 - 0xF703),
        _ => characters.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_match_carbon() {
        let shortcut = Shortcut {
            command: true,
            shift: true,
            ..Shortcut::default()
        };
        assert_eq!(modifiers(&shortcut), 0x0300);
        assert_eq!(modifiers(&Shortcut::default()), 0);
    }

    #[test]
    fn every_pressed_shortcut_is_taken_once() {
        PRESSED.store(1 << ShortcutAction::Open as u32, Ordering::Relaxed);
        assert_eq!(take().collect::<Vec<_>>(), [ShortcutAction::Open]);
        assert_eq!(take().count(), 0);
    }
}
