//! Aksi gambar di rak file: ubah format dan gabungkan jadi PDF. Semuanya lambat, jadi jangan
//! dipanggil di main thread. Hasilnya ditaruh di samping gambar aslinya.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{ptr, thread};

use windows::Win32::Foundation::{E_INVALIDARG, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, IPropertyBag2, PROPBAG2, PROPVARIANT,
};
use windows::Win32::System::Com::{IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, HSTRING, IUnknown, Interface, PWSTR, Result, init_mta};

use super::conversion::{Conversion, Format};
use super::pdf::{Document, Image, Pixels};
use super::{beside, pdf_path};
use crate::utils::imaging::{copy, factory, size};

/// Mutu foto di PDF.
const PAGE_QUALITY: f64 = 0.92;
/// Piksel per inci bila gambarnya tidak menyebutkannya.
const USUAL_DPI: f64 = 96.0;
/// Arah gambar menurut kameranya. Angka 1 berarti sudah tegak.
const ORIENTATION: &str = "System.Photo.Orientation";
const UPRIGHT: u16 = 1;
/// Bagian EXIF yang berisi keterangan, pembuat dan jenis kamera, aplikasi, waktu, pembuat foto, hak
/// cipta, lalu rincian fotonya dan letaknya. Sisanya tentang susunan filenya sendiri.
const CAMERA_PARTS: [&str; 9] = [
    "/{ushort=270}",
    "/{ushort=271}",
    "/{ushort=272}",
    "/{ushort=305}",
    "/{ushort=306}",
    "/{ushort=315}",
    "/{ushort=33432}",
    "/exif",
    "/gps",
];
/// Keterangan yang juga dikenal format tanpa EXIF, misalnya PNG.
const NOTES: [&str; 13] = [
    "System.Title",
    "System.Author",
    "System.Copyright",
    "System.Comment",
    "System.ApplicationName",
    "System.Photo.DateTaken",
    "System.Photo.CameraManufacturer",
    "System.Photo.CameraModel",
    "System.Photo.LensModel",
    "System.Photo.ExposureTime",
    "System.Photo.FNumber",
    "System.Photo.ISOSpeed",
    "System.Photo.FocalLength",
];

/// HEIC hanya bisa dibuat bila codec-nya terpasang, dan mencobanya lambat.
static MAKES_HEIC: OnceLock<bool> = OnceLock::new();

fn container(format: Format) -> GUID {
    match format {
        Format::Png => GUID_ContainerFormatPng,
        Format::Jpeg => GUID_ContainerFormatJpeg,
        Format::Heic => GUID_ContainerFormatHeif,
        Format::Tiff => GUID_ContainerFormatTiff,
        Format::Bmp => GUID_ContainerFormatBmp,
    }
}

/// Mencari tahu format yang bisa dibuat, di thread lain.
pub fn prepare() {
    if MAKES_HEIC.get().is_none() {
        thread::spawn(|| MAKES_HEIC.get_or_init(makes_heic));
    }
}

/// Format yang bisa dibuat di komputer ini. Tanpa HEIC selama `prepare` belum selesai.
pub fn formats() -> Vec<Format> {
    let heic = MAKES_HEIC.get() == Some(&true);
    let formats = Format::ALL.into_iter();
    formats
        .filter(|format| heic || *format != Format::Heic)
        .collect()
}

/// Codec-nya bisa terpasang tanpa bisa menulis, jadi sebuah gambar kecil benar-benar dibuat.
fn makes_heic() -> bool {
    const SIDE: u32 = 64;
    let make = || {
        init_mta()?;
        let pixels = [128; (SIDE * SIDE * 3) as usize];
        // SAFETY: ukuran gambarnya sesuai dengan jumlah pikselnya.
        let picture = unsafe {
            let format = &GUID_WICPixelFormat24bppBGR;
            factory()?.CreateBitmapFromMemory(SIDE, SIDE, format, SIDE * 3, &pixels)?
        };
        let conversion = Conversion {
            format: Format::Heic,
            quality: 0.5,
            max_size: None,
            keep_metadata: false,
        };
        encode(&picture.cast()?, &memory()?, conversion, USUAL_DPI, |_| {})
    };
    make().is_ok()
}

/// Bisa dibaca sebagai gambar di komputer ini, menurut ekstensinya.
pub fn is_image(path: &Path) -> bool {
    static READABLE: OnceLock<Vec<String>> = OnceLock::new();
    let readable = READABLE.get_or_init(|| {
        extensions().unwrap_or_else(|error| {
            eprintln!("daftar format gambar tidak terbaca: {error}");
            Vec::new()
        })
    });
    path.extension().is_some_and(|extension| {
        let extension = extension.to_string_lossy();
        readable
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&extension))
    })
}

