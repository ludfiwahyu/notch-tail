//! Alat gambar untuk komponen dari `core`, di view yang koordinatnya dimulai dari kiri atas. Selain
//! untuk mengukur teks, hanya dipakai di dalam `drawRect:`.

use notch_tail_core::components::painter::{Icon, Painter, Ruler};
use notch_tail_core::utils::drawing::{Font, Limit, Paint};
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBezierPath, NSColor, NSCompositingOperation, NSFont, NSFontWeightRegular,
    NSFontWeightSemibold, NSGradient, NSGradientDrawingOptions, NSGraphicsContext, NSTextAlignment,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize};

use crate::notch::geometry::{Point, Rect, Size};
use crate::utils::drawing::{
    Paragraph, color, draw_text, medium, native, rounded_fill, symbol, text_size,
};

pub struct Brush;

/// Nama ikonnya di SF Symbols.
fn name(icon: Icon) -> &'static str {
    match icon {
        Icon::Archive => "archivebox",
        Icon::Battery => "battery.100",
        Icon::Check => "checkmark",
        Icon::Clock => "clock",
        Icon::Close | Icon::CloseWindow => "xmark",
        Icon::Copy => "doc.on.doc",
        Icon::Cutout => "person.crop.rectangle",
        Icon::Delete => "trash",
        Icon::Download => "square.and.arrow.down",
        Icon::Edit => "pencil",
        Icon::Eye => "eye",
        Icon::Folder => "folder",
        Icon::Globe => "globe",
        Icon::Image => "photo",
        Icon::Info => "info.circle",
        Icon::Less => "minus",
        Icon::Link => "link",
        Icon::Lyrics => "quote.bubble",
        Icon::More => "plus",
        Icon::Move => "arrow.up.and.down.and.arrow.left.and.right",
        Icon::Music => "music.note",
        Icon::Open => "arrow.up.right.square",
        Icon::OpenWith => "square.grid.2x2",
        Icon::Overlay => "rectangle.on.rectangle",
        Icon::Pause => "pause.fill",
        Icon::Pdf => "doc.richtext",
        Icon::Pinyin => "textformat",
        Icon::Play => "play.fill",
        Icon::Power => "power",
        Icon::Quality => "slider.horizontal.3",
        Icon::Redo => "arrow.uturn.forward",
        Icon::Refresh => "arrow.clockwise",
        Icon::Rename => "character.cursor.ibeam",
        Icon::Resize => "arrow.up.left.and.arrow.down.right",
        Icon::Restart | Icon::Sync => "arrow.triangle.2.circlepath",
        Icon::Settings => "gearshape",
        Icon::Share => "square.and.arrow.up",
        Icon::Undo => "arrow.uturn.backward",
        Icon::Warning => "exclamationmark.triangle",
    }
}

/// Font antarmuka milik macOS. Semua angkanya sama lebar, supaya waktu yang berjalan tidak bergoyang.
pub fn font(font: Font) -> Retained<NSFont> {
    // SAFETY: konstanta AppKit.
    let (size, weight) = unsafe {
        match font {
            Font::Regular(size) | Font::Icon(size) => (size, NSFontWeightRegular),
            Font::Bold(size) => (size, NSFontWeightSemibold),
        }
    };
    NSFont::monospacedDigitSystemFontOfSize_weight(size, weight)
}

impl Ruler for Brush {
    fn measure(&self, text: &str, font: Font, limit: Limit) -> Size {
        let font = self::font(font);
        let NSSize { width, height } = text_size(text, &font);
        match limit {
            Limit::Nothing => Size::new(width, height),
            Limit::Cut(most) => Size::new(width.min(most), height),
            Limit::Wrap(most) => {
                let clear = color(Paint::gray(0.0, 0.0));
                let height = wrapped(text, &font, &clear).height(most);
                Size::new(width.min(most), height)
            }
        }
    }
}

fn wrapped<'a>(text: &'a str, font: &'a NSFont, color: &'a NSColor) -> Paragraph<'a> {
    Paragraph {
        text,
        font,
        color,
        alignment: NSTextAlignment::Left,
        lines: 0,
    }
}

impl Painter for Brush {
    fn rounded(&self, area: Rect, radius: f64, paint: Paint) {
        rounded_fill(native(area), radius, &color(paint));
    }

