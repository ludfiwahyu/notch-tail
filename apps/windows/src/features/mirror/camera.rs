//! Membaca gambar kamera lewat Media Foundation.
//!
//! Windows edisi N tidak punya Media Foundation. Karena itu DLL-nya baru dimuat saat dipakai (lihat
//! `build.rs`), setelah `is_available` memastikan semuanya ada.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::{ptr, slice, thread};

use notch_tail_core::features::mirror::{self, Failure};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{Interface, PCWSTR, Result, init_mta, w};

const LIBRARIES: [PCWSTR; 3] = [w!("mfplat.dll"), w!("mf.dll"), w!("mfreadwrite.dll")];
const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// Sisi pendek gambar yang cukup untuk cermin di layar dengan skala 300%.
const ENOUGH: u32 = 400;
/// Gambar per detik yang terlihat mulus.
const SMOOTH: f64 = 24.0;

/// Gambar persegi, yang sudah dibalik seperti di cermin.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Biru, hijau, merah, dan alfa.
    pub pixels: Vec<u8>,
    pub side: u32,
}

/// Dipakai bersama thread yang membaca kameranya.
#[derive(Default)]
struct Shared {
    /// Cerminnya sudah tidak memakai kameranya.
    unwanted: AtomicBool,
    /// Kameranya berhenti mengirim gambar.
    ended: AtomicBool,
    /// Gambar terbaru yang belum diambil.
    frame: Mutex<Option<Frame>>,
}

pub struct Camera(Arc<Shared>);

impl Camera {
    pub fn has_news(&self) -> bool {
        self.0.frame.lock().unwrap().is_some()
    }

    /// Gambar terbaru, bila ada yang belum diambil.
    pub fn take(&self) -> Option<Frame> {
        self.0.frame.lock().unwrap().take()
    }

    /// Kamera palsu yang hanya mengirim satu gambar.
    #[cfg(test)]
    fn showing(frame: Frame) -> Self {
        let camera = Self(Arc::default());
        *camera.0.frame.lock().unwrap() = Some(frame);
        camera
    }

    /// Menyalakan kamera yang dibuka `find`, dan menunggu gambar pertamanya.
    fn start(find: impl FnOnce() -> Result<IMFMediaSource> + Send + 'static) -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let camera = Self(shared.clone());
        let (sender, started) = mpsc::channel();
        thread::spawn(move || {
            let result = capture(&shared, find, &sender);
            shared.ended.store(true, Ordering::Relaxed);
            if let Err(error) = result {
                eprintln!("kamera berhenti: {error}");
                // Tidak ada yang menunggu lagi bila gambar pertamanya sudah terkirim.
                let _ = sender.send(Err(error));
            }
        });
        started.recv().unwrap_or_else(|_| Err(E_FAIL.into()))?;
        Ok(camera)
    }
}

impl Drop for Camera {
    /// Kameranya dimatikan begitu gambar yang sedang dibaca selesai.
    fn drop(&mut self) {
        self.0.unwanted.store(true, Ordering::Relaxed);
    }
}

impl mirror::Camera for Camera {
    fn open() -> std::result::Result<Self, Failure> {
        #[cfg(test)]
        if let Some(answer) = tests::PRETEND.lock().unwrap().clone() {
            return answer.map(Self::showing);
        }
        if !is_available() {
            return Err(Failure::Missing);
        }
        Self::start(first_camera).map_err(|error| {
            if error.code() == E_ACCESSDENIED {
                Failure::Denied
            } else {
                Failure::Missing
            }
        })
    }

    fn is_running(&self) -> bool {
        !self.0.ended.load(Ordering::Relaxed)
    }
}

/// Semua DLL Media Foundation terpasang.
fn is_available() -> bool {
    LIBRARIES.into_iter().all(|name| {
        // SAFETY: DLL milik Windows, yang tetap dimuat selama aplikasi berjalan.
        unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok()
    })
}

/// Media Foundation, yang harus ditutup sebanyak dibuka.
struct Platform;

