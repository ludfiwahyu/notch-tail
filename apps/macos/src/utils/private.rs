//! Fungsi dari framework macOS yang tidak didokumentasikan. Semuanya dicari saat dipakai, jadi
//! aplikasi ini tetap berjalan bila macOS menghapusnya.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem;

const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Memuat framework itu, bila ada.
pub fn load(path: &CStr) -> Option<*mut c_void> {
    // SAFETY: `path` string C yang sah.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    (!handle.is_null()).then_some(handle)
}

/// # Safety
/// `F` harus pointer fungsi dengan signature milik fungsi `name`.
pub unsafe fn function<F: Copy>(library: &CStr, name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    let library = load(library)?;
    // SAFETY: `library` baru saja dibuka dan tidak pernah ditutup, dan `F` seukuran pointer.
    unsafe {
        let pointer = dlsym(library, name.as_ptr());
        (!pointer.is_null()).then(|| mem::transmute_copy(&pointer))
    }
}
