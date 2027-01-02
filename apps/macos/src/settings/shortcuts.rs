//! Pintasan keyboard yang berlaku di semua aplikasi, dan tombol untuk merekamnya di pengaturan.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSBeep, NSBezelStyle, NSButton, NSEvent, NSEventModifierFlags};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::settings::{Chord, Shortcut, ShortcutAction};
use notch_tail_core::strings::Strings;

const SIGNATURE: u32 = u32::from_be_bytes(*b"ntcT");
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const ESCAPE: u16 = 53;
const DELETE: u16 = 51;
/// Tombol seperti Control di kiri dan di kanan, beserta tandanya.
const MODIFIERS: [([u16; 2], NSEventModifierFlags, &str); 4] = [
    ([59, 62], NSEventModifierFlags::Control, "⌃"),
    ([58, 61], NSEventModifierFlags::Option, "⌥"),
    ([56, 60], NSEventModifierFlags::Shift, "⇧"),
    ([55, 54], NSEventModifierFlags::Command, "⌘"),
];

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

/// Semua tombolnya sedang ditahan, di aplikasi mana pun.
pub fn is_held(chord: &Chord) -> bool {
    let flags = NSEvent::modifierFlags_class();
    let is_down = |key: &u16| match modifier(*key) {
        Some((flag, _)) => flags.contains(flag),
        None => CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, *key),
    };
    !chord.keys.is_empty() && chord.keys.iter().all(is_down)
}

fn modifier(key: u16) -> Option<(NSEventModifierFlags, &'static str)> {
    let mut known = MODIFIERS.into_iter();
    known.find_map(|(keys, flag, sign)| keys.contains(&key).then_some((flag, sign)))
}

/// Yang baru direkam.
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    Shortcut(Shortcut),
    Chord(Chord),
}

pub struct RecorderState {
    /// Tulisan untuk pintasan yang sekarang.
    name: RefCell<String>,
    /// Sampai diambil oleh `take`.
    recorded: RefCell<Option<Recorded>>,
    recording: Cell<bool>,
    /// Merekam tombol yang ditahan bersamaan, dan yang sudah terkumpul.
    collected: Option<RefCell<Chord>>,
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
                self.receive(event, true);
            } else {
                // SAFETY: signature `keyDown:` milik NSResponder.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        // Kombinasi dengan Command datang lewat sini.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            if self.ivars().recording.get() {
                self.receive(event, true);
                true
            } else {
                // SAFETY: signature `performKeyEquivalent:` milik NSView.
                unsafe { msg_send![super(self), performKeyEquivalent: event] }
            }
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            if self.ivars().recording.get() {
                self.receive(event, false);
            } else {
                // SAFETY: signature `keyUp:` milik NSResponder.
                let _: () = unsafe { msg_send![super(self), keyUp: event] };
            }
        }

        // Tombol seperti Control, yang ditekan atau dilepas.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let known = modifier(event.keyCode()).filter(|_| self.ivars().recording.get());
            if let Some((flag, _)) = known {
                self.receive(event, event.modifierFlags().contains(flag));
            } else {
                // SAFETY: signature `flagsChanged:` milik NSResponder.
                let _: () = unsafe { msg_send![super(self), flagsChanged: event] };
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
    /// `collects` berarti merekam tombol yang ditahan bersamaan, bukan sebuah pintasan.
    pub fn new(
        mtm: MainThreadMarker,
        name: &str,
        collects: bool,
        target: &AnyObject,
        action: Sel,
        text: &'static Strings,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RecorderState {
            name: RefCell::new(name.to_string()),
            recorded: RefCell::default(),
            recording: Cell::default(),
            collected: collects.then(RefCell::default),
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

    /// Yang baru direkam. `None` bila rekamannya dibatalkan.
    pub fn take(&self) -> Option<Recorded> {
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
        if let Some(chord) = &self.ivars().collected {
            chord.take();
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

    /// Satu tombol ditekan atau dilepas selama direkam.
    fn receive(&self, event: &NSEvent, down: bool) {
        match &self.ivars().collected {
            Some(chord) => {
                let done = collect(&mut chord.borrow_mut(), event.keyCode(), down, || {
                    name(event)
                });
                if let Some(chord) = done {
                    let recorded = chord.map(Recorded::Chord);
                    self.ivars().recorded.replace(recorded);
                    self.finish();
                }
            }
            None if down && modifier(event.keyCode()).is_none() => self.record(event),
            None => {}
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
                let none = Recorded::Shortcut(Shortcut::default());
                self.ivars().recorded.replace(Some(none));
            }
            // Tanpa modifier, tombolnya tidak bisa lagi dipakai mengetik di aplikasi lain.
            _ if plain => {
                NSBeep();
                return;
            }
            _ => {
                let recorded = Recorded::Shortcut(shortcut);
                self.ivars().recorded.replace(Some(recorded));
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

/// Mengumpulkan tombol yang ditekan bersamaan ke dalam `chord`, sampai salah satunya dilepas. Selesai
/// bila ada hasilnya: `None` berarti dibatalkan, dan kombinasi yang kosong berarti dihapus.
fn collect(
    chord: &mut Chord,
    key: u16,
    down: bool,
    name: impl Fn() -> String,
) -> Option<Option<Chord>> {
    let known = chord.keys.contains(&key);
    match key {
        _ if !down => known.then(|| Some(std::mem::take(chord))),
        _ if known => None,
        ESCAPE if chord.keys.is_empty() => Some(None),
        DELETE if chord.keys.is_empty() => Some(Some(Chord::default())),
        _ => {
            let after_key = chord
                .keys
                .last()
                .is_some_and(|key| modifier(*key).is_none());
            if after_key {
                chord.name.push('+');
            }
            chord.keys.push(key);
            let sign = modifier(key).map(|(_, sign)| sign.to_string());
            chord.name.push_str(&sign.unwrap_or_else(name));
            None
        }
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
    fn keys_held_together_are_collected_until_one_is_released() {
        let mut chord = Chord::default();
        let mut press = |key, down| collect(&mut chord, key, down, || format!("F{key}"));
        assert_eq!(press(36, false), None, "yang memulai");
        for key in [59, 58, 103, 103, 111] {
            assert_eq!(press(key, true), None);
        }
        let expected = Chord {
            keys: vec![59, 58, 103, 111],
            name: "⌃⌥F103+F111".into(),
        };
        assert_eq!(press(103, false), Some(Some(expected)));
        assert_eq!(press(59, false), None, "mulai lagi");
        assert_eq!(press(ESCAPE, true), Some(None));
        assert_eq!(press(DELETE, true), Some(Some(Chord::default())));
    }

    #[test]
    fn every_pressed_shortcut_is_taken_once() {
        PRESSED.store(1 << ShortcutAction::Open as u32, Ordering::Relaxed);
        assert_eq!(take().collect::<Vec<_>>(), [ShortcutAction::Open]);
        assert_eq!(take().count(), 0);
    }
}
