//! Garis di sekeliling huruf dari teks yang sudah disusun.

use std::cell::RefCell;
use std::ffi::c_void;

use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, ComObjectInner, IUnknown, Interface, Ref, Result, implement};
use windows_numerics::Matrix3x2;

use crate::utils::drawing::{Text, factory};
use crate::utils::local::Local;

/// Digores langsung di tepi huruf setiap kali digambar. Menyimpan hasil goresannya lebih lambat, karena
/// garis di setiap lekukan huruf Mandarin saling menimpa ribuan kali.
pub struct Outline {
    pub(super) letters: ID2D1Geometry,
    pub(super) stroke: ID2D1StrokeStyle,
    /// Dua kali tebalnya, karena separuhnya di dalam huruf.
    pub(super) width: f32,
    /// Jarak garis dasar hurufnya dari atas teks.
    pub(super) baseline: f32,
}

impl Outline {
    /// Garis setebal `width` di luar setiap huruf, atau `None` bila teksnya kosong. Hurufnya sendiri
    /// harus ditulis di atasnya, supaya bagian garis yang masuk ke dalam huruf tertutup.
    pub fn new(text: &Text, width: f64) -> Result<Option<Self>> {
        let round = D2D1_STROKE_STYLE_PROPERTIES {
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let letters = Letters(Local::new(RefCell::default())).into_object();
        // SAFETY: semua objeknya milik factory di thread ini, dan semua alamatnya hidup selama ditulis.
        unsafe {
            let renderer: IDWriteTextRenderer = letters.to_interface();
            text.layout.Draw(None, &renderer, 0.0, 0.0)?;
            let Found { runs, baseline } = letters.0.get()?.take();
            // Direct2D crash saat mengelompokkan daftar yang kosong.
            let Some(baseline) = baseline else {
                return Ok(None);
            };
            let factory: ID2D1Factory = factory()?.cast()?;
            let letters = factory.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &runs)?;
            Ok(Some(Self {
                letters: letters.cast()?,
                stroke: factory.CreateStrokeStyle(&round, None)?,
                width: 2.0 * width as f32,
                baseline,
            }))
        }
    }
}

/// Mengumpulkan bentuk huruf yang "digambar" oleh DirectWrite.
#[implement(IDWriteTextRenderer, Agile = false)]
struct Letters(Local<RefCell<Found>>);

#[derive(Default)]
struct Found {
    runs: Vec<Option<ID2D1Geometry>>,
    /// Garis dasar huruf pertama.
    baseline: Option<f32>,
}

impl IDWritePixelSnapping_Impl for Letters_Impl {
    /// Letaknya baru dibulatkan ke piksel saat digambar.
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        let unchanged = DWRITE_MATRIX {
            m11: 1.0,
            m22: 1.0,
            ..Default::default()
        };
        // SAFETY: alamatnya dari DirectWrite, dan hidup selama ditulis.
        unsafe { transform.write(unchanged) };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Letters_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        // SAFETY: isi `run` hidup selama panggilan ini, dan sink-nya ditutup setelah diisi.
        unsafe {
            let run = &*run;
            let Some(face) = &*run.fontFace else {
                return Ok(());
            };
            let factory: ID2D1Factory = factory()?.cast()?;
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            face.GetGlyphRunOutline(
                run.fontEmSize,
                run.glyphIndices,
                Some(run.glyphAdvances),
                Some(run.glyphOffsets),
                run.glyphCount,
                run.isSideways.as_bool(),
                // Tulisan dari kanan ke kiri bertingkat ganjil.
                run.bidiLevel % 2 == 1,
                &sink,
            )?;
            sink.Close()?;
            let place = Matrix3x2::translation(x, y);
            let placed = factory.CreateTransformedGeometry(&path, &place)?;
            let mut found = self.0.get()?.borrow_mut();
            found.runs.push(Some(placed.cast()?));
            found.baseline.get_or_insert(y);
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Typeface;
    use crate::utils::drawing::{Canvas, WHITE, Writer};
    use crate::utils::surface::{Extent, Surface};
    use crate::utils::window::Window;
    use notch_tail_core::notch::geometry::Point;
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_NOREDIRECTIONBITMAP, WS_POPUP};
    use windows::core::w;

    const WIDTH: f64 = 3.0;

