//! Pengaturan animasi Windows. Gerakannya sendiri dihitung di `core`.

pub use notch_tail_core::utils::animation::*;

use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

/// Pengguna mematikan efek animasi di Settings.
pub fn reduce_motion() -> bool {
    let mut animated = BOOL::from(true);
    // SAFETY: SPI_GETCLIENTAREAANIMATION menulis satu BOOL ke alamat itu.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && !animated.as_bool()
}