/// Ekstensi semua format yang punya pembacanya di Windows, tanpa titik.
fn extensions() -> Result<Vec<String>> {
    /// Cukup untuk daftar terpanjang, yaitu milik kamera.
    const LONGEST_LIST: usize = 2048;
    let mut found = Vec::new();
    // SAFETY: panjang setiap buffer ikut dikirim ke fungsi yang mengisinya.
    unsafe {
        let options = WICComponentEnumerateDefault.0 as u32;
        let decoders = factory()?.CreateComponentEnumerator(WICDecoder.0 as u32, options)?;
        loop {
            let mut decoder = [None];
            let _ = decoders.Next(&mut decoder, None);
            let [Some(decoder)] = decoder else {
                return Ok(found);
            };
            let decoder: IWICBitmapCodecInfo = decoder.cast()?;
            let mut names = [0; LONGEST_LIST];
            let mut length = 0;
            decoder.GetFileExtensions(&mut names, &mut length)?;
            let names = names.split(|unit| *unit == 0).next().unwrap_or_default();
            let names = String::from_utf16_lossy(names);
            let names = names.split(',');
            found.extend(names.map(|name| name.trim_start_matches('.').to_string()));
        }
    }
}

pub fn convert(path: &Path, conversion: Conversion) -> Result<PathBuf> {
    let output = beside(path, conversion.format.extension()).ok_or(E_INVALIDARG)?;
    let photo = Photo::open(path)?;
    let source = photo.upright(conversion.max_size)?;
    let source = match conversion.format {
        Format::Png | Format::Tiff => source,
        Format::Jpeg => opaque(source)?,
        // Keduanya tidak menyimpan profil warna.
        Format::Heic | Format::Bmp => opaque(photo.in_usual_colors(source))?,
    };
    let write = || {
        // SAFETY: namanya hidup selama fungsinya berjalan.
        let stream = unsafe {
            let stream = factory()?.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(&*output), GENERIC_WRITE.0)?;
            stream.cast()?
        };
        encode(&source, &stream, conversion, photo.dpi(), |frame| {
            if !matches!(conversion.format, Format::Heic | Format::Bmp) {
                photo.copy_colors(frame);
            }
            if conversion.keep_metadata {
                photo.copy_metadata(frame, conversion.format, &source);
            }
        })
    };
    write().inspect_err(|_| {
        // File yang tidak selesai tidak bisa dibuka.
        let _ = fs::remove_file(&output);
    })?;
    Ok(output)
}

/// Satu halaman untuk setiap gambar. Yang tidak terbaca dilewati.
pub fn create_pdf(paths: &[PathBuf]) -> Result<PathBuf> {
    let output = pdf_path(paths).ok_or(E_INVALIDARG)?;
    let write = || -> Result<()> {
        let mut document = Document::new(BufWriter::new(File::create_new(&output)?))?;
        let mut last = Err(E_INVALIDARG.into());
        for path in paths {
            last = page(path)
                .and_then(|page| Ok(document.add(&page)?))
                .or(last);
        }
        document.finish()?;
        last
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&output);
    })?;
    Ok(output)
}

fn page(path: &Path) -> Result<Image> {
    let photo = Photo::open(path)?;
    let source = opaque(photo.in_usual_colors(photo.upright(None)?))?;
    let (width, height) = size(&source)?;
    // Format ini biasanya dipakai untuk gambar dengan tepi tajam, yang rusak di JPEG.
    let is_sharp = [
        GUID_ContainerFormatPng,
        GUID_ContainerFormatBmp,
        GUID_ContainerFormatGif,
        GUID_ContainerFormatTiff,
        GUID_ContainerFormatIco,
    ]
    .contains(&photo.container);
    let pixels = if is_sharp {
        Pixels::Rgb(rgb(&source)?)
    } else {
        let stream = memory()?;
        let conversion = Conversion {
            format: Format::Jpeg,
            quality: PAGE_QUALITY,
            max_size: None,
            keep_metadata: false,
        };
        encode(&source, &stream, conversion, photo.dpi(), |_| {})?;
        Pixels::Jpeg(content(&stream)?)
    };
    Ok(Image {
        pixels,
        width,
        height,
        dpi: photo.dpi(),
    })
}

/// Gambar pertama di sebuah file.
struct Photo {
    factory: IWICImagingFactory,
    frame: IWICBitmapFrameDecode,
    /// Jenis filenya.
    container: GUID,
    /// Lihat `ORIENTATION`.
    orientation: u16,
}

impl Photo {
    fn open(path: &Path) -> Result<Self> {
        let factory = factory()?;
        // SAFETY: namanya hidup selama fungsinya berjalan.
        let (frame, container) = unsafe {
            let decoder = factory.CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            (decoder.GetFrame(0)?, decoder.GetContainerFormat()?)
        };
        let mut photo = Self {
            factory,
            frame,
            container,
            orientation: UPRIGHT,
        };
        let orientation = photo.metadata(&HSTRING::from(ORIENTATION));
        photo.orientation = orientation
            .and_then(|value| u16::try_from(&value).ok())
            .unwrap_or(UPRIGHT);
        Ok(photo)
    }

    fn metadata(&self, name: &HSTRING) -> Option<PROPVARIANT> {
        let mut value = PROPVARIANT::default();
        // SAFETY: `value` hidup selama ditulis.
        unsafe {
            let reader = self.frame.GetMetadataQueryReader().ok()?;
            reader.GetMetadataByName(name, &mut value).ok()?;
        }
        Some(value)
    }