    fn bordered(&self, area: Rect, radius: f64, width: f64, paint: Paint) {
        // Garisnya digambar di kedua sisi jalurnya.
        let inset = width / 2.0;
        let area = NSRect::new(
            NSPoint::new(area.x + inset, area.y + inset),
            NSSize::new(area.width - width, area.height - width),
        );
        let radius = (radius - inset).max(0.0);
        let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, radius, radius);
        color(paint).setStroke();
        path.setLineWidth(width);
        path.stroke();
    }

    fn gradient(&self, area: Rect, radius: f64, (start, end): (Point, Point), paints: &[Paint]) {
        let colors: Vec<_> = paints.iter().map(|paint| color(*paint)).collect();
        let colors = NSArray::from_retained_slice(&colors);
        let Some(gradient) = NSGradient::initWithColors(NSGradient::alloc(), &colors) else {
            return;
        };
        let area = native(area);
        NSGraphicsContext::saveGraphicsState_class();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, radius, radius).addClip();
        gradient.drawFromPoint_toPoint_options(
            NSPoint::new(start.x, start.y),
            NSPoint::new(end.x, end.y),
            NSGradientDrawingOptions::DrawsBeforeStartingLocation
                | NSGradientDrawingOptions::DrawsAfterEndingLocation,
        );
        NSGraphicsContext::restoreGraphicsState_class();
    }

    fn write(&self, text: &str, font: Font, limit: Limit, at: Point, paint: Paint) {
        let (font, color) = (self::font(font), color(paint));
        let origin = NSPoint::new(at.x, at.y);
        let paragraph = wrapped(text, &font, &color);
        let (paragraph, size) = match limit {
            Limit::Nothing => return draw_text(text, &font, &color, origin),
            Limit::Cut(width) => {
                let height = text_size(text, &font).height.ceil();
                let paragraph = Paragraph {
                    lines: 1,
                    ..paragraph
                };
                (paragraph, NSSize::new(width, height))
            }
            Limit::Wrap(width) => (paragraph, NSSize::new(width, paragraph.height(width))),
        };
        paragraph.draw(NSRect::new(origin, size));
    }

    fn icon(&self, icon: Icon, size: f64, area: Rect, paint: Paint) {
        let image = symbol(name(icon), size, medium(), &color(paint));
        let size = image.size();
        let origin = NSPoint::new(
            area.x + (area.width - size.width) / 2.0,
            area.y + (area.height - size.height) / 2.0,
        );
        // SAFETY: tanpa petunjuk tambahan, jadi tidak ada isi kamus yang harus cocok.
        unsafe {
            image.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                NSRect::new(origin, size),
                NSRect::ZERO,
                NSCompositingOperation::SourceOver,
                1.0,
                true,
                None,
            );
        }
    }

    fn within(&self, area: Rect, draw: &mut dyn FnMut()) {
        NSGraphicsContext::saveGraphicsState_class();
        NSBezierPath::clipRect(native(area));
        draw();
        NSGraphicsContext::restoreGraphicsState_class();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::drawing::bitmap;
    use notch_tail_core::utils::drawing::WHITE;
    use objc2_app_kit::NSImage;
    use objc2_foundation::NSString;

    /// `symbol` berhenti bila namanya salah.
    #[test]
    fn every_icon_of_the_lyrics_editor_exists() {
        for icon in [
            Icon::Check,
            Icon::Delete,
            Icon::More,
            Icon::Pause,
            Icon::Play,
            Icon::Redo,
            Icon::Undo,
        ] {
            let name = NSString::from_str(name(icon));
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None);
            assert!(image.is_some(), "{icon:?}");
        }
    }

    #[test]
    fn long_texts_are_cut_or_wrapped() {
        let (text, font) = ("Lirik yang panjang sekali", Font::Regular(13.0));
        let whole = Brush.measure(text, font, Limit::Nothing);
        let cut = Brush.measure(text, font, Limit::Cut(60.0));
        assert_eq!((cut.width, cut.height), (60.0, whole.height));
        let wrapped = Brush.measure(text, font, Limit::Wrap(60.0));
        assert!(wrapped.width <= 60.0 && wrapped.height > 1.5 * whole.height);
    }

    #[test]
    fn drawing_outside_a_view_never_fails() {
        let area = Rect::new(2.0, 2.0, 40.0, 20.0);
        let image = bitmap(NSSize::new(44.0, 24.0), 1.0, || {
            Brush.within(area, &mut || {
                Brush.rounded(area, 4.0, WHITE);
                Brush.bordered(area, 4.0, 1.0, WHITE);
                let ends = (Point::new(0.0, 0.0), Point::new(40.0, 0.0));
                Brush.gradient(area, 4.0, ends, &[WHITE, WHITE]);
                Brush.write_centered("今天", Font::Bold(12.0), area, WHITE);
                Brush.icon(Icon::Play, 10.0, area, WHITE);
            });
        });
        assert!(image.is_some());
    }
}
