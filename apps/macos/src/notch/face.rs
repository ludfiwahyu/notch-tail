//! Wajah kecil yang berkedip di samping notch selama tidak ada lagu.

use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, ns_string};
use objc2_quartz_core::{
    CAKeyframeAnimation, CALayer, CAMediaTiming, CAShapeLayer, kCALineCapRound,
};

const SIZE: NSSize = NSSize::new(24.0, 20.0);
const EYE: f64 = 4.0;
/// Jarak mata dari tengah wajah.
const EYE_DISTANCE: f64 = 7.0;
const NOSE: NSSize = NSSize::new(3.0, 4.0);
const MOUTH: NSSize = NSSize::new(14.0, 6.0);
const BLINK_INTERVAL: f64 = 3.0;
const BLINK_SECONDS: f64 = 0.2;

pub fn new() -> Retained<CALayer> {
    let face = CALayer::new();
    face.setBounds(NSRect::new(NSPoint::ZERO, SIZE));
    let white = NSColor::whiteColor().CGColor();
    let middle = SIZE.width / 2.0;
    let part = |center: NSPoint, size: NSSize| {
        let part = CALayer::new();
        part.setBounds(NSRect::new(NSPoint::ZERO, size));
        part.setPosition(center);
        part.setCornerRadius(size.width.min(size.height) / 2.0);
        part.setBackgroundColor(Some(&white));
        face.addSublayer(&part);
        part
    };
    for side in [-1.0, 1.0] {
        let center = NSPoint::new(middle + side * EYE_DISTANCE, SIZE.height - 4.0);
        let eye = part(center, NSSize::new(EYE, EYE));
        eye.addAnimation_forKey(&blinking(), Some(ns_string!("blink")));
    }
    part(NSPoint::new(middle, SIZE.height - 9.0), NOSE);

    let mouth = CAShapeLayer::new();
    let path = CGMutablePath::new();
    let shape = Some(&*path);
    let (left, right, top) = (middle - MOUTH.width / 2.0, middle + MOUTH.width / 2.0, 7.0);
    // SAFETY: transform kosong diperbolehkan.
    unsafe {
        let none = std::ptr::null();
        CGMutablePath::move_to_point(shape, none, left, top);
        CGMutablePath::add_quad_curve_to_point(shape, none, middle, top - MOUTH.height, right, top);
    }
    mouth.setPath(Some(&path));
    mouth.setFillColor(None);
    mouth.setStrokeColor(Some(&white));
    mouth.setLineWidth(2.0);
    // SAFETY: konstanta Core Animation.
    mouth.setLineCap(unsafe { kCALineCapRound });
    face.addSublayer(&mouth);
    face.setOpacity(0.0);
    face
}

fn blinking() -> Retained<CAKeyframeAnimation> {
    let animation =
        CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("transform.scale.y")));
    let numbers = |values: [f64; 4]| NSArray::from_retained_slice(&values.map(NSNumber::new_f64));
    let start = 1.0 - BLINK_SECONDS / BLINK_INTERVAL;
    let values = numbers([1.0, 1.0, 0.25, 1.0]);
    // SAFETY: `transform.scale.y` memang berupa angka.
    unsafe { animation.setValues(Some(values.cast_unchecked())) };
    animation.setKeyTimes(Some(&numbers([0.0, start, (1.0 + start) / 2.0, 1.0])));
    animation.setDuration(BLINK_INTERVAL);
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    animation
}