    /// Nilai yang bisa ditulis ke gambar lain. Sekelompok nilai harus disalin dulu.
    fn writable(&self, value: PROPVARIANT) -> Option<PROPVARIANT> {
        let Ok(group) = IUnknown::try_from(&value) else {
            return Some(value);
        };
        // SAFETY: kelompoknya hidup selama disalin.
        let copy = unsafe {
            let group: IWICMetadataQueryReader = group.cast().ok()?;
            let copy = self
                .factory
                .CreateQueryWriterFromReader(&group, ptr::null());
            copy.ok()?.cast::<IUnknown>().ok()?
        };
        Some(copy.into())
    }

    fn dpi(&self) -> f64 {
        let (mut dpi, mut vertical) = (0.0, 0.0);
        // SAFETY: keduanya hidup selama ditulis.
        let read = unsafe { self.frame.GetResolution(&mut dpi, &mut vertical) };
        if read.is_ok() && dpi >= 1.0 {
            dpi
        } else {
            USUAL_DPI
        }
    }

    /// Gambar yang sudah diputar menurut kameranya, dengan sisi terpanjang `longest` piksel. Yang
    /// lebih kecil tidak diperbesar.
    fn upright(&self, longest: Option<f64>) -> Result<IWICBitmapSource> {
        let mut source = self.simple()?;
        // SAFETY: semua objeknya baru dibuat, dan diisi sebelum dipakai.
        unsafe {
            let (width, height) = size(&source)?;
            let actual = f64::from(width.max(height));
            if let Some(longest) = longest.filter(|longest| *longest < actual) {
                let shrink =
                    |side: u32| ((f64::from(side) * longest / actual).round() as u32).max(1);
                let scaler = self.factory.CreateBitmapScaler()?;
                let mode = WICBitmapInterpolationModeFant;
                scaler.Initialize(&source, shrink(width), shrink(height), mode)?;
                source = scaler.cast()?;
            }
            let transform = transform(self.orientation);
            if transform != WICBitmapTransformRotate0 {
                // Gambar yang diputar dibaca per kolom, yang sangat lambat langsung dari filenya.
                let stored = self
                    .factory
                    .CreateBitmapFromSource(&source, WICBitmapCacheOnLoad)?;
                let rotator = self.factory.CreateBitmapFlipRotator()?;
                rotator.Initialize(&stored, transform)?;
                source = rotator.cast()?;
            }
        }
        Ok(source)
    }

