//! Aksi gambar di rak file: hapus latar, ubah format, dan gabungkan jadi PDF. Semuanya lambat, jadi
//! jangan dipanggil di main thread. Hasilnya ditaruh di samping gambar aslinya.

use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2::{AllocAnyThread, ClassType};
use objc2_app_kit::NSImage;
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFURL,
};
use objc2_core_graphics::{CGColorSpace, CGImage, kCGColorSpaceSRGB};
use objc2_core_image::{CIContext, CIImage, kCIFormatRGBA8};
use objc2_foundation::{NSArray, NSDictionary, NSString, NSURL};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationImageMaxPixelSize,
    kCGImageDestinationLossyCompressionQuality, kCGImageSourceCreateThumbnailFromImageAlways,
    kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize,
};
use objc2_pdf_kit::{PDFDocument, PDFPage};
use objc2_uniform_type_identifiers::{UTType, UTTypeImage};
use objc2_vision::{VNGenerateForegroundInstanceMaskRequest, VNImageRequestHandler, VNRequest};

use crate::features::shelf::{file_url, free_path};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Png,
    Jpeg,
    Heic,
    Tiff,
    Bmp,
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Png, Self::Jpeg, Self::Heic, Self::Tiff, Self::Bmp];

    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Heic => "HEIC",
            Self::Tiff => "TIFF",
            Self::Bmp => "BMP",
        }
    }

    fn type_id(self) -> &'static str {
        match self {
            Self::Png => "public.png",
            Self::Jpeg => "public.jpeg",
            Self::Heic => "public.heic",
            Self::Tiff => "public.tiff",
            Self::Bmp => "com.microsoft.bmp",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Heic => "heic",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
        }
    }

    /// Mutunya bisa dikurangi supaya filenya lebih kecil.
    pub fn is_lossy(self) -> bool {
        matches!(self, Self::Jpeg | Self::Heic)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Conversion {
    pub format: Format,
    /// Antara 0 dan 1. Hanya untuk format yang `is_lossy`.
    pub quality: f64,
    /// Piksel di sisi terpanjang. Gambar yang lebih kecil tidak diperbesar.
    pub max_size: Option<f64>,
    pub keep_metadata: bool,
}

pub fn is_image(path: &Path) -> bool {
    let Some(extension) = path.extension() else {
        return false;
    };
    let extension = NSString::from_str(&extension.to_string_lossy());
    // SAFETY: konstanta UniformTypeIdentifiers.
    unsafe {
        UTType::typeWithFilenameExtension(&extension)
            .is_some_and(|kind| kind.conformsToType(UTTypeImage))
    }
}

pub fn convert(path: &Path, conversion: Conversion) -> Option<PathBuf> {
    let output = beside(path, conversion.format.extension())?;
    let source = open(path)?;
    let kind = CFString::from_static_str(conversion.format.type_id());
    let quality = CFNumber::new_f64(conversion.quality);
    // ImageIO memperbesar gambar yang lebih kecil dari batasnya.
    let longest = longest_side(&source)?;
    let size = conversion.max_size.filter(|size| *size < longest);
    let size = size.map(CFNumber::new_f64);
    // SAFETY: semua kunci dan nilai opsinya sesuai dengan dokumentasi ImageIO.
    unsafe {
        let url = file_url(&output);
        let destination = CGImageDestination::with_url(as_cf(&url), &kind, 1, None)?;
        let mut options: Vec<(&CFString, &CFType)> = Vec::new();
        if conversion.format.is_lossy() {
            options.push((kCGImageDestinationLossyCompressionQuality, &quality));
        }
        // BMP tidak bisa menyimpan arah gambar, jadi gambarnya sendiri yang harus diputar.
        if conversion.keep_metadata && conversion.format != Format::Bmp {
            if let Some(size) = &size {
                options.push((kCGImageDestinationImageMaxPixelSize, size));
            }
            let options = dictionary(&options);
            destination.add_image_from_source(&source, 0, Some(options.as_opaque()));
        } else {
            let image = upright(&source, size.as_deref())?;
            destination.add_image(&image, Some(dictionary(&options).as_opaque()));
        }
        destination.finalize().then_some(output)
    }
}

/// Satu halaman untuk setiap gambar.
pub fn create_pdf(paths: &[PathBuf]) -> Option<PathBuf> {
    let output = match paths {
        [path] => beside(path, "pdf")?,
        _ => free_path(paths.first()?.parent()?, "Images", "pdf"),
    };
    // SAFETY: tanpa syarat, dan urutan halamannya selalu di akhir dokumen.
    unsafe {
        let document = PDFDocument::new();
        for path in paths {
            let image = NSImage::initWithContentsOfURL(NSImage::alloc(), &file_url(path));
            let page = image.and_then(|image| PDFPage::initWithImage(PDFPage::alloc(), &image));
            if let Some(page) = page {
                document.insertPage_atIndex(&page, document.pageCount());
            }
        }
        (document.pageCount() > 0 && document.writeToURL(&file_url(&output))).then_some(output)
    }
}

/// `None` juga berarti tidak ada objek yang bisa dipisahkan dari latarnya.
pub fn remove_background(path: &Path) -> Option<PathBuf> {
    let output = beside(path, "png")?;
    let image = upright(&*open(path)?, None)?;
    // SAFETY: opsinya kosong, dan `kCIFormatRGBA8` konstanta Core Image.
    unsafe {
        let handler = VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            &image,
            &NSDictionary::new(),
        );
        let request = VNGenerateForegroundInstanceMaskRequest::new();
        let requests: Retained<NSArray<VNRequest>> =
            NSArray::from_slice(&[request.as_super().as_super()]);
        handler.performRequests_error(&requests).ok()?;
        let result = request.results()?.firstObject()?;
        let cut = result
            .generateMaskedImageOfInstances_fromRequestHandler_croppedToInstancesExtent_error(
                &result.allInstances(),
                &handler,
                false,
            )
            .ok()?;
        CIContext::new()
            .writePNGRepresentationOfImage_toURL_format_colorSpace_options_error(
                &CIImage::imageWithCVPixelBuffer(&cut),
                &file_url(&output),
                kCIFormatRGBA8,
                &*CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?,
                &NSDictionary::new(),
            )
            .ok()?;
    }
    Some(output)
}

