//! Membuka aplikasi saat login, lewat daftar milik pengguna di registry.

use std::env;
use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, Result};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "NotchTail";

/// Satu nilai di `HKEY_CURRENT_USER`.
pub struct Autostart {
    key: HSTRING,
    name: HSTRING,
    command: HSTRING,
}

impl Autostart {
    /// Untuk exe yang sedang berjalan.
    pub fn new() -> Self {
        Self::at(RUN, env::current_exe().unwrap_or_default())
    }

    fn at(key: &str, exe: PathBuf) -> Self {
        Self {
            key: key.into(),
            name: NAME.into(),
            // Tanpa tanda kutip, folder yang namanya memakai spasi bisa salah dibaca.
            command: format!("\"{}\"", exe.display()).into(),
        }
    }

    /// Yang terdaftar memang exe ini, bukan salinannya di folder lain.
    pub fn is_on(&self) -> bool {
        // Satu lebih panjang, supaya perintah yang lebih panjang tidak dianggap sama.
        let mut text = vec![0u16; self.command.len() + 2];
        let mut size = size_of_val(text.as_slice()) as u32;
        // SAFETY: ukuran `text` ikut dikirim.
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &self.key,
                &self.name,
                RRF_RT_REG_SZ,
                None,
                Some(text.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        let length = text.iter().position(|unit| *unit == 0);
        read.is_ok() && length.is_some_and(|length| text[..length] == *self.command)
    }

    pub fn set(&self, on: bool) -> Result<()> {
        // SAFETY: panjangnya termasuk nol penutup, yang selalu dimiliki HSTRING.
        unsafe {
            if on {
                let size = (self.command.len() + 1) * size_of::<u16>();
                let data = self.command.as_ptr().cast();
                let (key, name) = (&self.key, &self.name);
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key,
                    name,
                    REG_SZ.0,
                    Some(data),
                    size as u32,
                )
                .ok()
            } else {
                match RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.key, &self.name) {
                    ERROR_FILE_NOT_FOUND => Ok(()),
                    result => result.ok(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteKeyW;

    #[test]
    fn only_this_exe_counts_as_registered() {
        let key = format!(r"Software\NotchTail-tes-{}", std::process::id());
        let here = Autostart::at(&key, r"C:\Folder Saya\notch-tail.exe".into());
        let elsewhere = Autostart::at(&key, r"C:\Folder Saya\notch-tail.exe.bak".into());
        assert!(!here.is_on());
        here.set(false).expect("tidak ada yang dihapus");
        here.set(true).unwrap();
        assert!(here.is_on());
        assert!(!elsewhere.is_on());
        elsewhere.set(true).unwrap();
        assert!(!here.is_on(), "digantikan salinan yang lain");
        here.set(false).unwrap();
        assert!(!elsewhere.is_on());
        // SAFETY: kunci ini hanya dibuat oleh tes ini.
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(&key)) }
            .ok()
            .unwrap();
    }
}
