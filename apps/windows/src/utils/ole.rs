//! Isi yang dipindahkan antar aplikasi: diseret dengan mouse, atau lewat clipboard.

use windows::Win32::Foundation::{E_OUTOFMEMORY, GlobalFree, HGLOBAL};
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize, ReleaseStgMedium};
use windows::core::{PCWSTR, Result};

/// Daftar file.
pub const FILES: u16 = 15;
/// Teks UTF-16 yang diakhiri nol.
pub const TEXT: u16 = 13;

/// Seret dan lepas bisa dipakai di thread ini selama nilainya ada.
pub struct Ole(());

impl Ole {
    pub fn start() -> Result<Self> {
        // SAFETY: ditutup lagi oleh Drop di thread yang sama.
        unsafe { OleInitialize(None)? };
        Ok(Self(()))
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: pasangan OleInitialize di `start`.
        unsafe { OleUninitialize() };
    }
}

/// Nomor format dengan nama itu.
pub fn format(name: PCWSTR) -> u16 {
    // SAFETY: semua namanya konstanta. Nomor format selalu muat di 16 bit.
    unsafe { RegisterClipboardFormatW(name) as u16 }
}

fn wanted(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

pub fn has(data: &IDataObject, format: u16) -> bool {
    // SAFETY: format yang ditanyakan hidup selama fungsinya berjalan.
    unsafe { data.QueryGetData(&wanted(format)) }.0 == 0
}

/// Membaca isi dengan format itu. Memorinya hanya ada selama `read` berjalan.
pub fn with<T>(data: &IDataObject, format: u16, read: impl FnOnce(HGLOBAL) -> T) -> Option<T> {
    // SAFETY: jenis isinya diperiksa sebelum dibaca, dan dilepas setelah itu.
    unsafe {
        let mut medium = data.GetData(&wanted(format)).ok()?;
        let result = (medium.tymed == TYMED_HGLOBAL.0 as u32).then(|| read(medium.u.hGlobal));
        ReleaseStgMedium(&mut medium);
        result
    }
}

/// Seluruh isi dengan format itu. Panjangnya bisa lebih besar daripada yang ditulis.
pub fn bytes(data: &IDataObject, format: u16) -> Option<Vec<u8>> {
    with(data, format, copy)
}

pub fn text(data: &IDataObject, format: u16) -> Option<String> {
    with(data, format, read_text)
}

/// Menambahkan isi dengan format itu.
pub fn set(data: &IDataObject, format: u16, bytes: &[u8]) -> Result<()> {
    let memory = allocate(bytes)?;
    let mut medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    };
    medium.u.hGlobal = memory;
    // SAFETY: memorinya milik `data` sejak fungsinya berhasil, dan dilepas di sini bila gagal.
    unsafe {
        data.SetData(&wanted(format), &medium, true)
            .inspect_err(|_| {
                let _ = GlobalFree(Some(memory));
            })
    }
}

/// Teks sebagai UTF-16 yang diakhiri nol.
pub fn encode(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// Memori bersama yang berisi `bytes`.
pub fn allocate(bytes: &[u8]) -> Result<HGLOBAL> {
    // SAFETY: yang ditulis sebanyak yang diminta, selama memorinya terkunci.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(E_OUTOFMEMORY.into());
        }
        start.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        // Hasilnya gagal saat kuncinya lepas seluruhnya, seperti yang diharapkan.
        let _ = GlobalUnlock(memory);
        Ok(memory)
    }
}

fn copy(memory: HGLOBAL) -> Vec<u8> {
    // SAFETY: yang dibaca sebanyak ukurannya, selama memorinya terkunci.
    unsafe {
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        bytes
    }
}

/// Teks UTF-16 sampai nol yang pertama.
pub fn read_text(memory: HGLOBAL) -> String {
    let bytes = copy(memory);
    let units = bytes.as_chunks::<2>().0.iter().copied();
    let units = units.map(u16::from_le_bytes).take_while(|unit| *unit != 0);
    String::from_utf16_lossy(&units.collect::<Vec<_>>())
}
