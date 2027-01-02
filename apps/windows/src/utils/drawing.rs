//! Menggambar bentuk, gambar, dan teks dengan Direct2D dan DirectWrite.
//!
//! Satuannya poin, sama seperti `notch::geometry`. Titik asalnya ditentukan pemilik jendelanya: di
//! tengah tepi atas untuk notch, dan di kiri atas untuk jendela pengaturan.

use std::cell::OnceCell;
use std::mem::ManuallyDrop;

use notch_tail_core::notch::geometry::{Point, Rect, Segment, Size};
pub use notch_tail_core::utils::drawing::{BLACK, Font, Limit, Paint, WHITE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::core::{BOOL, HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::settings::page::{Family, HAN};
use crate::settings::{Typeface, Weight};
use crate::utils::outline::Outline;

/// Font teks. Huruf Mandarin dan Jepang diambil dari font lain oleh DirectWrite.
const TEXT_FAMILY: &str = "Segoe UI";
/// Font ikon di Windows 11, lalu di Windows 10. Kode ikonnya sama.
const ICON_FAMILIES: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];

/// Gamma dan kontras huruf. Lebih terang dari bawaan Windows, yang membuat goresan tipis di latar hitam
/// hampir hilang.
const GAMMA: f32 = 1.4;
const CONTRAST: f32 = 1.0;

thread_local! {
    /// Tidak pernah dilepas, karena Direct2D bisa sudah ditutup saat aplikasinya selesai.
    static FACTORY: OnceCell<ManuallyDrop<ID2D1Factory1>> = const { OnceCell::new() };
}

/// Pembuat bentuk untuk semua kanvas di thread ini. Bentuk dari factory lain tidak bisa digambar.
pub(super) fn factory() -> Result<ID2D1Factory1> {
    FACTORY.with(|shared| {
        if let Some(factory) = shared.get() {
            return Ok(ID2D1Factory1::clone(factory));
        }
        // SAFETY: factory ini hanya dipakai di thread yang membuatnya.
        let factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(ID2D1Factory1::clone(
            shared.get_or_init(|| ManuallyDrop::new(factory)),
        ))
    })
}

/// Teks yang sudah disusun.
#[derive(Clone)]
pub struct Text {
    pub(super) layout: IDWriteTextLayout,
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

    /// Sama seperti `wrapped`, dengan setiap barisnya di tengah `width`.
    pub fn centered(&self, text: &str, font: Font, width: f64) -> Result<Text> {
        let mut text = self.wrapped(text, font, width)?;
        // SAFETY: tanpa syarat.
        unsafe {
            text.layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        }
        text.size.width = width;
        Ok(text)
    }

    /// Teks di tengah, yang dilipat dan dipotong dengan elipsis di baris terakhir yang muat.
    pub fn label(&self, text: &str, font: Font, size: Size) -> Result<Text> {
        let mut text = self.centered(text, font, size.width)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        // SAFETY: semua objeknya milik factory ini.
        unsafe {
            let sign = self.factory.CreateEllipsisTrimmingSign(&text.layout)?;
            text.layout.SetTrimming(&trimming, &sign)?;
            text.layout.SetMaxHeight(size.height as f32)?;
        }
        text.size = size;
        Ok(text)
    }

    pub fn limited(&self, text: &str, font: Font, limit: Limit) -> Result<Text> {
        self.compose(text, self.look(font), limit)
    }

    /// Satu karakter dari font ikon.
    pub fn icon(&self, icon: char, size: f64) -> Result<Text> {
        self.line(icon.encode_utf8(&mut [0; 4]), Font::Icon(size))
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
    /// Huruf Mandarin di font yang tidak memilikinya diambil dari font bawaan Windows.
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
    /// `origin` adalah letak titik asal dari sudut kiri atas jendela dalam piksel, dan `pixels`
    /// piksel per poin.
    pub fn new(device: &IDXGIDevice, origin: (i32, i32), pixels: f64) -> Result<Self> {
        // SAFETY: semua objeknya dipakai di thread yang membuatnya.
        unsafe {
            let factory = factory()?;
            let context = factory
                .CreateDevice(device)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType butuh latar yang tidak tembus pandang.
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.SetTextRenderingParams(&smooth_text()?);
            let brush = context.CreateSolidColorBrush(&native(BLACK), None)?;
            Ok(Self {
                factory,
                context,
                brush,
                base: base(origin, pixels),
            })
        }
    }

    /// Ukuran jendelanya berubah, atau jendelanya pindah ke layar yang skalanya lain.
    pub fn rescale(&mut self, origin: (i32, i32), pixels: f64) {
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
        unsafe { self.brush.SetColor(&native(paint)) };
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

    /// Garis lengkung dari titik pertama ke titik terakhir, dengan ujung yang bulat. Titik tengahnya
    /// menarik lengkungannya.
    pub fn curve(&self, [start, control, end]: [Point; 3], width: f64, paint: Paint) -> Result<()> {
        let round = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            ..Default::default()
        };
        // SAFETY: gambarnya ditutup sebelum sink-nya ditutup, dan semuanya milik factory ini.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(vector(start), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                point1: vector(control),
                point2: vector(end),
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let factory: &ID2D1Factory = &self.factory;
            let style = factory.CreateStrokeStyle(&round, None)?;
            self.context
                .DrawGeometry(&path, self.ink(paint), width as f32, &style);
        }
        Ok(())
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

    /// Garis putus-putus setebal `width` di tepi `rect`, di sebelah dalamnya. Panjang setiap garis dan
    /// jaraknya `dash`.
    pub fn dashed(
        &self,
        rect: Rect,
        radius: f64,
        width: f64,
        dash: f64,
        paint: Paint,
    ) -> Result<()> {
        let look = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            ..Default::default()
        };
        let inner = Rect::new(
            rect.x + width / 2.0,
            rect.y + width / 2.0,
            rect.width - width,
            rect.height - width,
        );
        // Satuannya tebal garisnya.
        let dash = (dash / width) as f32;
        // SAFETY: semua objeknya milik factory dan konteks ini.
        unsafe {
            let factory: &ID2D1Factory = &self.factory;
            let style = factory.CreateStrokeStyle(&look, Some(&[dash, dash]))?;
            self.context.DrawRoundedRectangle(
                &corners(inner, radius),
                self.ink(paint),
                width as f32,
                &style,
            );
        }
        Ok(())
    }

    /// Seluruh gambar di tengah `rect`, sebesar yang muat.
    pub fn whole_picture(&self, picture: &ID2D1Bitmap1, rect: Rect, radius: f64) -> Result<()> {
        // SAFETY: gambarnya milik konteks ini.
        let size = unsafe { picture.GetSize() };
        let (width, height) = (f64::from(size.width), f64::from(size.height));
        let scale = (rect.width / width).min(rect.height / height);
        let (width, height) = (width * scale, height * scale);
        let area = Rect::new(
            rect.x + (rect.width - width) / 2.0,
            rect.y + (rect.height - height) / 2.0,
            width,
            height,
        );
        self.picture(picture, area, radius, 1.0)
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

    /// Menggambar garis di sekeliling teks yang letaknya di `at`. `moving` bila teksnya ditulis dengan
    /// `write_moving`.
    pub fn trace(&self, outline: &Outline, at: Point, paint: Paint, moving: bool) {
        let Vector2 { x, mut y } = vector(at);
        let mut old = Matrix3x2::identity();
        // SAFETY: `old` hidup selama ditulis, dan dipasang lagi setelahnya.
        unsafe {
            self.context.GetTransform(&mut old);
            if !moving {
                // Garis dasar teksnya dibulatkan ke piksel, jadi garis ini ikut digeser.
                let line = (y + outline.baseline) * old.m22 + old.m32;
                y += (line.round() - line) / old.m22;
            }
            self.context
                .SetTransform(&(Matrix3x2::translation(x, y) * old));
            self.context.DrawGeometry(
                &outline.letters,
                self.ink(paint),
                outline.width,
                &outline.stroke,
            );
            self.context.SetTransform(&old);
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
        // SAFETY: target dan letak lama dipasang lagi, dan ukuran setiap nilai sesuai dengan jenisnya.
        unsafe {
            let mut place = Matrix3x2::identity();
            self.context.GetTransform(&mut place);
            let list = self.context.CreateCommandList()?;
            let target = self.context.GetTarget()?;
            self.context.SetTarget(&list);
            self.context.SetTransform(&Matrix3x2::identity());
            draw(self);
            self.context.SetTarget(&target);
            self.context.SetTransform(&place);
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
        let brush = self.line_of(
            (start, end),
            &[
                (0.0, BLACK.faded(0.0)),
                (fades.0, BLACK),
                (1.0 - fades.1, BLACK),
                (1.0, BLACK.faded(0.0)),
            ],
        )?;
        self.layer(None, Some(brush.cast()?), 1.0, draw)
    }

    /// Persegi yang warnanya berubah dari `start` ke `end`, dengan jarak yang sama antar warna.
    pub fn gradient(
        &self,
        rect: Rect,
        radius: f64,
        ends: (Point, Point),
        paints: &[Paint],
    ) -> Result<()> {
        let last = paints.len().saturating_sub(1).max(1) as f64;
        let stops: Vec<_> = paints
            .iter()
            .enumerate()
            .map(|(index, paint)| (index as f64 / last, *paint))
            .collect();
        let brush = self.line_of(ends, &stops)?;
        // SAFETY: kuasnya baru dibuat oleh konteks ini.
        unsafe {
            self.context
                .FillRoundedRectangle(&corners(rect, radius), &brush);
        }
        Ok(())
    }

    /// Kuas yang berubah warna sepanjang garis `start` ke `end`. Letak setiap warnanya dari 0 sampai 1.
    fn line_of(
        &self,
        (start, end): (Point, Point),
        stops: &[(f64, Paint)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let stop = |(position, paint): &(f64, Paint)| D2D1_GRADIENT_STOP {
            position: *position as f32,
            color: native(*paint),
        };
        let stops: Vec<_> = stops.iter().map(stop).collect();
        // SAFETY: semua objeknya milik konteks ini.
        unsafe {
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
            context.CreateLinearGradientBrush(&line, None, &stops)
        }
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

fn native(paint: Paint) -> D2D1_COLOR_F {
    let [r, g, b] = paint.color.map(|value| value as f32);
    let a = paint.alpha as f32;
    D2D1_COLOR_F { r, g, b, a }
}

fn base((x, y): (i32, i32), pixels: f64) -> Matrix3x2 {
    let scale = pixels as f32;
    Matrix3x2::scale(scale, scale) * Matrix3x2::translation(x as f32, y as f32)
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
    fn only_moving_text_stops_between_pixels() {
        let handler = Box::new(|_, _, _| None);
        let window = Window::new(w!("x"), WS_POPUP, WS_EX_NOREDIRECTIONBITMAP, handler).unwrap();
        let extent = Extent {
            width: 60,
            height: 40,
            origin: (0, 0),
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
