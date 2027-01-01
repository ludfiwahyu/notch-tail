//! Menggambar bentuk, gambar, dan teks dengan Direct2D dan DirectWrite.
//!
//! Satuannya poin, sama seperti `notch::geometry`. Titik asalnya ditentukan pemilik jendelanya: di
//! tengah tepi atas untuk notch, dan di kiri atas untuk jendela pengaturan.

use std::mem::ManuallyDrop;

use notch_tail_core::notch::geometry::{Point, Rect, Segment, Size};
use notch_tail_core::settings::Color;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::core::{BOOL, HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::settings::{Typeface, Weight};

/// Font teks. Huruf Mandarin dan Jepang diambil dari font lain oleh DirectWrite.
const TEXT_FAMILY: &str = "Segoe UI";
/// Font ikon di Windows 11, lalu di Windows 10. Kode ikonnya sama.
const ICON_FAMILIES: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
/// Huruf yang ada di font Mandarin. Font Jepang dan Korea hanya punya bentuk tradisionalnya.
const HAN: [char; 2] = ['们', '这'];

/// Perbedaan terang yang membuat saklar, slider, dan tulisan terlihat di latarnya, menurut WCAG.
const VISIBLE: f64 = 4.0;
/// Banyaknya campuran yang dicoba untuk mencapainya.
const MIXES: u32 = 20;

/// Gamma dan kontras huruf. Lebih terang dari bawaan Windows, yang membuat goresan tipis di latar hitam
/// hampir hilang.
const GAMMA: f32 = 1.4;
const CONTRAST: f32 = 1.0;

/// Warna merah, hijau, biru, masing-masing 0 sampai 1, dan kepekatannya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub color: [f64; 3],
    pub alpha: f64,
}

pub const BLACK: Paint = Paint::gray(0.0, 1.0);
pub const WHITE: Paint = Paint::gray(1.0, 1.0);

impl Paint {
    pub const fn gray(white: f64, alpha: f64) -> Self {
        Self::new([white; 3], alpha)
    }

    pub const fn new(color: [f64; 3], alpha: f64) -> Self {
        Self { color, alpha }
    }

    pub fn faded(self, opacity: f64) -> Self {
        Self {
            alpha: self.alpha * opacity,
            ..self
        }
    }

    /// Warna yang sama, dicampur putih atau hitam seperlunya sampai terlihat di `background`.
    pub fn visible_on(self, background: Self) -> Self {
        let back = background.luminance();
        let contrast = |paint: Self| {
            let light = paint.luminance();
            (light.max(back) + 0.05) / (light.min(back) + 0.05)
        };
        // Di luminans ini kontrasnya sama terhadap putih dan hitam.
        let end = if back < 0.18 { 1.0 } else { 0.0 };
        let mixed = |step| {
            let part = f64::from(step) / f64::from(MIXES);
            let color = self.color.map(|value| value + (end - value) * part);
            Self { color, ..self }
        };
        let mut mixes = (0..MIXES).map(mixed);
        let found = mixes.find(|paint| contrast(*paint) >= VISIBLE);
        found.unwrap_or_else(|| mixed(MIXES))
    }