fn beside(path: &Path, extension: &str) -> Option<PathBuf> {
    let name = path.file_stem()?.to_string_lossy();
    Some(free_path(path.parent()?, &name, extension))
}

fn open(path: &Path) -> Option<CFRetained<CGImageSource>> {
    // SAFETY: tanpa opsi.
    unsafe { CGImageSource::with_url(as_cf(&file_url(path)), None) }
}

fn longest_side(source: &CGImageSource) -> Option<f64> {
    // SAFETY: tanpa opsi.
    let image = unsafe { source.image_at_index(0, None) }?;
    Some(CGImage::width(Some(&image)).max(CGImage::height(Some(&image))) as f64)
}

/// Gambar yang sudah diputar menurut metadata kameranya.
fn upright(source: &CGImageSource, size: Option<&CFNumber>) -> Option<CFRetained<CGImage>> {
    // SAFETY: semua kunci dan nilai opsinya sesuai dengan dokumentasi ImageIO. Tanpa ukuran,
    // hasilnya sebesar gambar aslinya.
    unsafe {
        let mut options: Vec<(&CFString, &CFType)> = vec![
            (
                kCGImageSourceCreateThumbnailFromImageAlways,
                CFBoolean::new(true),
            ),
            (
                kCGImageSourceCreateThumbnailWithTransform,
                CFBoolean::new(true),
            ),
        ];
        if let Some(size) = size {
            options.push((kCGImageSourceThumbnailMaxPixelSize, size));
        }
        source.thumbnail_at_index(0, Some(dictionary(&options).as_opaque()))
    }
}

fn dictionary(options: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let (keys, values): (Vec<_>, Vec<_>) = options.iter().copied().unzip();
    CFDictionary::from_slices(&keys, &values)
}