impl Platform {
    fn start() -> Result<Self> {
        // SAFETY: ditutup lagi di `drop`.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
        Ok(Self)
    }
}

impl Drop for Platform {
    fn drop(&mut self) {
        // SAFETY: semua objeknya sudah dilepas.
        let _ = unsafe { MFShutdown() };
    }
}

/// Kamera yang menyala. Tanpa `Shutdown`, lampunya bisa tetap menyala.
struct Source(IMFMediaSource);

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: tidak ada yang membacanya lagi.
        let _ = unsafe { self.0.Shutdown() };
    }
}

/// Mengirim gambar sampai cerminnya ditutup atau kameranya dicabut.
fn capture(
    shared: &Shared,
    find: impl FnOnce() -> Result<IMFMediaSource>,
    started: &Sender<Result<()>>,
) -> Result<()> {
    init_mta()?;
    let _platform = Platform::start()?;
    let source = Source(find()?);
    let mut reader = Reader::new(&source.0)?;
    while !shared.unwanted.load(Ordering::Relaxed) {
        let Some(frame) = reader.read()? else {
            continue;
        };
        *shared.frame.lock().unwrap() = Some(frame);
        // Hanya gambar pertama yang ditunggu.
        let _ = started.send(Ok(()));
    }
    Ok(())
}

fn attributes() -> Result<IMFAttributes> {
    let mut attributes = None;
    // SAFETY: `attributes` hidup selama ditulis.
    unsafe { MFCreateAttributes(&mut attributes, 1)? };
    attributes.ok_or_else(|| E_FAIL.into())
}

/// Kamera pertama menurut Windows.
fn first_camera() -> Result<IMFMediaSource> {
    let wanted = attributes()?;
    let (mut found, mut count) = (ptr::null_mut(), 0);
    // SAFETY: Windows menulis sebuah larik berisi `count` kamera, yang dilepas di sini.
    let camera = unsafe {
        wanted.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        MFEnumDeviceSources(&wanted, &mut found, &mut count)?;
        if found.is_null() {
            return Err(MF_E_NO_CAPTURE_DEVICES_AVAILABLE.into());
        }
        let cameras = slice::from_raw_parts_mut(found, count as usize);
        let first = cameras.iter_mut().map(Option::take).next().flatten();
        cameras.iter_mut().for_each(|camera| drop(camera.take()));
        CoTaskMemFree(Some(found.cast()));
        first
    };
    let camera = camera.ok_or(MF_E_NO_CAPTURE_DEVICES_AVAILABLE)?;
    // SAFETY: tanpa syarat.
    unsafe { camera.ActivateObject() }
}

/// Mengubah gambar dari kamera menjadi `Frame`.
struct Reader {
    reader: IMFSourceReader,
    size: (usize, usize),
    /// Jarak dari satu baris ke baris di bawahnya, untuk gambar yang tidak menyebutkannya sendiri.
    stride: isize,
}

impl Reader {
    fn new(source: &IMFMediaSource) -> Result<Self> {
        let options = attributes()?;
        // SAFETY: semua objeknya hidup selama dipakai.
        let reader = unsafe {
            // Mengubah warna dari format apa pun.
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(source, &options)?;
            let mut kinds = Vec::new();
            while let Ok(kind) = reader.GetNativeMediaType(STREAM, kinds.len() as u32) {
                kinds.push(kind);
            }
            let formats: Vec<_> = kinds.iter().map(Format::of).collect();
            if let Some(best) = best(&formats) {
                reader.SetCurrentMediaType(STREAM, None, &kinds[best])?;
            }
            let wanted = MFCreateMediaType()?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(STREAM, None, &wanted)?;
            reader
        };
        let mut reader = Self {
            reader,
            size: (0, 0),
            stride: 0,
        };
        reader.measure()?;
        Ok(reader)
    }

