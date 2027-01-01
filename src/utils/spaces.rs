//! Layar penuh dan layar terkunci, lewat fungsi SkyLight yang tidak didokumentasikan.

use std::ffi::CStr;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, ns_string};

use crate::utils::private::function;

const SKY_LIGHT: &CStr = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
const FULLSCREEN: i32 = 4;
/// Di atas layar kunci.
const LOCK_SCREEN_LEVEL: i32 = 400;
/// Jendelanya dipindah dari semua space lain.
const FROM_ALL_SPACES: i32 = 7;
/// Pengenal layar bila semua layar berbagi space.
const EVERY_DISPLAY: &str = "Main";

type Connection = i32;
type Space = i32;
/// CFArrayRef.
type Array = *const AnyObject;

/// Layar yang sedang dipenuhi aplikasi.
#[derive(Clone, Debug, PartialEq)]
pub struct Fullscreen {
    display: String,
    /// Bundle ID. Lebih dari satu di Split View.
    apps: Vec<String>,
}

impl Fullscreen {
    pub fn is_on(&self, display: &str) -> bool {
        self.display == display || self.display == EVERY_DISPLAY
    }

    pub fn has(&self, app: &str) -> bool {
        self.apps.iter().any(|known| known == app)
    }
}

pub struct Spaces {
    connection: Connection,
    copy_displays: unsafe extern "C" fn(Connection) -> Array,
}

impl Spaces {
    /// `None` bila macOS sudah tidak menyediakan fungsinya.
    pub fn new() -> Option<Self> {
        // SAFETY: signature fungsi-fungsi ini sama dengan yang dipakai proyek sumber terbuka lain.
        unsafe {
            let connect: unsafe extern "C" fn() -> Connection =
                function(SKY_LIGHT, c"SLSMainConnectionID")?;
            Some(Self {
                connection: connect(),
                copy_displays: function(SKY_LIGHT, c"SLSCopyManagedDisplaySpaces")?,
            })
        }
    }

    pub fn fullscreen(&self) -> Vec<Fullscreen> {
        // SAFETY: fungsinya mengembalikan CFArray baru berisi CFDictionary, atau null.
        let displays: Option<Retained<NSArray<NSDictionary<NSString>>>> =
            unsafe { Retained::from_raw((self.copy_displays)(self.connection).cast_mut().cast()) };
        displays
            .iter()
            .flat_map(|displays| displays.iter())
            .filter_map(|display| fullscreen(&display))
            .collect()
    }
}

fn fullscreen(display: &NSDictionary<NSString>) -> Option<Fullscreen> {
    let text = |value: Retained<AnyObject>| value.downcast::<NSString>().ok();
    let number = |value: Retained<AnyObject>| value.downcast::<NSNumber>().ok();
    let space = display.objectForKey(ns_string!("Current Space"))?;
    let space = space.downcast::<NSDictionary>().ok()?;
    let get = |key: &NSString| space.objectForKey(key);
    if number(get(ns_string!("type"))?)?.as_i32() != FULLSCREEN {
        return None;
    }
    // Satu PID, atau daftarnya di Split View.
    let pid = get(ns_string!("pid"));
    let pids: Vec<_> = match pid.map(Retained::downcast::<NSArray>) {
        Some(Ok(pids)) => pids.iter().filter_map(number).collect(),
        Some(Err(pid)) => number(pid).into_iter().collect(),
        None => Vec::new(),
    };
    let app = |pid: &Retained<NSNumber>| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid.as_i32())?;
        Some(app.bundleIdentifier()?.to_string())
    };
    Some(Fullscreen {
        display: text(display.objectForKey(ns_string!("Display Identifier"))?)?.to_string(),
        apps: pids.iter().filter_map(app).collect(),
    })
}

/// Space di atas layar kunci. Jendela di dalamnya tetap terlihat selama Mac terkunci.
pub struct LockScreen {
    connection: Connection,
    space: Space,
    add: unsafe extern "C" fn(Connection, Space, Array, i32) -> i32,
    remove: unsafe extern "C" fn(Connection, Array, Array) -> i32,
}

impl LockScreen {
    pub fn new() -> Option<Self> {
        // SAFETY: signature fungsi-fungsi ini sama dengan yang ada di SkyLight.
        unsafe {
            let connect: unsafe extern "C" fn() -> Connection =
                function(SKY_LIGHT, c"SLSMainConnectionID")?;
            let create: unsafe extern "C" fn(Connection, i32, i32) -> Space =
                function(SKY_LIGHT, c"SLSSpaceCreate")?;
            let set_level: unsafe extern "C" fn(Connection, Space, i32) -> i32 =
                function(SKY_LIGHT, c"SLSSpaceSetAbsoluteLevel")?;
            let show: unsafe extern "C" fn(Connection, Array) -> i32 =
                function(SKY_LIGHT, c"SLSShowSpaces")?;
            let add = function(SKY_LIGHT, c"SLSSpaceAddWindowsAndRemoveFromSpaces")?;
            let remove = function(SKY_LIGHT, c"SLSRemoveWindowsFromSpaces")?;
            let connection = connect();
            let space = create(connection, 1, 0);
            set_level(connection, space, LOCK_SCREEN_LEVEL);
            show(connection, pointer(&numbers(space)));
            Some(Self {
                connection,
                space,
                add,
                remove,
            })
        }
    }

    pub fn add(&self, window: isize) {
        let windows = numbers(window as i32);
        // SAFETY: signature-nya di atas, dan arraynya hidup selama fungsi ini berjalan.
        unsafe {
            (self.add)(
                self.connection,
                self.space,
                pointer(&windows),
                FROM_ALL_SPACES,
            );
        }
    }

    pub fn remove(&self, window: isize) {
        let (windows, spaces) = (numbers(window as i32), numbers(self.space));
        // SAFETY: sama seperti `add`.
        unsafe { (self.remove)(self.connection, pointer(&windows), pointer(&spaces)) };
    }
}

fn numbers(value: i32) -> Retained<NSArray<NSNumber>> {
    NSArray::from_retained_slice(&[NSNumber::new_i32(value)])
}

fn pointer(array: &NSArray<NSNumber>) -> Array {
    NonNull::from(array).as_ptr().cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cek manual: buka aplikasi layar penuh.
    /// `cargo test print_fullscreen -- --ignored --nocapture`
    #[test]
    #[ignore = "tergantung aplikasi yang sedang terbuka"]
    fn print_fullscreen() {
        println!("{:?}", Spaces::new().map(|spaces| spaces.fullscreen()));
    }
}