    /// Gambar dengan warna yang bisa diperkecil dan ditulis ke semua format.
    fn simple(&self) -> Result<IWICBitmapSource> {
        // SAFETY: tanpa syarat.
        unsafe {
            let format = self.frame.GetPixelFormat()?;
            let info = pixel_format(&self.factory, &format)?;
            let is_indexed =
                info.GetNumericRepresentation()? == WICPixelFormatNumericRepresentationIndexed;
            if is_indexed || info.GetBitsPerPixel()? < 8 {
                WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &self.frame)
            } else if self.is_for_print()? {
                WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &self.frame)
            } else {
                self.frame.cast()
            }
        }
    }

    /// Warnanya sian, magenta, kuning, dan hitam.
    fn is_for_print(&self) -> Result<bool> {
        // SAFETY: tanpa syarat.
        unsafe {
            let info = pixel_format(&self.factory, &self.frame.GetPixelFormat()?)?;
            Ok(info.GetChannelCount()? == 4 && !info.SupportsTransparency()?.as_bool())
        }
    }

    /// Profil warna gambarnya. Kosong bila tidak ada.
    fn colors(&self) -> Result<Vec<Option<IWICColorContext>>> {
        // Warna cetak sudah diubah oleh `simple`.
        if self.is_for_print()? {
            return Ok(Vec::new());
        }
        // SAFETY: jumlah profilnya ditanyakan dulu, dan semuanya baru dibuat.
        unsafe {
            let mut count = 0;
            self.frame.GetColorContexts(&mut [], &mut count)?;
            let colors = (0..count).map(|_| self.factory.CreateColorContext().map(Some));
            let mut colors: Vec<_> = colors.collect::<Result<_>>()?;
            if !colors.is_empty() {
                self.frame.GetColorContexts(&mut colors, &mut count)?;
            }
            Ok(colors)
        }
    }

    /// Tanpa profilnya, warna gambar dari kamera menjadi pudar.
    fn copy_colors(&self, frame: &IWICBitmapFrameEncode) {
        if let Ok(colors) = self.colors()
            && !colors.is_empty()
        {
            // SAFETY: semua profilnya sudah diisi. Gagal bila formatnya tidak bisa menyimpannya.
            let _ = unsafe { frame.SetColorContexts(&colors) };
        }
    }

    /// Warna yang benar di format tanpa profil warna.
    fn in_usual_colors(&self, source: IWICBitmapSource) -> IWICBitmapSource {
        let change = || -> Result<IWICBitmapSource> {
            /// Nomor sRGB di EXIF.
            const SRGB: u32 = 1;
            // SAFETY: profil tujuannya diisi sebelum dipakai.
            unsafe {
                let colors = self.colors()?.into_iter().flatten();
                let mut profiles = colors.filter(|color| {
                    color
                        .GetType()
                        .is_ok_and(|kind| kind == WICColorContextProfile)
                });
                let profile = profiles.next().ok_or(E_INVALIDARG)?;
                let usual = self.factory.CreateColorContext()?;
                usual.InitializeFromExifColorSpace(SRGB)?;
                let changed = self.factory.CreateColorTransformer()?;
                let info = pixel_format(&self.factory, &source.GetPixelFormat()?)?;
                let format = if info.SupportsTransparency()?.as_bool() {
                    GUID_WICPixelFormat32bppBGRA
                } else {
                    GUID_WICPixelFormat24bppBGR
                };
                changed.Initialize(&source, &profile, &usual, &format)?;
                changed.cast()
            }
        };
        change().unwrap_or(source)
    }

    /// Menyalin metadata yang dikenal kedua formatnya. Arahnya selalu tegak, karena gambarnya sudah
    /// diputar.
    fn copy_metadata(
        &self,
        frame: &IWICBitmapFrameEncode,
        format: Format,
        source: &IWICBitmapSource,
    ) {
        // SAFETY: tanpa syarat.
        let Ok(writer) = (unsafe { frame.GetMetadataQueryWriter() }) else {
            return;
        };
        // Gagal bila formatnya tidak mengenal nama atau nilainya, dan sisanya tetap disalin.
        let set = |name: &HSTRING, value: &PROPVARIANT| {
            // SAFETY: nama dan nilainya hidup selama fungsinya berjalan.
            let _ = unsafe { writer.SetMetadataByName(name, value) };
        };
        let copy = |from: &str, to: &str| {
            let value = self.metadata(&HSTRING::from(from));
            if let Some(value) = value.and_then(|value| self.writable(value)) {
                set(&HSTRING::from(to), &value);
            }
        };
        let (from, to) = (xmp(self.container), xmp(container(format)));
        if let Some((from, to)) = from.zip(to) {
            copy(from, to);
        }
        let (from, to) = (exif(self.container), exif(container(format)));
        if let Some((from, to)) = from.zip(to) {
            for part in CAMERA_PARTS {
                copy(&format!("{from}{part}"), &format!("{to}{part}"));
            }
            let (width, height) = size(source).unwrap_or_default();
            for (part, side) in [(40962, width), (40963, height)] {
                let part = format!("/exif/{{ushort={part}}}");
                if self
                    .metadata(&HSTRING::from(format!("{from}{part}")))
                    .is_some()
                {
                    set(&HSTRING::from(format!("{to}{part}")), &side.into());
                }
            }
        } else {
            for name in NOTES {
                copy(name, name);
            }
        }
        if self.orientation != UPRIGHT {
            set(&HSTRING::from(ORIENTATION), &UPRIGHT.into());
        }
    }
}

/// Tempat metadata EXIF di jenis file itu.
fn exif(container: GUID) -> Option<&'static str> {
    if container == GUID_ContainerFormatJpeg {
        Some("/app1/ifd")
    } else if [GUID_ContainerFormatTiff, GUID_ContainerFormatHeif].contains(&container) {
        Some("/ifd")
    } else {
        None
    }
}

/// Tempat metadata XMP di jenis file itu.
fn xmp(container: GUID) -> Option<&'static str> {
    if container == GUID_ContainerFormatTiff {
        Some("/ifd/xmp")
    } else if [
        GUID_ContainerFormatJpeg,
        GUID_ContainerFormatHeif,
        GUID_ContainerFormatPng,
    ]
    .contains(&container)
    {
        Some("/xmp")
    } else {
        None
    }
}