    /// Membaca ukuran gambarnya.
    fn measure(&mut self) -> Result<()> {
        // SAFETY: tanpa syarat.
        unsafe {
            let kind = self.reader.GetCurrentMediaType(STREAM)?;
            let (width, height) = pair(kind.GetUINT64(&MF_MT_FRAME_SIZE)?);
            self.size = (width as usize, height as usize);
            // Nilainya negatif bila baris terbawahnya disimpan lebih dulu.
            let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE);
            self.stride = stride.map_or(width as isize * 4, |stride| stride as i32 as isize);
        }
        Ok(())
    }

    /// Menunggu gambar berikutnya. `None` bila kameranya belum punya gambar.
    fn read(&mut self) -> Result<Option<Frame>> {
        let (mut flags, mut sample) = (0, None);
        // SAFETY: `flags` dan `sample` hidup selama ditulis.
        unsafe {
            self.reader
                .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        }
        let has = |flag: MF_SOURCE_READER_FLAG| flags & flag.0 as u32 != 0;
        if has(MF_SOURCE_READERF_ERROR) || has(MF_SOURCE_READERF_ENDOFSTREAM) {
            return Err(MF_E_END_OF_STREAM.into());
        }
        if has(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED) {
            self.measure()?;
        }
        let Some(sample) = sample else {
            return Ok(None);
        };
        // SAFETY: tanpa syarat.
        let buffer = unsafe { sample.ConvertToContiguousBuffer()? };
        self.copy(&buffer).map(Some)
    }

    fn copy(&self, buffer: &IMFMediaBuffer) -> Result<Frame> {
        let (width, height) = self.size;
        let mut first = ptr::null_mut();
        // SAFETY: isinya hanya dibaca di antara `Lock` dan `Unlock`, dan letak setiap barisnya
        // menurut Media Foundation sendiri.
        unsafe {
            if let Ok(buffer) = buffer.cast::<IMF2DBuffer>() {
                let mut pitch = 0;
                buffer.Lock2D(&mut first, &mut pitch)?;
                let frame = reflect(width, height, |line| {
                    let start = first.offset(line as isize * pitch as isize);
                    slice::from_raw_parts(start, width * 4)
                });
                buffer.Unlock2D()?;
                return Ok(frame);
            }
            let mut length = 0;
            buffer.Lock(&mut first, None, Some(&mut length))?;
            let gap = self.stride.unsigned_abs();
            let complete = height > 0 && length as usize >= gap * (height - 1) + width * 4;
            let frame = complete.then(|| {
                reflect(width, height, |line| {
                    let line = if self.stride < 0 {
                        height - 1 - line
                    } else {
                        line
                    };
                    slice::from_raw_parts(first.add(line * gap), width * 4)
                })
            });
            buffer.Unlock()?;
            frame.ok_or_else(|| E_FAIL.into())
        }
    }
}

/// Persegi di tengah gambar kamera, dibalik kiri kanan. `line` memberi satu baris, dihitung dari
/// atas.
fn reflect<'a>(width: usize, height: usize, line: impl Fn(usize) -> &'a [u8]) -> Frame {
    let side = width.min(height);
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    let mut pixels = Vec::with_capacity(side * side * 4);
    for y in top..top + side {
        let line = &line(y)[left * 4..(left + side) * 4];
        for [blue, green, red, _] in line.as_chunks().0.iter().rev() {
            pixels.extend([*blue, *green, *red, 255]);
        }
    }
    Frame {
        pixels,
        side: side as u32,
    }
}

/// Ukuran gambar dan kecepatan yang ditawarkan kamera.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Format {
    width: u32,
    height: u32,
    per_second: f64,
}

impl Format {
    fn of(kind: &IMFMediaType) -> Self {
        // SAFETY: tanpa syarat.
        let (size, rate) = unsafe {
            (
                kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or_default(),
                kind.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or_default(),
            )
        };
        let ((width, height), (frames, seconds)) = (pair(size), pair(rate));
        Self {
            width,
            height,
            per_second: f64::from(frames) / f64::from(seconds.max(1)),
        }
    }
}

