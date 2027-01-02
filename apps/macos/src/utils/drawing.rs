//! Menggambar teks, ikon, dan bentuk menjadi gambar.

use std::collections::HashSet;
use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSBezierPath, NSBitmapImageRep, NSColor, NSColorSpace, NSDeviceRGBColorSpace, NSFont,
    NSFontAttributeName, NSFontCharacterSetAttribute, NSFontDescriptor, NSFontFamilyAttribute,
    NSFontManager, NSFontTraitMask, NSFontWeight, NSFontWeightLight, NSFontWeightMedium,
    NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName, NSGraphicsContext,
    NSImage, NSImageSymbolConfiguration, NSLineBreakMode, NSMutableParagraphStyle,
    NSParagraphStyleAttributeName, NSStringDrawing, NSStringDrawingOptions,
    NSStringNSExtendedStringDrawing, NSTextAlignment,
};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGImage, CGPath};
use objc2_foundation::{
    NSArray, NSCharacterSet, NSDictionary, NSPoint, NSRect, NSSet, NSSize, NSString,
};

use crate::notch::geometry::Rect;
use crate::settings::page::{Family, HAN};
use crate::settings::{Color, Typeface, Weight};
use notch_tail_core::utils::drawing::Paint;

/// Font untuk menulis lirik. Font yang sudah dihapus diganti dengan font bawaan sistem.
pub fn font(typeface: &Typeface, size: f64) -> Retained<NSFont> {
    // Font bawaan memakai semibold, karena tebal yang sebenarnya terlalu berat untuk lirik. Angkanya
    // skala NSFontManager, dari 0 sampai 15.
    // SAFETY: konstanta AppKit.
    let (system, weight) = unsafe {
        match typeface.weight {
            Weight::Light => (NSFontWeightLight, 3),
            Weight::Regular => (NSFontWeightRegular, 5),
            Weight::Bold => (NSFontWeightSemibold, 9),
        }
    };
    let family = typeface.family.as_deref().zip(MainThreadMarker::new());
    let font = family.and_then(|(family, mtm)| {
        NSFontManager::sharedFontManager(mtm).fontWithFamily_traits_weight_size(
            &NSString::from_str(family),
            NSFontTraitMask::empty(),
            weight,
            size,
        )
    });
    font.unwrap_or_else(|| NSFont::systemFontOfSize_weight(size, system))
}

/// Semua font teks yang terpasang, menurut abjad. Huruf Mandarin di font yang tidak memilikinya
/// diambil dari font bawaan macOS.
pub fn families(mtm: MainThreadMarker) -> Vec<Family> {
    let han = NSString::from_str(&String::from_iter(HAN));
    let han = NSCharacterSet::characterSetWithCharactersInString(&han);
    // SAFETY: konstanta AppKit, dan nilai atribut itu memang NSCharacterSet.
    let (descriptor, key) = unsafe {
        let attribute = NSFontCharacterSetAttribute;
        let attributes = NSDictionary::from_slices(&[attribute], &[&**han as &AnyObject]);
        let descriptor = NSFontDescriptor::fontDescriptorWithFontAttributes(Some(&attributes));
        (descriptor, NSFontFamilyAttribute)
    };
    // Ditanyakan sekaligus ke daftar font milik macOS, tanpa membuka setiap filenya.
    let matching =
        descriptor.matchingFontDescriptorsWithMandatoryKeys(Some(&NSSet::from_slice(&[
            // SAFETY: konstanta AppKit.
            unsafe { NSFontCharacterSetAttribute },
        ])));
    let with_han: HashSet<String> = matching
        .iter()
        .filter_map(|font| font.objectForKey(key)?.downcast::<NSString>().ok())
        .map(|name| name.to_string())
        .collect();
    let names = NSFontManager::sharedFontManager(mtm).availableFontFamilies();
    let mut families: Vec<_> = names
        .iter()
        .map(|name| name.to_string())
        .map(|name| Family {
            han: with_han.contains(&name),
            name,
        })
        .collect();
    families.sort_by_key(|family| family.name.to_lowercase());
    families
}

/// Merah, hijau, dan birunya.
pub fn rgb(color: &NSColor) -> Color {
    let (mut red, mut green, mut blue, mut alpha) = (0.0, 0.0, 0.0, 0.0);
    let color = color
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
        .expect("warna dari color well dan warna aksen bisa diubah ke sRGB");
    // SAFETY: keempat pointer menunjuk variabel lokal.
    unsafe { color.getRed_green_blue_alpha(&mut red, &mut green, &mut blue, &mut alpha) };
    let [red, green, blue] = [red, green, blue].map(|value| (value * 255.0).round() as u8);
    Color(red, green, blue)
}

/// Warna dari `core`.
pub fn color(Paint { color, alpha }: Paint) -> Retained<NSColor> {
    let [red, green, blue] = color;
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
}

/// Letak dari `core`, untuk view yang koordinatnya dimulai dari kiri atas.
pub fn native(area: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(area.x, area.y),
        NSSize::new(area.width, area.height),
    )
}

/// Persegi bersudut bulat.
pub fn rounded(rect: NSRect, radius: f64) -> CFRetained<CGPath> {
    // SAFETY: transform kosong diperbolehkan, dan radiusnya kurang dari setengah sisi `rect`.
    unsafe {
        let radius = radius
            .min(rect.size.width / 2.0)
            .min(rect.size.height / 2.0);
        CGPath::with_rounded_rect(rect, radius, radius, ptr::null())
    }
}

