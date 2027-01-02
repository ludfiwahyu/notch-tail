//! Nilai milik satu thread di dalam objek COM.

use std::mem::ManuallyDrop;
use std::thread::{self, ThreadId};

use windows::Win32::Foundation::RPC_E_WRONG_THREAD;
use windows::core::Result;

/// Objek COM harus bisa dikirim ke thread lain, walaupun Windows hanya memanggilnya di thread yang
/// mendaftarkannya. Nilai ini hanya terbuka di thread yang membuatnya.
pub struct Local<T> {
    value: ManuallyDrop<T>,
    thread: ThreadId,
}

// SAFETY: nilainya tidak pernah disentuh di thread lain, juga saat dilepas.
unsafe impl<T> Send for Local<T> {}
// SAFETY: sama seperti di atas.
unsafe impl<T> Sync for Local<T> {}

impl<T> Local<T> {
    pub fn new(value: T) -> Self {
        Self {
            value: ManuallyDrop::new(value),
            thread: thread::current().id(),
        }
    }

    /// Gagal di thread lain.
    pub fn get(&self) -> Result<&T> {
        if thread::current().id() == self.thread {
            Ok(&self.value)
        } else {
            Err(RPC_E_WRONG_THREAD.into())
        }
    }
}

impl<T> Drop for Local<T> {
    fn drop(&mut self) {
        // Di thread lain nilainya dibiarkan, karena melepasnya di sana tidak aman.
        if thread::current().id() == self.thread {
            // SAFETY: hanya dilepas sekali, di thread yang membuatnya.
            unsafe { ManuallyDrop::drop(&mut self.value) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn other_threads_cannot_touch_the_value() {
        let value = Rc::new(7);
        let local = Local::new(Rc::clone(&value));
        assert_eq!(**local.get().unwrap(), 7);
        let refused = thread::spawn(move || local.get().is_err()).join();
        assert!(refused.unwrap());
        // Tidak dilepas oleh thread lain.
        assert_eq!(Rc::strong_count(&value), 2);
        drop(Local::new(Rc::clone(&value)));
        assert_eq!(Rc::strong_count(&value), 2);
    }
}
