//! Volume Windows dan kecerahan layar bawaan. Semua nilainya antara 0 dan 1.

use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::{
    DISPLAY_BRIGHTNESS, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{Owned, Result, w};

use super::Kind;
use crate::utils::audio;

/// Mengatur kecerahan untuk pemakaian dengan baterai dan dengan pengisi daya sekaligus.
const BOTH: u8 = 3;
const INTERVAL: Duration = Duration::from_millis(150);
/// Jarak pembacaan di komputer yang layarnya tidak diatur Windows.
const IDLE_INTERVAL: Duration = Duration::from_secs(10);
/// Tombol kecerahan mengubahnya sekaligus sebanyak ini. Sensor cahaya mengubahnya sedikit demi sedikit.
const JUMP: f32 = 0.045;

/// `None` bila tidak ada alat yang bisa diatur. Volume yang dibisukan terbaca 0.
pub fn read(kind: Kind) -> Option<f32> {
    match kind {
        Kind::Volume => {
            let volume = endpoint().ok()?;
            // SAFETY: objeknya milik thread ini.
            unsafe {
                if volume.GetMute().ok()?.as_bool() {
                    return Some(0.0);
                }
                volume.GetMasterVolumeLevelScalar().ok()
            }
        }
        Kind::Brightness => brightness().ok(),
        // Windows tidak punya API untuk lampu keyboard.
        Kind::Keyboard => None,
    }
}

pub fn set(kind: Kind, value: f32) {
    let value = value.clamp(0.0, 1.0);
    let changed = match kind {
        Kind::Volume => set_volume(value),
        Kind::Brightness => set_brightness(value),
        Kind::Keyboard => Ok(()),
    };
    if let Err(error) = changed {
        eprintln!("{kind:?} gagal diubah: {error}");
    }
}

/// Menambah dari volume sebelum dibisukan, sama seperti Windows.
pub fn change(kind: Kind, change: f32) -> Option<f32> {
    let current = match kind {
        // SAFETY: objeknya milik thread ini.
        Kind::Volume => unsafe { endpoint().ok()?.GetMasterVolumeLevelScalar().ok() },
        _ => read(kind),
    }?;
    let value = (current + change).clamp(0.0, 1.0);
    set(kind, value);
    Some(value)
}

/// Membisukan atau membunyikan, lalu mengembalikan volume yang terdengar.
pub fn toggle_mute() -> Option<f32> {
    let volume = endpoint().ok()?;
    // SAFETY: objeknya milik thread ini, dan tanpa pengenal peristiwa.
    unsafe {
        let muted = !volume.GetMute().ok()?.as_bool();
        volume.SetMute(muted, std::ptr::null()).ok()?;
        if muted {
            return Some(0.0);
        }
        volume.GetMasterVolumeLevelScalar().ok()
    }
}

/// Volume utama alat yang sedang dipakai. COM harus sudah dimulai di thread ini.
fn endpoint() -> Result<IAudioEndpointVolume> {
    // SAFETY: alatnya milik thread ini.
    unsafe { audio::output()?.Activate(CLSCTX_ALL, None) }
}

fn set_volume(value: f32) -> Result<()> {
    let volume = endpoint()?;
    // SAFETY: objeknya milik thread ini, dan tanpa pengenal peristiwa.
    unsafe {
        volume.SetMasterVolumeLevelScalar(value, std::ptr::null())?;
        if value > 0.0 {
            volume.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}

/// Layar bawaan laptop. Gagal dibuka di komputer yang tidak punya.
fn panel() -> Result<Owned<HANDLE>> {
    // SAFETY: handle-nya dilepas oleh Owned.
    unsafe {
        let panel = CreateFileW(
            w!(r"\\.\LCD"),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES::default(),
            None,
        )?;
        Ok(Owned::new(panel))
    }
}

fn brightness() -> Result<f32> {
    let panel = panel()?;
    let (mut state, mut size) = (DISPLAY_BRIGHTNESS::default(), 0);
    // SAFETY: `state` hidup selama ditulis, dan ukurannya ikut dikirim.
    unsafe {
        DeviceIoControl(
            *panel,
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<DISPLAY_BRIGHTNESS>() as u32,
            Some(&mut size),
            None,
        )?;
    }
    // 1 berarti yang berlaku adalah nilai untuk pemakaian dengan pengisi daya.
    let percent = if state.ucDisplayPolicy == 1 {
        state.ucACBrightness
    } else {
        state.ucDCBrightness
    };
    Ok(f32::from(percent.min(100)) / 100.0)
}

fn set_brightness(value: f32) -> Result<()> {
    let panel = panel()?;
    let percent = (value * 100.0).round() as u8;
    let state = DISPLAY_BRIGHTNESS {
        ucDisplayPolicy: BOTH,
        ucACBrightness: percent,
        ucDCBrightness: percent,
    };
    // SAFETY: `state` hanya dibaca, dan ukurannya ikut dikirim.
    unsafe {
        DeviceIoControl(
            *panel,
            IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
            Some((&raw const state).cast()),
            size_of::<DISPLAY_BRIGHTNESS>() as u32,
            None,
            0,
            Some(&mut 0),
            None,
        )
    }
}

/// Tombol kecerahan tidak sampai ke aplikasi, jadi perubahannya diketahui dari nilainya.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    last: Option<f32>,
    read_at: Option<Instant>,
}

impl Watch {
    /// Dipanggil tiap tick. Mengembalikan kecerahan yang baru saja diubah pengguna.
    pub fn update(&mut self, read: impl FnOnce() -> Option<f32>, now: Instant) -> Option<f32> {
        let interval = if self.last.is_some() {
            INTERVAL
        } else {
            IDLE_INTERVAL
        };
        if self.read_at.is_some_and(|at| now - at < interval) {
            return None;
        }
        self.read_at = Some(now);
        let new = read();
        let old = std::mem::replace(&mut self.last, new)?;
        new.filter(|new| (new - old).abs() >= JUMP)
    }

    /// Nilainya baru saja diubah dari slider di notch.
    pub fn set(&mut self, value: f32) {
        self.last = Some(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sudden_brightness_changes_are_shown() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let mut at = start;
        let mut read = |value: Option<f32>| {
            at += IDLE_INTERVAL;
            watch.update(|| value, at)
        };
        assert_eq!(read(Some(0.5)), None, "pembacaan pertama");
        assert_eq!(read(Some(0.5)), None);
        assert_eq!(read(Some(0.6)), Some(0.6));
        assert_eq!(read(Some(0.62)), None, "sensor cahaya");
        assert_eq!(read(None), None, "layarnya dilipat");
        assert_eq!(read(Some(1.0)), None);
    }

    #[test]
    fn computers_without_a_built_in_screen_are_rarely_asked() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert_eq!(watch.update(|| None, start), None);
        let soon = start + IDLE_INTERVAL / 2;
        assert_eq!(watch.update(|| panic!("terlalu cepat"), soon), None);
    }

    /// `cargo test -p notch-tail-windows print_levels -- --ignored --nocapture`
    #[test]
    #[ignore = "membaca volume dan kecerahan komputer ini"]
    fn print_levels() {
        windows::core::init_mta().unwrap();
        for kind in [Kind::Volume, Kind::Brightness, Kind::Keyboard] {
            println!("{kind:?}: {:?}", read(kind));
        }
    }
}
