//! Sampul album sebagai piksel, dibaca dengan Windows Imaging Component.

pub use notch_tail_core::features::music::artwork::Artwork;

use notch_tail_core::features::music::artwork::readable;
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{Interface, Result};

/// Sisi sampul paling besar, cukup untuk notch yang terbuka di skala 200%.
const LARGEST_SIDE: u32 = 384;

/// Sampul yang siap ditampilkan.
pub struct Picture {
    /// Biru, hijau, merah, dan alfa.
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Merah, hijau, biru, masing-masing 0 sampai 1.
    pub tint: [f64; 3],
}

/// Gambar sebuah ikon Windows.
pub fn from_icon(icon: HICON) -> Result<Picture> {
    // SAFETY: ikonnya ada selama fungsi ini berjalan, dan isinya disalin.
    let (pixels, width, height) = unsafe {
        let factory = factory()?;
        let bitmap = factory.CreateBitmapFromHICON(icon)?;
        copy(&factory, &bitmap.cast()?)?
    };
    let tint = average(&pixels).unwrap_or_default();
    Ok(Picture {
        pixels,
        width,
        height,
        tint,
    })
}

/// Gambar yang tepinya boleh tembus pandang, misalnya ikon aplikasi lain.
pub fn from_bitmap(bitmap: HBITMAP) -> Result<Picture> {
    // SAFETY: gambarnya ada selama fungsi ini berjalan, dan isinya disalin.
    let (pixels, width, height) = unsafe {
        let factory = factory()?;
        let bitmap = factory.CreateBitmapFromHBITMAP(
            bitmap,
            HPALETTE::default(),
            WICBitmapUsePremultipliedAlpha,
        )?;
        copy(&factory, &bitmap.cast()?)?
    };
    let tint = average(&pixels).unwrap_or_default();
    Ok(Picture {
        pixels,
        width,
        height,
        tint,
    })
}

/// `None` bila datanya bukan gambar.
pub fn decode(data: &[u8]) -> Option<Picture> {
    let (pixels, width, height) = read(data).ok()?;
    let tint = readable(average(&pixels)?);
    Some(Picture {
        pixels,
        width,
        height,
        tint,
    })
}

fn read(data: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    // SAFETY: `data` hidup lebih lama daripada stream yang membacanya, dan panjang `pixels` ikut
    // dikirim ke fungsi yang mengisinya.
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let scale = (f64::from(LARGEST_SIDE) / f64::from(width.max(height))).min(1.0);
        let shrink = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        let (width, height) = (shrink(width), shrink(height));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        copy(&factory, &scaler.cast()?)
    }
}

fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: tanpa syarat selain COM sudah dimulai di thread ini.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Piksel biru, hijau, merah, dan alfa dari sebuah gambar, beserta lebar dan tingginya.
unsafe fn copy(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
) -> Result<(Vec<u8>, u32, u32)> {
    // SAFETY: panjang `pixels` ikut dikirim ke fungsi yang mengisinya.
    unsafe {
        let (mut width, mut height) = (0, 0);
        source.GetSize(&mut width, &mut height)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        Ok((pixels, width, height))
    }
}

/// Warna rata-rata. `None` bila gambarnya tembus pandang seluruhnya.
fn average(pixels: &[u8]) -> Option<[f64; 3]> {
    let mut total = [0u64; 4];
    for pixel in pixels.as_chunks::<4>().0 {
        for (sum, value) in total.iter_mut().zip(pixel) {
            *sum += u64::from(*value);
        }
    }
    let [blue, green, red, alpha] = total.map(|sum| sum as f64);
    (alpha > 0.0).then(|| [red, green, blue].map(|sum| sum / alpha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::init_mta;

    #[test]
    fn averages_every_pixel() {
        init_mta().unwrap();
        // BMP 24 bit berukuran 2x1: merah lalu biru, ditulis sebagai biru-hijau-merah.
        let mut bmp = b"BM".to_vec();
        for value in [62, 0, 54, 40, 2, 1, 1 | 24 << 16, 0, 8, 2835, 2835, 0, 0u32] {
            bmp.extend(value.to_le_bytes());
        }
        bmp.extend([0, 0, 255, 255, 0, 0, 0, 0]);
        let picture = decode(&bmp).expect("BMP terbaca");
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.tint, readable([0.5, 0.0, 0.5]));
        assert!(decode(b"bukan gambar").is_none());
        assert!(decode(b"").is_none());
    }
}