/// Dua angka yang disimpan Media Foundation dalam satu nilai.
fn pair(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

/// Format paling kecil yang masih tajam dan mulus. Cerminnya kecil, jadi gambar yang lebih besar
/// hanya membebani komputer.
fn best(formats: &[Format]) -> Option<usize> {
    let rank = |format: &Format| {
        let side = format.width.min(format.height);
        let area = u64::from(format.width) * u64::from(format.height);
        // Di antara yang terlalu kecil, yang terbesar paling tajam.
        let size = if side < ENOUGH { u64::MAX - area } else { area };
        (format.per_second < SMOOTH, side < ENOUGH, size)
    };
    let usable = formats.iter().enumerate();
    let usable = usable.filter(|(_, format)| format.width > 0 && format.height > 0);
    usable
        .min_by_key(|(_, format)| rank(format))
        .map(|(index, _)| index)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::env;
    use std::ffi::CStr;
    use std::time::{Duration, Instant};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::core::HSTRING;

    /// Jawaban kamera palsu, untuk tes yang tidak boleh menyalakan kamera sungguhan.
    pub static PRETEND: Mutex<Option<std::result::Result<Frame, Failure>>> = Mutex::new(None);

    const BLUE: [u8; 4] = [255, 0, 0, 0];
    const RED: [u8; 4] = [0, 0, 255, 0];

    #[test]
    fn a_frame_is_cropped_to_a_square_and_mirrored() {
        // Lebar 4 dan tinggi 2. Kolom paling pinggir terpotong.
        let pixel = |value: u8| [value, value, value, 0];
        let lines = [[1, 2, 3, 4], [5, 6, 7, 8]].map(|line| line.map(pixel));
        let frame = reflect(4, 2, |y| lines[y].as_flattened());
        assert_eq!(frame.side, 2);
        let shown: Vec<_> = frame.pixels.chunks(4).map(|p| (p[0], p[3])).collect();
        assert_eq!(shown, [(3, 255), (2, 255), (7, 255), (6, 255)]);

        let tall = reflect(2, 4, |y| lines[y / 2][..2].as_flattened());
        assert_eq!(tall.side, 2);
        assert_eq!(tall.pixels[0], 2);
    }

    #[test]
    fn the_smallest_sharp_and_smooth_format_is_chosen() {
        let format = |width, height, per_second| Format {
            width,
            height,
            per_second,
        };
        let all = [
            format(1920, 1080, 30.0),
            format(640, 480, 30.0),
            format(320, 240, 30.0),
            format(640, 480, 10.0),
            format(0, 0, 30.0),
        ];
        assert_eq!(best(&all), Some(1));
        // Tanpa yang mulus, yang tajam lebih baik daripada yang buram.
        let slow = [format(320, 240, 5.0), format(1280, 720, 10.0)];
        assert_eq!(best(&slow), Some(1));
        let small = [format(160, 120, 30.0), format(320, 240, 30.0)];
        assert_eq!(best(&small), Some(1));
        assert_eq!(best(&[]), None);
    }

    /// Menulis video yang kiri biru dan kanannya merah. Gagal bila Windows tidak punya pembuat
    /// videonya.
    fn record(path: &HSTRING, (width, height): (u32, u32)) -> Result<()> {
        let both = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
        let kind = |format| -> Result<IMFMediaType> {
            // SAFETY: tanpa syarat.
            unsafe {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, format)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, both(width, height))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, both(30, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, both(1, 1))?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT32(&MF_MT_AVG_BITRATE, 2_000_000)?;
                // Baris pertamanya yang paling atas.
                kind.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
                Ok(kind)
            }
        };
        let line = |x| if x < width / 2 { BLUE } else { RED };
        let picture: Vec<_> = (0..width * height)
            .map(|index| line(index % width))
            .collect();
        let picture = picture.as_flattened();
        // SAFETY: `picture` disalin ke tempat yang panjangnya sama.
        unsafe {
            let writer = MFCreateSinkWriterFromURL(path, None, None)?;
            let stream = writer.AddStream(&kind(&MFVideoFormat_H264)?)?;
            writer.SetInputMediaType(stream, &kind(&MFVideoFormat_RGB32)?, None)?;
            writer.BeginWriting()?;
            for index in 0..30 {
                let buffer = MFCreateMemoryBuffer(picture.len() as u32)?;
                let mut target = ptr::null_mut();
                buffer.Lock(&mut target, None, None)?;
                target.copy_from_nonoverlapping(picture.as_ptr(), picture.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(picture.len() as u32)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(index * 333_333)?;
                sample.SetSampleDuration(333_333)?;
                writer.WriteSample(stream, &sample)?;
            }
            writer.Finalize()
        }
    }

    /// Video itu, yang dibaca seperti kamera.
    fn film(path: &HSTRING) -> Result<IMFMediaSource> {
        let (mut kind, mut source) = (MF_OBJECT_TYPE::default(), None);
        // SAFETY: `kind` dan `source` hidup selama ditulis.
        unsafe {
            MFCreateSourceResolver()?.CreateObjectFromURL(
                path,
                MF_RESOLUTION_MEDIASOURCE.0 as u32,
                None,
                &mut kind,
                &mut source,
            )?;
        }
        source.ok_or(E_FAIL)?.cast()
    }

    #[test]
    fn a_video_reaches_the_mirror_reversed() {
        if !is_available() {
            return;
        }
        init_mta().unwrap();
        let _platform = Platform::start().unwrap();
        let name = format!("notch-tail-kamera-{}.mp4", std::process::id());
        let file = env::temp_dir().join(name);
        let path = HSTRING::from(file.as_os_str());
        if let Err(error) = record(&path, (640, 480)) {
            eprintln!("dilewati, tidak ada pembuat video: {error}");
            return;
        }
        let camera = {
            let path = path.clone();
            Camera::start(move || film(&path)).unwrap()
        };
        let frame = camera.take().expect("gambar pertamanya sudah ada");
        assert_eq!(frame.side, 480);
        let at = |x: usize| &frame.pixels[(240 * 480 + x) * 4..][..4];
        let [blue, _, red, alpha] = at(40) else {
            unreachable!()
        };
        assert!(red > blue && *alpha == 255, "merahnya pindah ke kiri");
        let [blue, _, red, _] = at(440) else {
            unreachable!()
        };
        assert!(blue > red);

        // Videonya habis, seperti kamera yang dicabut.
        let deadline = Instant::now() + Duration::from_secs(10);
        while mirror::Camera::is_running(&camera) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        drop(camera);
        let _ = std::fs::remove_file(file);
    }

    /// Cek manual: kamera di komputer ini. Menyalakan kameranya sebentar.
    /// `cargo test -p notch-tail-windows show_camera -- --ignored --nocapture`
    #[test]
    #[ignore = "menyalakan kamera sungguhan"]
    fn show_camera() {
        let camera = <Camera as mirror::Camera>::open();
        let frame = camera.map(|camera| camera.take().map(|frame| frame.side));
        println!("{frame:?}");
    }

    /// Aplikasi yang langsung membutuhkan DLL ini tidak bisa dibuka di Windows edisi N.
    #[test]
    fn media_foundation_is_not_needed_to_start() {
        // SAFETY: semuanya dibaca dari exe ini sendiri, yang dimuat Windows menurut susunan PE32+.
        let needed = unsafe {
            let base = GetModuleHandleW(None).unwrap().0.cast::<u8>();
            let number = |at: usize| base.add(at).cast::<u32>().read_unaligned() as usize;
            let header = number(0x3c) + 24;
            let mut import = number(header + 120);
            let mut needed = Vec::new();
            while number(import + 12) != 0 {
                let name = CStr::from_ptr(base.add(number(import + 12)).cast());
                needed.push(name.to_string_lossy().to_lowercase());
                import += 20;
            }
            needed
        };
        assert!(needed.contains(&"kernel32.dll".to_string()), "{needed:?}");
        for library in LIBRARIES {
            // SAFETY: nama tetap di atas.
            let name = unsafe { library.to_string() }.unwrap();
            assert!(!needed.contains(&name), "{name}");
        }
    }
}