/// Yang membuat gambar dengan arah itu menjadi tegak.
fn transform(orientation: u16) -> WICBitmapTransformOptions {
    let flipped = |turn: WICBitmapTransformOptions| {
        WICBitmapTransformOptions(turn.0 | WICBitmapTransformFlipHorizontal.0)
    };
    match orientation {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => flipped(WICBitmapTransformRotate270),
        6 => WICBitmapTransformRotate90,
        7 => flipped(WICBitmapTransformRotate90),
        8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

fn pixel_format(factory: &IWICImagingFactory, format: &GUID) -> Result<IWICPixelFormatInfo2> {
    // SAFETY: tanpa syarat.
    unsafe { factory.CreateComponentInfo(format)?.cast() }
}

/// Bagian yang tembus pandang menjadi putih.
fn opaque(source: IWICBitmapSource) -> Result<IWICBitmapSource> {
    let factory = factory()?;
    // SAFETY: ukuran gambarnya sesuai dengan jumlah pikselnya.
    unsafe {
        let info = pixel_format(&factory, &source.GetPixelFormat()?)?;
        if !info.SupportsTransparency()?.as_bool() {
            return Ok(source);
        }
        let (pixels, width, height) = copy(&source)?;
        let pixels = pixels.as_chunks::<4>().0.iter();
        let pixels: Vec<_> = pixels
            .flat_map(|&[blue, green, red, alpha]| {
                [blue, green, red].map(|color| color.saturating_add(255 - alpha))
            })
            .collect();
        let format = &GUID_WICPixelFormat24bppBGR;
        let bitmap = factory.CreateBitmapFromMemory(width, height, format, width * 3, &pixels)?;
        bitmap.cast()
    }
}

/// Piksel merah, hijau, dan biru.
fn rgb(source: &IWICBitmapSource) -> Result<Vec<u8>> {
    let (pixels, ..) = copy(source)?;
    let pixels = pixels.as_chunks::<4>().0.iter();
    Ok(pixels
        .flat_map(|&[blue, green, red, _]| [red, green, blue])
        .collect())
}

/// Menulis gambarnya ke `stream`. `describe` menambahkan yang lain sebelum pikselnya ditulis.
fn encode(
    source: &IWICBitmapSource,
    stream: &IStream,
    conversion: Conversion,
    dpi: f64,
    describe: impl FnOnce(&IWICBitmapFrameEncode),
) -> Result<()> {
    let (width, height) = size(source)?;
    // SAFETY: semua objeknya dipakai sesuai urutan di dokumentasinya.
    unsafe {
        let encoder = factory()?.CreateEncoder(&container(conversion.format), ptr::null())?;
        encoder.Initialize(stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or(E_INVALIDARG)?;
        if let Some(options) = options.as_ref().filter(|_| conversion.format.is_lossy()) {
            set_quality(options, conversion.quality as f32)?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(width, height)?;
        frame.SetResolution(dpi, dpi)?;
        let mut format = source.GetPixelFormat()?;
        frame.SetPixelFormat(&mut format)?;
        describe(&frame);
        // Formatnya bisa tidak mengenal susunan warna gambar ini, lalu memilih yang paling dekat.
        let source = WICConvertBitmapSource(&format, source)?;
        frame.WriteSource(&source, ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

fn set_quality(options: &IPropertyBag2, quality: f32) -> Result<()> {
    let mut name: Vec<_> = "ImageQuality".encode_utf16().chain([0]).collect();
    let option = PROPBAG2 {
        pstrName: PWSTR(name.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: nama dan nilainya hidup selama fungsinya berjalan, dan hanya ada satu.
    unsafe { options.Write(1, &option, &VARIANT::from(quality)) }
}

/// Tempat menulis file yang hanya ada di memori.
fn memory() -> Result<IStream> {
    // SAFETY: memorinya dilepas bersama stream-nya.
    unsafe { CreateStreamOnHGlobal(Default::default(), true) }
}

fn content(stream: &IStream) -> Result<Vec<u8>> {
    let mut about = STATSTG::default();
    // SAFETY: panjang `data` ikut dikirim ke fungsi yang mengisinya.
    unsafe {
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut data = vec![0; about.cbSize as usize];
        let mut read = 0;
        let length = data.len() as u32;
        stream
            .Read(data.as_mut_ptr().cast(), length, Some(&mut read))
            .ok()?;
        data.truncate(read as usize);
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::music::artwork;
    use tempfile::TempDir;
    use windows::Data::Pdf::PdfDocument;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::CoTaskMemAlloc;
    use windows::Win32::System::Variant::{VARENUM, VT_LPSTR, VT_LPWSTR};
    use windows::core::{PSTR, w};

    const RED: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];
    const CAMERA: &str = "System.Photo.CameraModel";
    const TAKEN: &str = "System.Photo.DateTaken";

    const AS_IT_IS: Conversion = Conversion {
        format: Format::Png,
        quality: 0.9,
        max_size: None,
        keep_metadata: true,
    };

    /// Menulis gambar untuk tes, dengan keterangan dari `describe`.
    fn save(
        path: &Path,
        format: Format,
        pixels: &[[u8; 4]],
        width: usize,
        describe: impl FnOnce(&IWICMetadataQueryWriter),
    ) {
        // SAFETY: ukuran gambarnya sesuai dengan jumlah pikselnya.
        unsafe {
            let (factory, height) = (factory().unwrap(), pixels.len() / width);
            let (width, height) = (width as u32, height as u32);
            let bitmap = factory.CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppBGRA,
                width * 4,
                pixels.as_flattened(),
            );
            let stream = factory.CreateStream().unwrap();
            let name = HSTRING::from(path);
            stream
                .InitializeFromFilename(&name, GENERIC_WRITE.0)
                .unwrap();
            let conversion = Conversion { format, ..AS_IT_IS };
            let describe = |frame: &IWICBitmapFrameEncode| {
                // BMP tidak punya metadata.
                if let Ok(writer) = frame.GetMetadataQueryWriter() {
                    describe(&writer);
                }
            };
            let (source, stream) = (bitmap.unwrap().cast().unwrap(), stream.cast().unwrap());
            encode(&source, &stream, conversion, 96.0, describe).unwrap();
        }
    }

    /// Foto 60x40 dari kamera yang diputar, jadi tampil sebagai 40x60. Sisi kirinya yang tersimpan
    /// berwarna merah, yang menjadi sisi atas.
    fn photo() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("今天.jpg");
        let pixels: Vec<_> = (0..60 * 40)
            .map(|index| if index % 60 < 30 { RED } else { BLUE })
            .collect();
        save(&path, Format::Jpeg, &pixels, 60, |writer| {
            // SAFETY: semua nilainya sesuai dengan jenisnya.
            unsafe {
                let set = |name, value: PROPVARIANT| writer.SetMetadataByName(name, &value);
                set(w!("System.Photo.Orientation"), 6u16.into()).unwrap();
                set(w!("/app1/ifd/{ushort=272}"), text("Kamera Tes")).unwrap();
                let taken = text("2027:01:02 03:04:05");
                set(w!("/app1/ifd/exif/{ushort=36867}"), taken).unwrap();
                set(w!("/app1/ifd/exif/{ushort=40962}"), 60u32.into()).unwrap();
                set(w!("/app1/ifd/gps/{ushort=1}"), text("S")).unwrap();
                set(w!("/xmp/xmp:Rating"), wide("5")).unwrap();
                set(w!("/xmp/tiff:Orientation"), wide("6")).unwrap();
            }
        });
        (dir, path)
    }

    /// Teks ASCII, yang dipakai EXIF.
    fn text(text: &str) -> PROPVARIANT {
        let bytes: Vec<u8> = text.bytes().chain([0]).collect();
        pointer(VT_LPSTR, &bytes)
    }

    /// Teks UTF-16, yang dipakai XMP.
    fn wide(text: &str) -> PROPVARIANT {
        let units = text.encode_utf16().chain([0]);
        let bytes: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
        pointer(VT_LPWSTR, &bytes)
    }

    fn pointer(kind: VARENUM, bytes: &[u8]) -> PROPVARIANT {
        let mut value = PROPVARIANT::default();
        // SAFETY: memorinya sebesar yang disalin, dan dilepas bersama nilainya.
        unsafe {
            let copy = CoTaskMemAlloc(bytes.len()).cast::<u8>();
            copy.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            (*value.Anonymous.Anonymous).vt = kind;
            (*value.Anonymous.Anonymous).Anonymous.pszVal = PSTR(copy);
        }
        value
    }

    /// Piksel gambar di file itu, tanpa diputar, beserta lebarnya.
    fn pixels(path: &Path) -> (Vec<[u8; 4]>, usize) {
        let photo = Photo::open(path).unwrap();
        let (pixels, width, _) = copy(&photo.frame.cast().unwrap()).unwrap();
        (pixels.as_chunks().0.to_vec(), width as usize)
    }

    fn is_near(color: [u8; 4], expected: [u8; 4]) -> bool {
        color.iter().zip(expected).all(|(a, b)| a.abs_diff(b) < 30)
    }

    #[test]
    fn knows_images_by_extension() {
        init_mta().unwrap();
        for name in ["a.PNG", "a.jpg", "b.a.jpeg", "a.gif", "a.webp"] {
            assert!(is_image(Path::new(name)), "{name}");
        }
        for name in ["a.txt", "a", "png", "a.pdf", "a."] {
            assert!(!is_image(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn pictures_from_a_turned_camera_become_upright() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        // Tampil sebagai dua kolom dan tiga baris: M H / B M / H B.
        let shown = [RED, GREEN, BLUE, RED, GREEN, BLUE];
        let (width, height) = (2, 3);
        for orientation in 1..=8u16 {
            // Letak setiap piksel yang tampil di gambar yang tersimpan, menurut EXIF.
            let stored_at = |x: usize, y: usize| {
                let (right, bottom) = (width - 1 - x, height - 1 - y);
                match orientation {
                    1 => (x, y),
                    2 => (right, y),
                    3 => (right, bottom),
                    4 => (x, bottom),
                    5 => (y, x),
                    6 => (y, right),
                    7 => (bottom, right),
                    _ => (bottom, x),
                }
            };
            let stored_width = if orientation > 4 { height } else { width };
            let mut stored = vec![RED; 6];
            for (index, color) in shown.into_iter().enumerate() {
                let (x, y) = stored_at(index % width, index / width);
                stored[y * stored_width + x] = color;
            }
            let path = dir.path().join(format!("arah {orientation}.tiff"));
            save(&path, Format::Tiff, &stored, stored_width, |writer| {
                // SAFETY: nilainya sesuai dengan jenisnya.
                unsafe {
                    let name = HSTRING::from(ORIENTATION);
                    writer
                        .SetMetadataByName(&name, &orientation.into())
                        .unwrap();
                }
            });
            let output = convert(&path, AS_IT_IS).unwrap();
            assert_eq!(pixels(&output), (shown.into(), width), "arah {orientation}");
        }
    }

    #[test]
    fn converts_to_every_format() {
        init_mta().unwrap();
        let (_dir, path) = photo();
        let formats = Format::ALL.into_iter();
        for format in formats.filter(|format| *format != Format::Heic || makes_heic()) {
            for keep_metadata in [true, false] {
                let conversion = Conversion {
                    format,
                    quality: 0.85,
                    max_size: Some(30.0),
                    keep_metadata,
                };
                let output = convert(&path, conversion).unwrap();
                assert_eq!(output.extension().unwrap(), format.extension());
                let (pixels, width) = pixels(&output);
                let case = format!("{format:?} {keep_metadata}");
                assert_eq!((width, pixels.len()), (20, 600), "{case}");
                let (top, bottom) = (pixels[5 * 20 + 10], pixels[25 * 20 + 10]);
                assert!(is_near(top, RED) && is_near(bottom, BLUE), "{case}");
                let photo = Photo::open(&output).unwrap();
                assert_eq!(photo.orientation, UPRIGHT, "{case}");
                let read = |name: &str| {
                    let value = photo.metadata(&HSTRING::from(name));
                    value.map(|value| value.to_string())
                };
                let keeps = keep_metadata && format != Format::Bmp;
                let kept = |value: &str| keeps.then(|| value.to_string());
                assert_eq!(read(CAMERA), kept("Kamera Tes"), "{case}");
                assert_eq!(read(TAKEN).is_some(), keeps, "{case}");
                if let Some(place) = exif(container(format)) {
                    let width = format!("{place}/exif/{{ushort=40962}}");
                    assert_eq!(read(&width), kept("20"), "{case}");
                    let south = format!("{place}/gps/{{ushort=1}}");
                    assert_eq!(read(&south), kept("S"), "{case}");
                }
                // Codec HEIC menyimpan XMP tanpa bisa membacanya lagi.
                if let Some(place) = xmp(container(format)).filter(|_| format != Format::Heic) {
                    assert_eq!(read(&format!("{place}/xmp:Rating")), kept("5"), "{case}");
                    let orientation = read(&format!("{place}/tiff:Orientation"));
                    assert!(orientation.is_none_or(|value| value == "1"), "{case}");
                }
            }
        }
        assert_eq!(pixels(&path).1, 60, "aslinya tidak berubah");
    }

    #[test]
    fn small_pictures_are_not_enlarged() {
        init_mta().unwrap();
        let (_dir, path) = photo();
        let conversion = Conversion {
            format: Format::Jpeg,
            max_size: Some(1280.0),
            ..AS_IT_IS
        };
        let output = convert(&path, conversion).unwrap();
        assert_ne!(output, path, "aslinya tidak tertimpa");
        assert_eq!(pixels(&output).1, 40);
    }

    #[test]
    fn transparent_parts_become_white() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        let glass = [0, 0, 255, 128];
        let colors = [RED, [0, 0, 0, 0], glass, BLUE];
        save(
            &path,
            Format::Png,
            &colors.map(|color| [color; 64]).concat(),
            64,
            |_| {},
        );
        let output = |format| {
            let conversion = Conversion { format, ..AS_IT_IS };
            let (pixels, width) = pixels(&convert(&path, conversion).unwrap());
            assert_eq!(width, 64);
            [0, 1, 2, 3].map(|row| pixels[row * 64 + 32])
        };
        let flat = [RED, [255; 4], [127, 127, 255, 255], BLUE];
        assert_eq!(output(Format::Bmp), flat);
        // PNG dan TIFF menyimpan yang tembus pandang. Pikselnya dibaca dengan alfa sudah dikalikan.
        for format in [Format::Png, Format::Tiff] {
            assert_eq!(
                output(format),
                [RED, [0; 4], [0, 0, 128, 128], BLUE],
                "{format:?}"
            );
        }
    }

    #[test]
    fn colors_keep_their_profile() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        // SAFETY: profilnya diisi sebelum dipakai.
        unsafe {
            let factory = factory().unwrap();
            let format = &GUID_WICPixelFormat24bppBGR;
            let pixels = [[0, 0, 255u8]; 32 * 32];
            let bitmap =
                factory.CreateBitmapFromMemory(32, 32, format, 32 * 3, pixels.as_flattened());
            let stream = factory.CreateStream().unwrap();
            stream
                .InitializeFromFilename(&HSTRING::from(&*path), GENERIC_WRITE.0)
                .unwrap();
            let conversion = Conversion {
                format: Format::Jpeg,
                ..AS_IT_IS
            };
            let (source, stream) = (bitmap.unwrap().cast().unwrap(), stream.cast().unwrap());
            encode(&source, &stream, conversion, 96.0, |frame| {
                let profile = factory.CreateColorContext().unwrap();
                let name =
                    w!(r"C:\Windows\System32\spool\drivers\color\sRGB Color Space Profile.icm");
                profile.InitializeFromFilename(name).unwrap();
                frame.SetColorContexts(&[Some(profile)]).unwrap();
            })
            .unwrap();
        }
        let has_profile = |path: &Path| {
            // Codec HEIC gagal bila profilnya tidak ada.
            let colors = Photo::open(path).unwrap().colors().unwrap_or_default();
            // SAFETY: tanpa syarat.
            let kinds = colors
                .iter()
                .flatten()
                .map(|color| unsafe { color.GetType() });
            kinds.flatten().any(|kind| kind == WICColorContextProfile)
        };
        assert!(has_profile(&path));
        for format in Format::ALL {
            if format == Format::Heic && !makes_heic() {
                continue;
            }
            let conversion = Conversion {
                format,
                keep_metadata: false,
                ..AS_IT_IS
            };
            let output = convert(&path, conversion).unwrap();
            let keeps = !matches!(format, Format::Heic | Format::Bmp);
            assert_eq!(has_profile(&output), keeps, "{format:?}");
            assert!(is_near(pixels(&output).0[32 * 16 + 16], RED), "{format:?}");
        }
    }

    /// Membuka PDF itu dengan pembaca milik Windows.
    fn pdf(path: &Path) -> PdfDocument {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path)).unwrap();
        let document = PdfDocument::LoadFromFileAsync(&file.join().unwrap()).unwrap();
        document.join().unwrap()
    }

    /// Lebar dan tinggi setiap halaman dalam piksel. Dibulatkan, karena PNG menyimpan piksel per
    /// meter.
    fn page_sizes(path: &Path) -> Vec<[f32; 2]> {
        let document = pdf(path);
        let pages = (0..document.PageCount().unwrap()).map(|index| {
            let size = document.GetPage(index).unwrap().Size().unwrap();
            [size.Width, size.Height].map(f32::round)
        });
        pages.collect()
    }

    /// Foto merah dan biru, lalu gambar 80x50 yang hijau dan merah.
    fn two_pictures() -> (TempDir, [PathBuf; 2]) {
        let (dir, photo) = photo();
        let drawing = dir.path().join("b.png");
        let colors: Vec<_> = (0..80 * 50)
            .map(|index| if index < 80 * 25 { GREEN } else { RED })
            .collect();
        save(&drawing, Format::Png, &colors, 80, |_| {});
        (dir, [photo, drawing])
    }

    #[test]
    fn a_pdf_has_one_page_per_image() {
        init_mta().unwrap();
        let (dir, [photo, drawing]) = two_pictures();
        let broken = dir.path().join("rusak.png");
        fs::write(&broken, "bukan gambar").unwrap();

        let one = create_pdf(std::slice::from_ref(&photo)).unwrap();
        assert_eq!(one, dir.path().join("今天.pdf"));
        assert_eq!(page_sizes(&one), [[40.0, 60.0]]);
        let several = create_pdf(&[photo, broken.clone(), drawing]).unwrap();
        assert_eq!(several, dir.path().join("Images.pdf"));
        assert_eq!(page_sizes(&several), [[40.0, 60.0], [80.0, 50.0]]);

        assert!(create_pdf(std::slice::from_ref(&broken)).is_err());
        assert!(!dir.path().join("rusak.pdf").exists());
        assert!(convert(&broken, AS_IT_IS).is_err());
        assert!(!dir.path().join("rusak 2.png").exists());
    }

    /// Jalankan sendirian: pembaca PDF milik Windows membuat prosesnya gagal ditutup bila tes lain
    /// juga menggambar.
    /// `cargo test -p notch-tail-windows pages_show_their_image -- --ignored`
    #[test]
    #[ignore = "harus dijalankan sendirian"]
    fn pages_show_their_image() {
        init_mta().unwrap();
        let (_dir, pictures) = two_pictures();
        let document = pdf(&create_pdf(&pictures).unwrap());
        for (index, expected) in [[RED, BLUE], [GREEN, RED]].into_iter().enumerate() {
            let page = document.GetPage(index as u32).unwrap();
            let stream = InMemoryRandomAccessStream::new().unwrap();
            page.RenderToStreamAsync(&stream).unwrap().join().unwrap();
            let length = stream.Size().unwrap() as u32;
            let input = stream.GetInputStreamAt(0).unwrap();
            let reader = DataReader::CreateDataReader(&input).unwrap();
            reader.LoadAsync(length).unwrap().join().unwrap();
            let mut data = vec![0; length as usize];
            reader.ReadBytes(&mut data).unwrap();
            let picture = artwork::decode(&data).unwrap();
            let pixels = picture.pixels.as_chunks::<4>().0;
            let (width, height) = (picture.width as usize, picture.height as usize);
            for (row, expected) in [height / 6, height * 5 / 6].into_iter().zip(expected) {
                let color = pixels[row * width + width / 2];
                assert!(is_near(color, expected), "{color:?} {expected:?}");
            }
        }
    }

    /// Foto sungguhan dari kamera jauh lebih besar daripada yang dipakai tes lain.
    #[test]
    #[ignore = "lama"]
    fn save_large_photo() {
        init_mta().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("besar.jpg");
        let (width, height) = (6000, 4000);
        let pixels: Vec<_> = (0..width * height)
            .map(|index| [(index % 251) as u8, (index / width % 253) as u8, 90, 255])
            .collect();
        save(&path, Format::Jpeg, &pixels, width, |writer| {
            // SAFETY: nilainya sesuai dengan jenisnya.
            unsafe {
                let name = HSTRING::from(ORIENTATION);
                writer.SetMetadataByName(&name, &6u16.into()).unwrap();
            }
        });
        for format in Format::ALL {
            let started = std::time::Instant::now();
            let conversion = Conversion { format, ..AS_IT_IS };
            let size = convert(&path, conversion).and_then(|path| Ok(fs::metadata(path)?.len()));
            println!("{format:?}: {size:?} byte, {:?}", started.elapsed());
        }
        let started = std::time::Instant::now();
        let size = fs::metadata(create_pdf(&[path]).unwrap()).unwrap().len();
        println!("PDF: {size} byte, {:?}", started.elapsed());
    }
}