fn as_cf(url: &NSURL) -> &CFURL {
    url.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_image_io::kCGImagePropertyOrientation;
    use std::fs;
    use std::process::Command;

    /// Gambar 60x40 dari kamera yang diputar, jadi tampil sebagai 40x60.
    fn photo(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("notch-tail-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (flat, path) = (dir.join("datar.jpg"), dir.join("foto.jpg"));
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "jpeg", "-z", "40", "60"])
            .arg(
                "/System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/ToolbarInfo.icns",
            )
            .arg("--out")
            .arg(&flat)
            .stdout(std::process::Stdio::null())
            .status();
        assert!(status.unwrap().success());
        let kind = CFString::from_static_str("public.jpeg");
        // SAFETY: nilai 6 berarti gambarnya diputar 90 derajat.
        unsafe {
            let url = file_url(&path);
            let photo = CGImageDestination::with_url(as_cf(&url), &kind, 1, None).unwrap();
            let options = dictionary(&[(kCGImagePropertyOrientation, &CFNumber::new_i32(6))]);
            photo.add_image_from_source(&open(&flat).unwrap(), 0, Some(options.as_opaque()));
            assert!(photo.finalize());
        }
        (dir, path)
    }

    fn size(path: &Path) -> (usize, usize) {
        let image = upright(&open(path).unwrap(), None).unwrap();
        (CGImage::width(Some(&image)), CGImage::height(Some(&image)))
    }

    #[test]
    fn knows_images_by_extension() {
        assert!(is_image(Path::new("/tmp/a.PNG")));
        assert!(is_image(Path::new("/tmp/a.heic")));
        assert!(!is_image(Path::new("/tmp/a.txt")));
        assert!(!is_image(Path::new("/tmp/a")));
    }

    #[test]
    fn converts_to_every_format() {
        let (dir, path) = photo("convert");
        for format in Format::ALL {
            for keep_metadata in [true, false] {
                let conversion = Conversion {
                    format,
                    quality: 0.85,
                    max_size: Some(30.0),
                    keep_metadata,
                };
                let output = convert(&path, conversion).unwrap();
                assert_eq!(output.extension().unwrap(), format.extension());
                assert_eq!(size(&output), (20, 30), "{format:?} {keep_metadata}");
            }
        }
        // Gambar yang lebih kecil tidak diperbesar, dan aslinya tidak tertimpa.
        for keep_metadata in [true, false] {
            let conversion = Conversion {
                format: Format::Jpeg,
                quality: 0.5,
                max_size: Some(1280.0),
                keep_metadata,
            };
            let output = convert(&path, conversion).unwrap();
            assert_ne!(output, path);
            assert_eq!(size(&output), (40, 60));
        }
        assert_eq!(size(&path), (40, 60));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// `PHOTO=/path/foto.jpg cargo test cuts_out_the_subject -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh foto berisi objek yang jelas"]
    fn cuts_out_the_subject() {
        let photo = std::env::var("PHOTO").expect("PHOTO berisi path foto");
        println!("{:?}", remove_background(Path::new(&photo)));
    }

    #[test]
    fn a_pdf_has_one_page_per_image() {
        let (dir, path) = photo("pdf");
        let one = create_pdf(std::slice::from_ref(&path)).unwrap();
        assert_eq!(one, dir.join("foto.pdf"));
        let two = create_pdf(&[path.clone(), path]).unwrap();
        assert_eq!(two, dir.join("Images.pdf"));
        for (path, pages) in [(one, 1), (two, 2)] {
            // SAFETY: tanpa syarat.
            let document = unsafe {
                PDFDocument::initWithURL(PDFDocument::alloc(), &file_url(&path)).unwrap()
            };
            // SAFETY: tanpa syarat.
            assert_eq!(unsafe { document.pageCount() }, pages);
        }
        fs::write(dir.join("rusak.png"), "bukan gambar").unwrap();
        assert_eq!(create_pdf(&[dir.join("rusak.png")]), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
