//! Sampul album sebagai gambar Core Graphics, dan ikon aplikasi pemutarnya.

pub use notch_tail_core::features::music::artwork::{Artwork, fetch};

use std::slice;

use notch_tail_core::features::music::artwork::readable;
use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageRep, NSImage, NSWorkspace};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSData, NSString};

/// Sampul yang siap ditampilkan.
pub struct Picture {
    pub image: Retained<CGImage>,
    /// Merah, hijau, biru, masing-masing 0 sampai 1.
    pub tint: [f64; 3],
}

/// `None` bila datanya bukan gambar.
pub fn decode(data: &[u8]) -> Option<Picture> {
    let bitmap = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(data))?;
    Some(Picture {
        image: bitmap.CGImage()?,
        tint: readable(average(&bitmap).unwrap_or([1.0; 3])),
    })
}

/// Warna rata-rata. `None` untuk format selain RGB 8 bit, misalnya sampul hitam putih.
fn average(bitmap: &NSBitmapImageRep) -> Option<[f64; 3]> {
    let samples = bitmap.samplesPerPixel() as usize;
    let (width, height) = (bitmap.pixelsWide() as usize, bitmap.pixelsHigh() as usize);
    let data = bitmap.bitmapData();
    if bitmap.bitsPerSample() != 8 || samples < 3 || bitmap.isPlanar() || data.is_null() {
        return None;
    }
    let (stride, step) = (
        bitmap.bytesPerRow() as usize,
        bitmap.bitsPerPixel() as usize / 8,
    );
    // SAFETY: bitmap non-planar berisi `height` baris, masing-masing `bytesPerRow` byte.
    let bytes = unsafe { slice::from_raw_parts(data, stride * height) };
    let mut total = [0u64; 3];
    for row in bytes.chunks_exact(stride) {
        for pixel in row.chunks_exact(step).take(width) {
            for (sum, value) in total.iter_mut().zip(pixel) {
                *sum += u64::from(*value);
            }
        }
    }
    let pixels = (width * height) as f64;
    Some(total.map(|sum| sum as f64 / pixels / 255.0))
}

/// Ikon aplikasi dengan bundle identifier `id`, bila terpasang.
pub fn app_icon(id: &str) -> Option<Retained<NSImage>> {
    let workspace = NSWorkspace::sharedWorkspace();
    let url = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    Some(workspace.iconForFile(&*url.path()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_every_pixel() {
        // BMP 24 bit berukuran 2x1: merah lalu biru, ditulis sebagai biru-hijau-merah.
        let mut bmp = b"BM".to_vec();
        for value in [62, 0, 54, 40, 2, 1, 1 | 24 << 16, 0, 8, 2835, 2835, 0, 0u32] {
            bmp.extend(value.to_le_bytes());
        }
        bmp.extend([0, 0, 255, 255, 0, 0, 0, 0]);
        let picture = decode(&bmp).expect("BMP terbaca");
        assert_eq!(picture.tint, readable([0.5, 0.0, 0.5]));
        assert!(decode(b"bukan gambar").is_none());
    }
}
