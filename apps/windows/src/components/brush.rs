//! Alat gambar untuk komponen dari `core`.

use notch_tail_core::components::painter::{Icon, Painter, Ruler};
use notch_tail_core::notch::geometry::{Point, Rect, Size};

use crate::utils::drawing::{Canvas, Font, Limit, Paint, Writer};

#[derive(Clone, Copy)]
pub struct Brush<'a> {
    pub canvas: &'a Canvas,
    pub writer: &'a Writer,
}

/// Kode ikonnya di Segoe Fluent Icons. Kodenya sama di Segoe MDL2 Assets.
fn glyph(icon: Icon) -> char {
    match icon {
        Icon::Battery => '\u{e83f}',
        Icon::Check => '\u{e73e}',
        Icon::Clock => '\u{e916}',
        Icon::Close => '\u{e711}',
        Icon::CloseWindow => '\u{e8bb}',
        Icon::Download => '\u{e896}',
        Icon::Edit => '\u{e70f}',
        Icon::Globe => '\u{e774}',
        Icon::Less => '\u{e738}',
        Icon::Lyrics => '\u{e90b}',
        Icon::More => '\u{e710}',
        Icon::Music => '\u{ec4f}',
        Icon::Overlay => '\u{e8a7}',
        Icon::Pause => '\u{e769}',
        Icon::Pinyin => '\u{e8c1}',
        Icon::Play => '\u{e768}',
        Icon::Power => '\u{e7e8}',
        Icon::Refresh => '\u{e72c}',
        Icon::Restart => '\u{e777}',
        Icon::Settings => '\u{e713}',
        Icon::Sync => '\u{e895}',
        Icon::Warning => '\u{e7ba}',
    }
}

impl Ruler for Writer {
    fn measure(&self, text: &str, font: Font, limit: Limit) -> Size {
        let text = self.limited(text, font, limit);
        text.map_or(Size::ZERO, |text| text.size)
    }
}

impl Ruler for Brush<'_> {
    fn measure(&self, text: &str, font: Font, limit: Limit) -> Size {
        self.writer.measure(text, font, limit)
    }
}

impl Painter for Brush<'_> {
    fn rounded(&self, area: Rect, radius: f64, paint: Paint) {
        self.canvas.rounded(area, radius, paint);
    }

    fn bordered(&self, area: Rect, radius: f64, width: f64, paint: Paint) {
        self.canvas.bordered(area, radius, width, paint);
    }

    fn gradient(&self, area: Rect, radius: f64, ends: (Point, Point), paints: &[Paint]) {
        // Gagal hanya bila kartu grafisnya berganti, dan seluruh gambarnya dibuat ulang setelah itu.
        let _ = self.canvas.gradient(area, radius, ends, paints);
    }

    fn write(&self, text: &str, font: Font, limit: Limit, at: Point, paint: Paint) {
        if let Ok(text) = self.writer.limited(text, font, limit) {
            self.canvas.write(&text, at, paint);
        }
    }

    fn icon(&self, icon: Icon, size: f64, area: Rect, paint: Paint) {
        if let Ok(icon) = self.writer.icon(glyph(icon), size) {
            self.canvas.write_centered(&icon, area, paint);
        }
    }

    fn within(&self, area: Rect, draw: &mut dyn FnMut()) {
        let drawn = self.canvas.within(area, |_| {
            draw();
            Ok(())
        });
        drawn.unwrap_or_else(|_| unreachable!("isinya tidak pernah gagal"));
    }
}