    /// Sebuah persegi: teksnya, lalu garis di sekelilingnya.
    fn square() -> (Text, Outline) {
        let text = Writer::new()
            .unwrap()
            .typed("■", &Typeface::default(), 30.0);
        let text = text.unwrap();
        let outline = Outline::new(&text, WIDTH).unwrap();
        (text, outline.unwrap())
    }

    /// Terang setiap baris dan setiap kolom piksel dari yang digambar.
    fn sums(pixels: f64, draw: impl Fn(&Canvas)) -> [Vec<f64>; 2] {
        let handler = Box::new(|_, _, _| None);
        let window = Window::new(w!("x"), WS_POPUP, WS_EX_NOREDIRECTIONBITMAP, handler).unwrap();
        let extent = Extent {
            width: 120,
            height: 120,
            origin: (0, 0),
            pixels,
        };
        let surface = Surface::new(window.handle, &extent).unwrap();
        let drawn = surface.picture(|canvas| {
            draw(canvas);
            Ok(())
        });
        let (drawn, width) = drawn.unwrap();
        let light = |index: usize| f64::from(drawn[index][3]) / 255.0;
        let rows = (0..120).map(|y| (0..120).map(|x| light(y * width + x)).sum());
        let columns = (0..120).map(|x| (0..120).map(|y| light(y * width + x)).sum());
        [rows.collect(), columns.collect()]
    }

    /// Tepi pertama dan terakhir yang digambar.
    fn ends(light: &[f64]) -> (f64, f64) {
        let first = light.iter().position(|light| *light > 1.0).unwrap();
        let last = light.iter().rposition(|light| *light > 1.0).unwrap();
        (first as f64, last as f64)
    }

    fn centre(light: &[f64]) -> f64 {
        let moment: f64 = light.iter().enumerate().map(|(i, l)| i as f64 * l).sum();
        moment / light.iter().sum::<f64>()
    }

    #[test]
    fn the_line_is_outside_the_letters_on_every_side() {
        let (text, outline) = square();
        let at = Point::new(20.0, 20.0);
        for pixels in [1.0, 2.0] {
            let letters = sums(pixels, |canvas| canvas.write(&text, at, WHITE));
            let lines = sums(pixels, |canvas| canvas.trace(&outline, at, WHITE, false));
            for (letters, lines) in letters.iter().zip(&lines) {
                let (letters, lines) = (ends(letters), ends(lines));
                let gaps = [letters.0 - lines.0, lines.1 - letters.1];
                for gap in gaps {
                    assert!((gap - WIDTH * pixels).abs() <= 1.0, "{pixels}: {gaps:?}");
                }
            }
        }
    }

    #[test]
    fn every_text_can_get_a_line() {
        let writer = Writer::new().unwrap();
        let outline = |text| {
            let text = writer.typed(text, &Typeface::default(), 20.0).unwrap();
            Outline::new(&text, 2.0).unwrap()
        };
        assert!(outline("").is_none());
        for (text, is_drawn) in [
            (" ", false),
            ("satu\ndua", true),
            ("😀 👨‍👩‍👧", true),
            ("שלום", true),
            ("♪", true),
        ] {
            let outline = outline(text).unwrap();
            let [light, _] = sums(1.0, |canvas| {
                canvas.trace(&outline, Point::new(5.0, 5.0), WHITE, false);
            });
            assert_eq!(light.iter().any(|light| *light > 0.0), is_drawn, "{text}");
        }
    }

    /// Teks yang diam digeser ke piksel terdekat, dan yang bergerak tidak.
    #[test]
    fn the_line_stays_around_its_letters_between_pixels() {
        let (text, outline) = square();
        for (pixels, moving) in [(1.0, false), (1.5, false), (1.0, true), (1.5, true)] {
            for step in 0..10 {
                let at = Point::new(20.0, 20.0 + f64::from(step) / 10.0);
                let write = match moving {
                    true => Canvas::write_moving,
                    false => Canvas::write,
                };
                let [letters, _] = sums(pixels, |canvas| write(canvas, &text, at, WHITE));
                let [lines, _] = sums(pixels, |canvas| canvas.trace(&outline, at, WHITE, moving));
                let apart = centre(&letters) - centre(&lines);
                assert!(apart.abs() < 0.2, "{pixels} {moving} {step}: {apart}");
            }
        }
    }
}
