//! Sampul album: diunduh dari alamatnya, lalu dipakai sebagai gambar dan warna aksen notch.

use std::slice;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_app_kit::{NSBitmapImageRep, NSImage, NSWorkspace};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSData, NSString};

/// Kecerahan minimum warna aksen, supaya terbaca di latar hitam.
const MIN_BRIGHTNESS: f64 = 0.6;

#[derive(Debug)]
pub struct Artwork {
    pub url: String,
    pub data: Vec<u8>,
}

/// Sampul yang siap ditampilkan.
pub struct Picture {
    pub image: Retained<CGImage>,
    /// Merah, hijau, biru, masing-masing 0 sampai 1.
    pub tint: [f64; 3],
}

pub fn fetch(url: &str) -> Result<Artwork, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let data = agent.get(url).call()?.body_mut().read_to_vec()?;
    Ok(Artwork {
        url: url.to_string(),
        data,
    })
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

/// Dicampur putih seperlunya. Mengalikan warnanya saja tidak cukup untuk biru atau merah tua.
fn readable(color: [f64; 3]) -> [f64; 3] {
    let brightness = brightness(color);
    if brightness >= MIN_BRIGHTNESS {
        return color;
    }
    let white = (MIN_BRIGHTNESS - brightness) / (1.0 - brightness);
    color.map(|value| value + (1.0 - value) * white)
}

/// Ikon aplikasi dengan bundle identifier `id`, bila terpasang.
pub fn app_icon(id: &str) -> Option<Retained<NSImage>> {
    let workspace = NSWorkspace::sharedWorkspace();
    let url = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    Some(workspace.iconForFile(&*url.path()?))
}

fn brightness([red, green, blue]: [f64; 3]) -> f64 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_colors_become_readable_and_keep_their_hue() {
        for color in [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.4, 0.05, 0.05]] {
            let result = readable(color);
            assert!(
                (brightness(result) - MIN_BRIGHTNESS).abs() < 1e-9,
                "{color:?}"
            );
        }
        let [red, green, blue] = readable([0.4, 0.05, 0.05]);
        assert!(red > green && green == blue);
        assert_eq!(readable([0.9, 0.8, 0.7]), [0.9, 0.8, 0.7]);
    }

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