    /// Terangnya bagi mata: 0 untuk hitam, 1 untuk putih.
    fn luminance(self) -> f64 {
        let [red, green, blue] = self.color.map(|value| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn native(self) -> D2D1_COLOR_F {
        let [r, g, b] = self.color.map(|value| value as f32);
        let a = self.alpha as f32;
        D2D1_COLOR_F { r, g, b, a }
    }
}

impl From<Color> for Paint {
    fn from(Color(red, green, blue): Color) -> Self {
        Self::new(
            [red, green, blue].map(|value| f64::from(value) / 255.0),
            1.0,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Font {
    Regular(f64),
    Bold(f64),
    /// Isinya satu karakter dari font ikon.
    Icon(f64),
}

/// Font yang terpasang di komputer ini.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    /// Punya huruf Mandarin sendiri. Di font lain huruf itu diambil dari font bawaan Windows.
    pub han: bool,
}

/// Teks yang sudah disusun.
#[derive(Clone)]
pub struct Text {
    layout: IDWriteTextLayout,
    pub size: Size,
}

/// Menyusun teks. Tidak bergantung pada kartu grafis.
pub struct Writer {
    factory: IDWriteFactory,
    icons: HSTRING,
}

impl Writer {
    pub fn new() -> Result<Self> {
        // SAFETY: factory bersama ini boleh dipakai selama aplikasi berjalan.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let installed = |family: &&str| has_font(&factory, family).unwrap_or(false);
        let icons = ICON_FAMILIES.iter().find(|family| installed(family));
        let icons = HSTRING::from(*icons.unwrap_or(&ICON_FAMILIES[1]));
        Ok(Self { factory, icons })
    }

    /// Teks selebar isinya.
    pub fn line(&self, text: &str, font: Font) -> Result<Text> {
        self.compose(text, self.look(font), Limit::Nothing)
    }

    /// Teks yang dipotong dengan elipsis bila lebih lebar dari `width`.
    pub fn cut(&self, text: &str, font: Font, width: f64) -> Result<Text> {
        self.compose(text, self.look(font), Limit::Cut(width))
    }

    /// Teks yang dilipat bila lebih lebar dari `width`.
    pub fn wrapped(&self, text: &str, font: Font, width: f64) -> Result<Text> {
        self.compose(text, self.look(font), Limit::Wrap(width))
    }

    /// Satu baris dengan huruf pilihan pengguna.
    pub fn typed(&self, text: &str, typeface: &Typeface, size: f64) -> Result<Text> {
        self.compose(text, typed(typeface, size), Limit::Nothing)
    }

    /// Sama seperti `typed`, dan dipotong seperti `cut`.
    pub fn typed_cut(
        &self,
        text: &str,
        typeface: &Typeface,
        size: f64,
        width: f64,
    ) -> Result<Text> {
        self.compose(text, typed(typeface, size), Limit::Cut(width))
    }

    /// Semua font teks yang terpasang, menurut abjad.
    pub fn families(&self) -> Result<Vec<Family>> {
        let mut families = Vec::new();
        let mut fonts = None;
        // SAFETY: `fonts` hidup selama ditulis, dan setiap nomor lebih kecil dari jumlahnya.
        unsafe {
            self.factory.GetSystemFontCollection(&mut fonts, false)?;
            let Some(fonts) = fonts else {
                return Ok(families);
            };
            for index in 0..fonts.GetFontFamilyCount() {
                // Font yang rusak dilewati.
                let family = fonts
                    .GetFontFamily(index)
                    .and_then(|found| describe(&found));
                families.extend(family.ok().flatten());
            }
        }
        families.sort_by_key(|family| family.name.to_lowercase());
        families.dedup_by(|a, b| a.name == b.name);
        Ok(families)
    }

    fn look(&self, font: Font) -> Look {
        let (family, weight, size) = match font {
            Font::Regular(size) => (TEXT_FAMILY.into(), DWRITE_FONT_WEIGHT_NORMAL, size),
            Font::Bold(size) => (TEXT_FAMILY.into(), DWRITE_FONT_WEIGHT_SEMI_BOLD, size),
            Font::Icon(size) => (self.icons.clone(), DWRITE_FONT_WEIGHT_NORMAL, size),
        };
        Look {
            family,
            weight,
            size,
        }
    }

    fn compose(&self, text: &str, look: Look, limit: Limit) -> Result<Text> {
        let Look {
            family,
            weight,
            size,
        } = look;
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: semua objeknya milik factory ini, dan `metrics` hidup selama ditulis.
        let layout = unsafe {
            // Bahasanya menentukan bentuk huruf Han dari font pengganti.
            let format = self.factory.CreateTextFormat(
                &family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size as f32,
                locale(&text),
            )?;
            if !matches!(limit, Limit::Wrap(_)) {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            let width = match limit {
                Limit::Nothing => f32::MAX,
                Limit::Cut(width) | Limit::Wrap(width) => width.max(0.0) as f32,
            };
            let layout = self
                .factory
                .CreateTextLayout(&text, &format, width, f32::MAX)?;
            if matches!(limit, Limit::Cut(_)) {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                let sign = self.factory.CreateEllipsisTrimmingSign(&format)?;
                layout.SetTrimming(&trimming, &sign)?;
            }
            layout.GetMetrics(&mut metrics)?;
            layout
        };
        let size = Size::new(
            f64::from(metrics.widthIncludingTrailingWhitespace),
            f64::from(metrics.height),
        );
        Ok(Text { layout, size })
    }
}

/// Keluarga, tebal, dan ukuran huruf.
struct Look {
    family: HSTRING,
    weight: DWRITE_FONT_WEIGHT,
    size: f64,
}

/// Yang dilakukan pada teks yang terlalu lebar.
#[derive(Clone, Copy)]
enum Limit {
    Nothing,
    Cut(f64),
    Wrap(f64),
}

fn typed(typeface: &Typeface, size: f64) -> Look {
    Look {
        family: typeface.family.as_deref().unwrap_or(TEXT_FAMILY).into(),
        weight: match typeface.weight {
            Weight::Light => DWRITE_FONT_WEIGHT_LIGHT,
            Weight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            Weight::Bold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        },
        size,
    }
}

/// `None` untuk font simbol, yang tidak punya huruf.
fn describe(family: &IDWriteFontFamily) -> Result<Option<Family>> {
    // SAFETY: semua alamatnya hidup selama ditulis, dan `name` punya tempat untuk nol penutupnya.
    unsafe {
        let font = family.GetFirstMatchingFont(
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
        )?;
        let has = |letter: char| font.HasCharacter(u32::from(letter)).map(BOOL::as_bool);
        if font.IsSymbolFont().as_bool() || !has('a')? {
            return Ok(None);
        }
        let names = family.GetFamilyNames()?;
        let (mut index, mut exists) = (0, BOOL::default());
        names.FindLocaleName(w!("en-us"), &mut index, &mut exists)?;
        // Tanpa nama Inggris, dipakai nama pertama.
        let index = if exists.as_bool() { index } else { 0 };
        let mut name = vec![0; names.GetStringLength(index)? as usize + 1];
        names.GetString(index, &mut name)?;
        name.pop();
        Ok(Some(Family {
            name: String::from_utf16_lossy(&name),
            han: has(HAN[0])? && has(HAN[1])?,
        }))
    }
}

/// Lirik Jepang berisi kana. Huruf Han tanpa kana ditulis dengan bentuk Mandarin.
fn locale(text: &[u16]) -> windows::core::PCWSTR {
    if text.iter().any(|unit| (0x3040..0x3100).contains(unit)) {
        w!("ja-JP")
    } else {
        w!("zh-Hans")
    }
}

fn has_font(factory: &IDWriteFactory, family: &str) -> Result<bool> {
    let (mut fonts, mut index, mut exists) = (None, 0, BOOL::default());
    // SAFETY: ketiga alamatnya hidup selama ditulis.
    unsafe {
        factory.GetSystemFontCollection(&mut fonts, false)?;
        if let Some(fonts) = fonts {
            fonts.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists)?;
        }
    }
    Ok(exists.as_bool())
}

/// Permukaan gambar di satu kartu grafis.
pub struct Canvas {
    factory: ID2D1Factory1,
    context: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    /// Mengubah poin menjadi piksel.
    base: Matrix3x2,
}

impl Canvas {
    /// `origin` adalah letak titik asal dari tepi kiri jendela dalam piksel, dan `pixels` piksel per
    /// poin.
    pub fn new(device: &IDXGIDevice, origin: i32, pixels: f64) -> Result<Self> {
        // SAFETY: semua objeknya dipakai di thread yang membuatnya.
        unsafe {
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let context = factory
                .CreateDevice(device)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType butuh latar yang tidak tembus pandang.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.SetTextRenderingParams(&smooth_text()?);
            let brush = context.CreateSolidColorBrush(&BLACK.native(), None)?;
            Ok(Self {
                factory,
                context,
                brush,
                base: base(origin, pixels),
            })
        }
    }

    /// Ukuran jendelanya berubah, atau jendelanya pindah ke layar yang skalanya lain.
    pub fn rescale(&mut self, origin: i32, pixels: f64) {
        self.base = base(origin, pixels);
    }

    /// Menggambar satu frame ke `surface`.
    pub fn frame(
        &self,
        surface: &IDXGISurface,
        draw: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: PIXELS,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        // SAFETY: target dilepas lagi sebelum `surface` ditampilkan.
        unsafe {
            let target = self
                .context
                .CreateBitmapFromDxgiSurface(surface, Some(&properties))?;
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.SetTransform(&self.base);
            self.context.Clear(None);
            let drawn = draw(self);
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn.and(ended)
        }
    }

    fn ink(&self, paint: Paint) -> &ID2D1SolidColorBrush {
        // SAFETY: kuasnya milik konteks ini.
        unsafe { self.brush.SetColor(&paint.native()) };
        &self.brush
    }

    pub fn path(&self, outline: &[Segment]) -> Result<ID2D1Geometry> {
        // SAFETY: gambarnya dibuka dengan Move dan ditutup sebelum sink-nya ditutup.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            for segment in outline {
                match *segment {
                    Segment::Move(to) => {
                        sink.BeginFigure(vector(to), D2D1_FIGURE_BEGIN_FILLED);
                    }
                    Segment::Line(to) => sink.AddLine(vector(to)),
                    Segment::Curve { control, to } => {
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: vector(control),
                            point2: vector(to),
                        });
                    }
                }
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path.cast()
        }
    }

    pub fn fill(&self, path: &ID2D1Geometry, paint: Paint) {
        // SAFETY: bentuk dan kuasnya milik factory dan konteks ini.
        unsafe { self.context.FillGeometry(path, self.ink(paint), None) };
    }

    pub fn rounded(&self, rect: Rect, radius: f64, paint: Paint) {
        // SAFETY: kuasnya milik konteks ini.
        unsafe {
            self.context
                .FillRoundedRectangle(&corners(rect, radius), self.ink(paint));
        }
    }

    /// Garis setebal `width` di tepi `rect`, di sebelah dalamnya.
    pub fn bordered(&self, rect: Rect, radius: f64, width: f64, paint: Paint) {
        let inner = Rect::new(
            rect.x + width / 2.0,
            rect.y + width / 2.0,
            rect.width - width,
            rect.height - width,
        );
        // SAFETY: kuasnya milik konteks ini.
        unsafe {
            self.context.DrawRoundedRectangle(
                &corners(inner, radius - width / 2.0),
                self.ink(paint),
                width as f32,
                None,
            );
        }
    }

    /// Gambar yang memenuhi `rect`. Gambar yang tidak persegi dipotong tepinya.
    pub fn picture(
        &self,
        picture: &ID2D1Bitmap1,
        rect: Rect,
        radius: f64,
        opacity: f64,
    ) -> Result<()> {
        // SAFETY: gambar dan kuasnya milik konteks ini.
        unsafe {
            let size = picture.GetSize();
            let (width, height) = (f64::from(size.width), f64::from(size.height));
            let scale = (rect.width / width).max(rect.height / height);
            let x = rect.x + (rect.width - width * scale) / 2.0;
            let y = rect.y + (rect.height - height * scale) / 2.0;
            let look = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            };
            let place = D2D1_BRUSH_PROPERTIES {
                opacity: opacity as f32,
                transform: Matrix3x2::scale(scale as f32, scale as f32)
                    * Matrix3x2::translation(x as f32, y as f32),
            };
            let brush = self
                .context
                .CreateBitmapBrush(picture, Some(&look), Some(&place))?;
            self.context
                .FillRoundedRectangle(&corners(rect, radius), &brush);
        }
        Ok(())
    }

