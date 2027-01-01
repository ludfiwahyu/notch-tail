//! Membaca dan mengendalikan aplikasi lain lewat Apple Event yang dikirim langsung ke prosesnya.

use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions, NSString};

use crate::features::music::Error;

const TIMEOUT_SECONDS: f64 = 1.0;
/// Event pertama memunculkan dialog izin Automation. Dialog itu ikut tertutup saat event
/// timeout, jadi beri pengguna waktu untuk menjawabnya.
const PERMISSION_TIMEOUT_SECONDS: f64 = 60.0;

/// errAEEventNotPermitted: pengguna menolak izin Automation.
const NOT_PERMITTED: i32 = -1743;
/// errAETimeout
const TIMED_OUT: i32 = -1712;

pub type Descriptor = Retained<NSAppleEventDescriptor>;
type Code = [u8; 4];

/// Aplikasi yang sedang berjalan. Event dikirim ke PID, karena AppleScript yang memakai nama
/// aplikasi bisa membuka lagi aplikasi yang sedang ditutup.
#[derive(Clone, Copy)]
pub struct App(i32);

impl App {
    pub fn running(bundle_id: &str) -> Option<Self> {
        let id = NSString::from_str(bundle_id);
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
        Some(Self(apps.firstObject()?.processIdentifier()))
    }

    /// Setara dengan `get <properti>` di AppleScript, atau properti dari properti sebelumnya di
    /// `path`.
    pub fn get(self, path: &[&Code]) -> Result<Descriptor, Error> {
        self.get_object(TIMEOUT_SECONDS, &property(path))
    }

    /// Sama seperti `get`, tetapi menunggu pengguna menjawab dialog izin.
    pub fn get_patiently(self, path: &[&Code]) -> Result<Descriptor, Error> {
        self.get_object(PERMISSION_TIMEOUT_SECONDS, &property(path))
    }

    pub fn text(self, path: &[&Code]) -> Result<String, Error> {
        let value = self.get(path)?;
        Ok(value.stringValue().map_or(String::new(), |s| s.to_string()))
    }

    pub fn boolean(self, path: &[&Code]) -> Result<bool, Error> {
        Ok(self.get(path)?.booleanValue() != 0)
    }

    pub fn get_object(
        self,
        seconds: f64,
        object: &NSAppleEventDescriptor,
    ) -> Result<Descriptor, Error> {
        let reply = self.send(seconds, b"core", b"getd", &[(b"----", object)])?;
        reply
            .paramDescriptorForKeyword(code(b"----"))
            .ok_or_else(|| error_number(&reply).into())
    }

    /// Menjalankan perintah tanpa argumen.
    pub fn run(self, class: &Code, id: &Code) -> Result<(), Error> {
        self.send(TIMEOUT_SECONDS, class, id, &[])
            .and_then(|reply| check(&reply))
    }

    /// Setara dengan `set <properti> to <nilai>`.
    pub fn set(self, path: &[&Code], value: &NSAppleEventDescriptor) -> Result<(), Error> {
        let params = [(b"----", &*property(path)), (b"data", value)];
        self.send(TIMEOUT_SECONDS, b"core", b"setd", &params)
            .and_then(|reply| check(&reply))
    }

    fn send(
        self,
        seconds: f64,
        class: &Code,
        id: &Code,
        params: &[(&Code, &NSAppleEventDescriptor)],
    ) -> Result<Descriptor, Error> {
        use NSAppleEventDescriptor as Event;
        let event = Event::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(
            code(class),
            code(id),
            Some(&Event::descriptorWithProcessIdentifier(self.0)),
            -1,
            0,
        );
        for (key, value) in params {
            event.setParamDescriptor_forKeyword(value, code(key));
        }
        event
            .sendEventWithOptions_timeout_error(NSAppleEventSendOptions::WaitForReply, seconds)
            .map_err(|error| Error::from(error.code() as i32))
    }
}

pub fn boolean(on: bool) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithBoolean(on.into())
}

pub fn integer(value: i64) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithInt32(value as i32)
}

pub fn real(value: f64) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithDouble(value)
}

pub fn enumeration(name: &Code) -> Descriptor {
    NSAppleEventDescriptor::descriptorWithEnumCode(code(name))
}

pub fn code(name: &Code) -> u32 {
    u32::from_be_bytes(*name)
}

/// Object specifier untuk properti aplikasi, atau properti dari properti sebelumnya di `path`.
pub fn property(path: &[&Code]) -> Descriptor {
    let mut object = NSAppleEventDescriptor::nullDescriptor();
    for name in path {
        object = property_of(name, &object);
    }
    object
}

pub fn property_of(name: &Code, object: &NSAppleEventDescriptor) -> Descriptor {
    let name = NSAppleEventDescriptor::descriptorWithTypeCode(code(name));
    specifier(b"prop", b"prop", &name, object)
}

/// Elemen pertama berjenis `class` di `container`.
pub fn first(class: &Code, container: &NSAppleEventDescriptor) -> Descriptor {
    specifier(class, b"indx", &integer(1), container)
}

fn specifier(
    class: &Code,
    form: &Code,
    key: &NSAppleEventDescriptor,
    container: &NSAppleEventDescriptor,
) -> Descriptor {
    let record = NSAppleEventDescriptor::recordDescriptor();
    let class = NSAppleEventDescriptor::descriptorWithTypeCode(code(class));
    for (field, value) in [
        (b"want", &*class),
        (b"form", &*enumeration(form)),
        (b"seld", key),
        (b"from", container),
    ] {
        record.setDescriptor_forKeyword(value, code(field));
    }
    record
        .coerceToDescriptorType(code(b"obj "))
        .expect("record berisi keempat field object specifier")
}

fn check(reply: &NSAppleEventDescriptor) -> Result<(), Error> {
    match error_number(reply) {
        0 => Ok(()),
        number => Err(number.into()),
    }
}

/// 0 berarti tidak ada kesalahan.
fn error_number(reply: &NSAppleEventDescriptor) -> i32 {
    let number = reply.paramDescriptorForKeyword(code(b"errn"));
    number.map_or(0, |number| number.int32Value())
}

impl From<i32> for Error {
    fn from(number: i32) -> Self {
        match number {
            NOT_PERMITTED => Self::NotPermitted,
            TIMED_OUT => Self::Timeout,
            number => Self::Other(number),
        }
    }
}