/// Mengisi persegi bersudut bulat. Hanya di dalam `bitmap` atau `image`.
pub fn rounded_fill(rect: NSRect, radius: f64, color: &NSColor) {
    color.setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius).fill();
}

/// Gambar berukuran `size` poin yang isinya digambar oleh `draw`.
pub fn bitmap(size: NSSize, pixels: f64, draw: impl FnOnce()) -> Option<Retained<CGImage>> {
    // SAFETY: argumen bitmap sesuai dengan format RGBA 8 bit.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            (size.width * pixels).round() as isize,
            (size.height * pixels).round() as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    bitmap.setSize(size);
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(
        NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap).as_deref(),
    );
    draw();
    NSGraphicsContext::restoreGraphicsState_class();
    bitmap.CGImage()
}

/// Gambar yang digambar oleh `draw`, tajam di layar Retina.
pub fn image(size: NSSize, draw: impl FnOnce()) -> Retained<NSImage> {
    let bitmap = bitmap(size, 2.0, draw).expect("ukuran gambar tidak nol");
    NSImage::initWithCGImage_size(NSImage::alloc(), &bitmap, size)
}

fn attributes(
    font: &NSFont,
    color: Option<&NSColor>,
) -> Retained<NSDictionary<NSString, AnyObject>> {
    let clear = NSColor::clearColor();
    // SAFETY: konstanta AppKit.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font, color.unwrap_or(&clear)];
    NSDictionary::from_slices(&keys, &values)
}

pub fn text_size(text: &str, font: &NSFont) -> NSSize {
    // SAFETY: font dan warna sesuai dengan nama atributnya.
    unsafe { NSString::from_str(text).sizeWithAttributes(Some(&attributes(font, None))) }
}

/// Hanya di dalam `bitmap` atau `image`.
pub fn draw_text(text: &str, font: &NSFont, color: &NSColor, origin: NSPoint) {
    let attributes = attributes(font, Some(color));
    // SAFETY: font dan warna sesuai dengan nama atributnya.
    unsafe { NSString::from_str(text).drawAtPoint_withAttributes(origin, Some(&attributes)) };
}

/// Teks yang dipotong dengan elipsis bila tidak muat.
#[derive(Clone, Copy)]
pub struct Paragraph<'a> {
    pub text: &'a str,
    pub font: &'a NSFont,
    pub color: &'a NSColor,
    pub alignment: NSTextAlignment,
    /// 0 berarti sebanyak yang diperlukan.
    pub lines: usize,
}

impl Paragraph<'_> {
    fn attributes(self) -> Retained<NSDictionary<NSString, AnyObject>> {
        let style = NSMutableParagraphStyle::new();
        style.setAlignment(self.alignment);
        style.setLineBreakMode(if self.lines == 1 {
            NSLineBreakMode::ByTruncatingTail
        } else {
            NSLineBreakMode::ByWordWrapping
        });
        // SAFETY: konstanta AppKit.
        let keys = unsafe {
            [
                NSFontAttributeName,
                NSForegroundColorAttributeName,
                NSParagraphStyleAttributeName,
            ]
        };
        let values: [&AnyObject; 3] = [self.font, self.color, &style];
        NSDictionary::from_slices(&keys, &values)
    }

    fn options() -> NSStringDrawingOptions {
        NSStringDrawingOptions::UsesLineFragmentOrigin
            | NSStringDrawingOptions::TruncatesLastVisibleLine
    }

    /// Tinggi teks selebar `width`.
    pub fn height(self, width: f64) -> f64 {
        let line = text_size("X", self.font).height;
        let limit = match self.lines {
            0 => f64::MAX,
            lines => (lines as f64 * line).ceil(),
        };
        // SAFETY: nilainya sesuai dengan nama atributnya.
        let size = unsafe {
            NSString::from_str(self.text).boundingRectWithSize_options_attributes_context(
                NSSize::new(width, limit),
                Self::options(),
                Some(&self.attributes()),
                None,
            )
        };
        size.size.height.ceil().min(limit)
    }

    /// Hanya di dalam `bitmap` atau `image`.
    pub fn draw(self, rect: NSRect) {
        // SAFETY: nilainya sesuai dengan nama atributnya.
        unsafe {
            NSString::from_str(self.text).drawWithRect_options_attributes_context(
                rect,
                Self::options(),
                Some(&self.attributes()),
                None,
            );
        }
    }
}

/// Ikon SF Symbols berwarna `color`.
pub fn symbol(name: &str, size: f64, weight: NSFontWeight, color: &NSColor) -> Retained<NSImage> {
    let shape = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, weight);
    let color = if name == "repeat.1" {
        // Panahnya termasuk lapisan kedua, jadi ikut redup kalau warnanya bertingkat.
        NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_slice(&[color]))
    } else {
        NSImageSymbolConfiguration::configurationWithHierarchicalColor(color)
    };
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
        .and_then(|image| {
            image.imageWithSymbolConfiguration(&shape.configurationByApplyingConfiguration(&color))
        })
        .expect("nama ikon ada di SF Symbols")
}

/// Ketebalan font yang dipakai hampir semua teks di notch.
pub fn medium() -> NSFontWeight {
    // SAFETY: konstanta AppKit.
    unsafe { NSFontWeightMedium }
}
