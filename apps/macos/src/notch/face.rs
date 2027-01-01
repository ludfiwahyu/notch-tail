//! Wajah kecil yang berkedip di samping notch selama tidak ada lagu.

use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use objc2_core_graphics::CGMutablePath;
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, ns_string};
use objc2_quartz_core::{
    CAKeyframeAnimation, CALayer, CAMediaTiming, CAShapeLayer, kCALineCapRound,
};

use notch_tail_core::notch::face::{
    BLINK_DURATION, BLINK_HEIGHT, BLINK_INTERVAL, MOUTH_STROKE, SIZE, eyes, mouth, nose,
};

use crate::notch::geometry::{Point, Rect};

pub fn new() -> Retained<CALayer> {
    let face = CALayer::new();
    let size = NSSize::new(SIZE.width, SIZE.height);
    face.setBounds(NSRect::new(NSPoint::ZERO, size));
    let white = NSColor::whiteColor().CGColor();
    let part = |rect: Rect| {
        let (part, size) = (CALayer::new(), NSSize::new(rect.width, rect.height));
        part.setBounds(NSRect::new(NSPoint::ZERO, size));
        let center = Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        part.setPosition(in_face(center));
        part.setCornerRadius(size.width.min(size.height) / 2.0);
        part.setBackgroundColor(Some(&white));
        face.addSublayer(&part);
        part
    };
    for eye in eyes().map(&part) {
        eye.addAnimation_forKey(&blinking(), Some(ns_string!("blink")));
    }
    part(nose());

    let [start, control, end] = mouth().map(in_face);
    let mouth = CAShapeLayer::new();
    let path = CGMutablePath::new();
    let shape = Some(&*path);
    // SAFETY: transform kosong diperbolehkan.
    unsafe {
        let none = std::ptr::null();
        CGMutablePath::move_to_point(shape, none, start.x, start.y);
        CGMutablePath::add_quad_curve_to_point(shape, none, control.x, control.y, end.x, end.y);
    }
    mouth.setPath(Some(&path));
    mouth.setFillColor(None);
    mouth.setStrokeColor(Some(&white));
    mouth.setLineWidth(MOUTH_STROKE);
    // SAFETY: konstanta Core Animation.
    mouth.setLineCap(unsafe { kCALineCapRound });
    face.addSublayer(&mouth);
    face.setOpacity(0.0);
    face
}

/// Titik di wajah, yang y-nya bertambah ke atas di layer ini.
fn in_face(point: Point) -> NSPoint {
    NSPoint::new(SIZE.width / 2.0 + point.x, SIZE.height / 2.0 - point.y)
}

fn blinking() -> Retained<CAKeyframeAnimation> {
    let animation =
        CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("transform.scale.y")));
    let numbers = |values: [f64; 4]| NSArray::from_retained_slice(&values.map(NSNumber::new_f64));
    let interval = BLINK_INTERVAL.as_secs_f64();
    let start = 1.0 - BLINK_DURATION.as_secs_f64() / interval;
    let values = numbers([1.0, 1.0, BLINK_HEIGHT, 1.0]);
    // SAFETY: `transform.scale.y` memang berupa angka.
    unsafe { animation.setValues(Some(values.cast_unchecked())) };
    animation.setKeyTimes(Some(&numbers([0.0, start, (1.0 + start) / 2.0, 1.0])));
    animation.setDuration(interval);
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    animation
}
