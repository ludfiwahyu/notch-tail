//! Volume suara sebuah aplikasi di alat yang sedang dipakai, sama seperti di Volume Mixer Windows.

use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{Interface, Result};

use crate::utils::apps;

/// Alat yang sedang dipakai untuk memutar suara. COM harus sudah dimulai di thread ini.
pub fn output() -> Result<IMMDevice> {
    // SAFETY: tanpa syarat selain COM sudah dimulai di thread ini.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

/// Volume aplikasi dengan ID `app`, 0 sampai 100. `None` bila belum pernah bersuara.
pub fn volume(app: &str) -> Option<i64> {
    let sessions = sessions(app).ok()?;
    // SAFETY: sesinya milik thread ini.
    unsafe {
        let session = sessions.first()?;
        if session.GetMute().ok()?.as_bool() {
            return Some(0);
        }
        Some((session.GetMasterVolume().ok()? * 100.0).round() as i64)
    }
}

pub fn set_volume(app: &str, percent: i64) -> Result<()> {
    let level = percent.clamp(0, 100) as f32 / 100.0;
    for session in sessions(app)? {
        // SAFETY: sesinya milik thread ini, dan tanpa pengenal peristiwa.
        unsafe {
            session.SetMasterVolume(level, std::ptr::null())?;
            session.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}

/// Satu aplikasi bisa punya beberapa sesi, misalnya browser.
fn sessions(app: &str) -> Result<Vec<ISimpleAudioVolume>> {
    let mut found = Vec::new();
    // SAFETY: semua objeknya dipakai di thread yang membuatnya.
    unsafe {
        let manager: IAudioSessionManager2 = output()?.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let session = sessions.GetSession(index)?;
            let process = session.cast::<IAudioSessionControl2>()?.GetProcessId();
            // Suara sistem tidak punya satu proses pemilik.
            let Some(path) = process.ok().and_then(apps::path_of) else {
                continue;
            };
            if apps::names(app, apps::program(&path)) {
                found.push(session.cast()?);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::init_mta;

    #[test]
    fn a_program_without_sound_has_no_volume() {
        init_mta().unwrap();
        assert_eq!(volume("tidak-ada-program-ini.exe"), None);
        // Komputer tanpa alat suara juga tidak boleh membuat pemutarnya gagal dibaca.
        let _ = set_volume("tidak-ada-program-ini.exe", 50);
    }
}
