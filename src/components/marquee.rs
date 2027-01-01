//! Teks satu baris yang bergulir bila tidak muat.

use std::cell::{Cell, RefCell};

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSFont, NSLineBreakMode, NSTextField, NSView};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, NSString, ns_string};
use objc2_quartz_core::{CAKeyframeAnimation, CAMediaTiming};

/// Jarak antara akhir teks dan awal ulangannya.
const GAP: f64 = 20.0;
/// Diam sebentar sebelum setiap putaran.
const DELAY_SECONDS: f64 = 3.0;
const POINTS_PER_SECOND: f64 = 30.0;

pub struct Marquee {
    /// Memotong teks yang keluar.
    window: Retained<NSView>,
    strip: Retained<NSView>,
    /// Teks dan ulangannya.
    fields: [Retained<NSTextField>; 2],
    text: RefCell<String>,
    still: Cell<bool>,
}

impl Marquee {
    pub fn new(parent: &NSView, font: &NSFont, color: &NSColor) -> Self {
        let mtm = parent.mtm();
        let (window, strip) = (NSView::new(mtm), NSView::new(mtm));
        window.setClipsToBounds(true);
        strip.setWantsLayer(true);
        let fields = [(); 2].map(|()| {
            let field = NSTextField::labelWithString(&NSString::new(), mtm);
            field.setFont(Some(font));
            field.setTextColor(Some(color));
            strip.addSubview(&field);
            field
        });
        // Ulangannya hanya hiasan.
        fields[1].setHidden(true);
        objc2_app_kit::NSAccessibility::setAccessibilityElement(&*fields[1], false);
        window.addSubview(&strip);
        parent.addSubview(&window);
        Self {
            window,
            strip,
            fields,
            text: RefCell::default(),
            still: Cell::default(),
        }
    }

    pub fn place(&self, frame: NSRect) {
        self.window.setFrame(frame);
        self.arrange();
    }

    pub fn set_color(&self, color: &NSColor) {
        for field in &self.fields {
            field.setTextColor(Some(color));
        }
    }

    /// `still` memotong teks yang panjang dengan elipsis, tanpa menggulirnya.
    pub fn set(&self, text: &str, still: bool) {
        if *self.text.borrow() == text && self.still.get() == still {
            return;
        }
        self.text.replace(text.to_string());
        self.still.set(still);
        let string = NSString::from_str(text);
        for field in &self.fields {
            field.setStringValue(&string);
        }
        self.window.setToolTip(Some(&string));
        self.arrange();
    }

    fn arrange(&self) {
        let [first, second] = &self.fields;
        let available = self.window.frame().size;
        first.setLineBreakMode(NSLineBreakMode::ByClipping);
        let size = first.fittingSize();
        let overflows = size.width > available.width;
        let rolls = overflows && !self.still.get();
        let width = if overflows && !rolls {
            first.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            available.width
        } else {
            size.width
        };
        let y = (available.height - size.height) / 2.0;
        let place = |field: &NSTextField, x| {
            let size = NSSize::new(width, size.height);
            field.setFrame(NSRect::new(NSPoint::new(x, y), size));
        };
        place(first, 0.0);
        place(second, width + GAP);
        second.setHidden(!rolls);
        let length = NSSize::new(2.0 * width + GAP, available.height);
        self.strip.setFrame(NSRect::new(NSPoint::ZERO, length));
        let Some(layer) = self.strip.layer() else {
            return;
        };
        let key = ns_string!("roll");
        if rolls {
            layer.addAnimation_forKey(&rolling(width + GAP), Some(key));
        } else {
            layer.removeAnimationForKey(key);
        }
    }
}

fn rolling(distance: f64) -> Retained<CAKeyframeAnimation> {
    let seconds = distance / POINTS_PER_SECOND;
    let total = DELAY_SECONDS + seconds;
    let numbers = |values: [f64; 3]| NSArray::from_retained_slice(&values.map(NSNumber::new_f64));
    let animation =
        CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("transform.translation.x")));
    let values = numbers([0.0, 0.0, -distance]);
    // SAFETY: `transform.translation.x` memang berupa angka.
    unsafe { animation.setValues(Some(values.cast_unchecked())) };
    animation.setKeyTimes(Some(&numbers([0.0, DELAY_SECONDS / total, 1.0])));
    animation.setDuration(total);
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    animation
}