    /// Gambar dari piksel biru, hijau, merah, dan alfa.
    pub fn bitmap(&self, pixels: &[u8], width: u32, height: u32) -> Result<ID2D1Bitmap1> {
        assert!(pixels.len() >= width as usize * height as usize * 4);
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: PIXELS,
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        // SAFETY: panjang `pixels` sudah diperiksa, dan isinya disalin.
        unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pixels.as_ptr().cast()),
                width * 4,
                &properties,
            )
        }
    }

    /// Menulis teks dengan sudut kiri atas di `at`. Barisnya digeser ke piksel terdekat supaya tajam.
    pub fn write(&self, text: &Text, at: Point, paint: Paint) {
        self.print(text, at, paint, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }

    /// Menulis teks yang sedang bergerak. Letaknya tidak dibulatkan, supaya gerakannya tidak
    /// melompat dari piksel ke piksel.
    pub fn write_moving(&self, text: &Text, at: Point, paint: Paint) {
        self.print(text, at, paint, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
    }

    fn print(&self, text: &Text, at: Point, paint: Paint, options: D2D1_DRAW_TEXT_OPTIONS) {
        if paint.alpha <= 0.0 {
            return;
        }
        // SAFETY: kuasnya milik konteks ini.
        unsafe {
            self.context.DrawTextLayout(
                vector(at),
                &text.layout,
                self.ink(paint),
                options | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Menulis teks di tengah `rect`.
    pub fn write_centered(&self, text: &Text, rect: Rect, paint: Paint) {
        let at = Point::new(
            rect.x + (rect.width - text.size.width) / 2.0,
            rect.y + (rect.height - text.size.height) / 2.0,
        );
        self.write(text, at, paint);
    }

    /// Bayangan kabur dari yang digambar `draw`. Harus dibuat di luar `clipped`.
    pub fn blurred(
        &self,
        paint: Paint,
        radius: f64,
        draw: impl FnOnce(&Self),
    ) -> Result<ID2D1Image> {
        let [red, green, blue] = paint.color.map(|value| value as f32);
        let color: Vec<u8> = [red, green, blue, paint.alpha as f32]
            .iter()
            .flat_map(|value| value.to_ne_bytes())
            .collect();
        // SAFETY: target lama dipasang lagi, dan ukuran setiap nilai sesuai dengan jenisnya.
        unsafe {
            let list = self.context.CreateCommandList()?;
            let target = self.context.GetTarget()?;
            self.context.SetTarget(&list);
            self.context.SetTransform(&Matrix3x2::identity());
            draw(self);
            self.context.SetTarget(&target);
            self.context.SetTransform(&self.base);
            list.Close()?;
            let shadow = self.context.CreateEffect(&CLSID_D2D1Shadow)?;
            shadow.SetInput(0, &list, true);
            shadow.SetValue(
                D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(radius as f32).to_ne_bytes(),
            )?;
            shadow.SetValue(
                D2D1_SHADOW_PROP_COLOR.0 as u32,
                D2D1_PROPERTY_TYPE_VECTOR4,
                &color,
            )?;
            shadow.GetOutput()
        }
    }

    pub fn image(&self, image: &ID2D1Image) {
        // SAFETY: gambarnya dibuat oleh konteks ini.
        unsafe {
            self.context.DrawImage(
                image,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        }
    }

    /// Yang digambar `draw` hanya terlihat di dalam `rect`.
    pub fn within(&self, rect: Rect, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        let clip = corners(rect, 0.0).rect;
        // SAFETY: setiap PushAxisAlignedClip ditutup PopAxisAlignedClip.
        unsafe {
            self.context
                .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let drawn = draw(self);
            self.context.PopAxisAlignedClip();
            drawn
        }
    }

    /// Yang digambar `draw` hanya terlihat di dalam `path`.
    pub fn clipped(
        &self,
        path: &ID2D1Geometry,
        draw: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        self.layer(Some(path), None, 1.0, draw)
    }

    /// Yang digambar `draw` memudar bersama-sama, sebagai satu gambar.
    pub fn faded(&self, opacity: f64, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        if opacity <= 0.0 {
            return Ok(());
        }
        if opacity >= 1.0 {
            return draw(self);
        }
        self.layer(None, None, opacity, draw)
    }

    /// Yang digambar `draw` memudar di kedua ujung garis `start` ke `end`. `fades` adalah bagian
    /// garis itu yang memudar di awal dan di akhir.
    pub fn feathered(
        &self,
        (start, end): (Point, Point),
        fades: (f64, f64),
        draw: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        let stop = |position: f64, alpha| D2D1_GRADIENT_STOP {
            position: position as f32,
            color: BLACK.faded(alpha).native(),
        };
        let stops = [
            stop(0.0, 0.0),
            stop(fades.0, 1.0),
            stop(1.0 - fades.1, 1.0),
            stop(1.0, 0.0),
        ];
        // SAFETY: semua objeknya milik konteks ini.
        let brush = unsafe {
            let context: &ID2D1RenderTarget = &self.context;
            let stops = context.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: vector(start),
                endPoint: vector(end),
            };
            context.CreateLinearGradientBrush(&line, None, &stops)?
        };
        self.layer(None, Some(brush.cast()?), 1.0, draw)
    }

    fn layer(
        &self,
        path: Option<&ID2D1Geometry>,
        mask: Option<ID2D1Brush>,
        opacity: f64,
        draw: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        let everywhere = D2D_RECT_F {
            left: f32::MIN,
            top: f32::MIN,
            right: f32::MAX,
            bottom: f32::MAX,
        };
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everywhere,
            geometricMask: ManuallyDrop::new(path.cloned()),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity as f32,
            opacityBrush: ManuallyDrop::new(mask),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        // SAFETY: setiap PushLayer ditutup PopLayer, dan kedua objeknya dilepas sekali saja.
        unsafe {
            self.context.PushLayer(&layer, None);
            let drawn = draw(self);
            self.context.PopLayer();
            ManuallyDrop::drop(&mut layer.geometricMask);
            ManuallyDrop::drop(&mut layer.opacityBrush);
            drawn
        }
    }

    /// Yang digambar `draw` membesar atau mengecil ke arah `origin`, yang menjadi titik asalnya.
    pub fn scaled(
        &self,
        origin: Point,
        scale: f64,
        draw: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        let mut old = Matrix3x2::identity();
        let Vector2 { x, y } = vector(origin);
        // SAFETY: `old` hidup selama ditulis, dan dipasang lagi setelahnya.
        unsafe {
            self.context.GetTransform(&mut old);
            let scaling = Matrix3x2::scale(scale as f32, scale as f32);
            self.context
                .SetTransform(&(scaling * Matrix3x2::translation(x, y) * old));
            let drawn = draw(self);
            self.context.SetTransform(&old);
            drawn
        }
    }
}

/// Huruf yang dihaluskan ke samping dan ke atas. Bawaan Windows hanya menghaluskan ke samping, dan
/// menggeser goresannya ke piksel terdekat. Huruf Mandarin, yang goresannya rapat, jadi terlihat pecah.
fn smooth_text() -> Result<IDWriteRenderingParams3> {
    // SAFETY: factory bersama ini boleh dipakai selama aplikasi berjalan.
    unsafe {
        let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        factory.CreateCustomRenderingParams(
            GAMMA,
            CONTRAST,
            CONTRAST,
            0.0,
            DWRITE_PIXEL_GEOMETRY_FLAT,
            DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC,
            DWRITE_GRID_FIT_MODE_DISABLED,
        )
    }
}

fn base(origin: i32, pixels: f64) -> Matrix3x2 {
    let scale = pixels as f32;
    Matrix3x2::scale(scale, scale) * Matrix3x2::translation(origin as f32, 0.0)
}

const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

fn vector(Point { x, y }: Point) -> Vector2 {
    Vector2 {
        x: x as f32,
        y: y as f32,
    }
}

fn corners(rect: Rect, radius: f64) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.x as f32,
            top: rect.y as f32,
            right: (rect.x + rect.width) as f32,
            bottom: (rect.y + rect.height) as f32,
        },
        radiusX: radius as f32,
        radiusY: radius as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::surface::{Extent, Surface};
    use crate::utils::window::Window;
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_NOREDIRECTIONBITMAP, WS_POPUP};

    #[test]
    fn colors_change_only_when_they_would_be_hard_to_see() {
        let brown = Paint::from(Color(79, 59, 53));
        let [red, green, blue] = brown.visible_on(BLACK).color;
        assert!(red > green && green > blue && blue > 0.3, "tetap cokelat");
        assert_eq!(brown.visible_on(WHITE), brown);

        let yellow = Paint::from(Color(255, 210, 60));
        assert_eq!(yellow.visible_on(BLACK), yellow);
        assert!(yellow.visible_on(WHITE).color[0] < 0.7);

        // Warna yang sama dengan latarnya pun menjadi terlihat.
        for background in [BLACK, WHITE] {
            let [value, ..] = background.visible_on(background).color;
            assert!((value - background.color[0]).abs() > 0.4);
        }
    }

    #[test]
    fn only_moving_text_stops_between_pixels() {
        let handler = Box::new(|_, _, _| None);
        let window = Window::new(w!("x"), WS_POPUP, WS_EX_NOREDIRECTIONBITMAP, handler).unwrap();
        let extent = Extent {
            width: 60,
            height: 40,
            origin: 0,
            pixels: 1.0,
        };
        let surface = Surface::new(window.handle, &extent).unwrap();
        let text = Writer::new().unwrap().line("们", Font::Regular(20.0));
        let text = text.unwrap();
        // Banyaknya gambar yang berbeda selama teksnya bergeser satu piksel.
        let pictures = |write: fn(&Canvas, &Text, Point, Paint)| {
            let drawn = (0..10).map(|step| {
                let at = Point::new(10.0, 5.0 + f64::from(step) / 10.0);
                let picture = surface.picture(|canvas| {
                    write(canvas, &text, at, WHITE);
                    Ok(())
                });
                picture.unwrap().0
            });
            let mut drawn: Vec<_> = drawn.collect();
            drawn.dedup();
            drawn.len()
        };
        assert!(pictures(Canvas::write) <= 2, "teks diam tetap tajam");
        assert!(pictures(Canvas::write_moving) >= 4, "gerakannya halus");
    }

    #[test]
    fn installed_fonts_are_listed_once_and_without_symbols() {
        let families = Writer::new().unwrap().families().unwrap();
        let names: Vec<_> = families.iter().map(|family| family.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|name| name.to_lowercase());
        sorted.dedup();
        assert_eq!(names, sorted);
        assert!(names.contains(&TEXT_FAMILY));
        for symbols in ["Wingdings", "Segoe MDL2 Assets"] {
            assert!(!names.contains(&symbols), "{symbols}");
        }
        for family in families {
            match family.name.as_str() {
                TEXT_FAMILY => assert!(!family.han),
                // Tidak ada di semua edisi Windows.
                "Microsoft YaHei" | "Microsoft JhengHei" => assert!(family.han),
                _ => {}
            }
        }
    }

    #[test]
    fn a_long_hint_wraps_and_a_long_name_is_cut() {
        let writer = Writer::new().unwrap();
        let text = "Tulisan yang cukup panjang untuk satu baris";
        let font = Font::Regular(13.0);
        let whole = writer.line(text, font).unwrap().size;
        let width = whole.width / 2.0;
        let wrapped = writer.wrapped(text, font, width).unwrap().size;
        assert!(wrapped.width <= width && wrapped.height > whole.height);
        let cut = writer.cut(text, font, width).unwrap().size;
        assert!(cut.width <= width && cut.height == whole.height);
    }
}
