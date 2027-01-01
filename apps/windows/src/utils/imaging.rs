//! Membaca gambar dengan Windows Imaging Component.

use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Result;

pub fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: tanpa syarat selain COM sudah dimulai di thread ini.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Piksel biru, hijau, merah, dan alfa dari sebuah gambar, beserta lebar dan tingginya.
pub fn copy(source: &IWICBitmapSource) -> Result<(Vec<u8>, u32, u32)> {
    // SAFETY: panjang `pixels` ikut dikirim ke fungsi yang mengisinya.
    unsafe {
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, source)?;
        let (width, height) = size(&source)?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        source.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok((pixels, width, height))
    }
}

pub fn size(source: &IWICBitmapSource) -> Result<(u32, u32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: keduanya hidup selama ditulis.
    unsafe { source.GetSize(&mut width, &mut height)? };
    Ok((width, height))
}
