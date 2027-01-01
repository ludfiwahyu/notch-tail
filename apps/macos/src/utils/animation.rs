//! Mengubah layer dengan animasi Core Animation.

use std::f64::consts::PI;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::CGAffineTransform;
use objc2_foundation::{NSNumber, NSObjectNSKeyValueCoding, NSString, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CALayer, CAMediaTiming, CASpringAnimation, CATransaction,
    kCAFillModeBackwards,
};

/// Pegas dengan parameter yang sama seperti `Animation.spring` di SwiftUI.
#[derive(Clone, Copy)]
pub struct Spring {
    response: f64,
    damping: f64,
}

// Tiga pegas untuk bentuk notch, dan satu yang tidak memantul untuk isinya.
pub const OPENING: Spring = Spring::new(0.42, 0.8);
pub const CLOSING: Spring = Spring::new(0.45, 1.0);
pub const RESIZING: Spring = Spring::new(0.38, 0.8);
pub const SMOOTH: Spring = Spring::new(0.35, 1.0);

impl Spring {
    const fn new(response: f64, damping: f64) -> Self {
        Self { response, damping }
    }

    pub fn animation(self, key: &str) -> Retained<CASpringAnimation> {
        let animation = CASpringAnimation::animationWithKeyPath(Some(&NSString::from_str(key)));
        let frequency = 2.0 * PI / self.response;
        animation.setMass(1.0);
        animation.setStiffness(frequency * frequency);
        animation.setDamping(2.0 * self.damping * frequency);
        animation.setDuration(animation.settlingDuration());
        animation
    }
}

/// Isi yang menghilang lenyap secepat ini, dan isi penggantinya baru muncul setelahnya. Dengan begitu
/// dua isi di tempat yang sama tidak pernah tampil bertumpuk.
const VANISH: Duration = Duration::from_millis(100);
const APPEAR: Duration = Duration::from_millis(250);

/// Pengguna meminta gerakan seminimal mungkin di System Settings.
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Mengubah layer dengan animasi selama `duration`, atau seketika.
pub fn change(duration: Option<Duration>, changes: impl FnOnce()) {
    CATransaction::begin();
    match duration {
        Some(duration) => CATransaction::setAnimationDuration(duration.as_secs_f64()),
        None => CATransaction::setDisableActions(true),
    }
    changes();
    CATransaction::commit();
}

/// Menjalankan `changes`, lalu menggerakkan setiap properti di `keys` dari yang terlihat sekarang ke
/// nilai barunya. Gerakan yang belum selesai diteruskan dari tempatnya. Tanpa pegas perubahannya
/// seketika.
pub fn animate(layer: &CALayer, keys: &[&str], spring: Option<Spring>, changes: impl FnOnce()) {
    // SAFETY: salinan layer ini hanya dibaca, dan semua key adalah properti layer.
    let visible: Vec<_> = unsafe {
        let shown = layer.presentationLayer();
        let shown = shown.as_deref().unwrap_or(layer);
        keys.iter()
            .map(|key| shown.valueForKeyPath(&NSString::from_str(key)))
            .collect()
    };
    change(None, changes);
    for (key, value) in keys.iter().zip(visible) {
        let name = NSString::from_str(key);
        let Some(spring) = spring else {
            layer.removeAnimationForKey(&name);
            continue;
        };
        let animation = spring.animation(key);
        // SAFETY: nilainya dibaca dari properti yang sama.
        unsafe { animation.setFromValue(value.as_deref()) };
        layer.addAnimation_forKey(&animation, Some(&name));
    }
}

/// Memunculkan atau menghilangkan layer. `changes` mengubah kepekatannya.
pub fn fade(layer: &CALayer, visible: bool, animated: bool, changes: impl FnOnce()) {
    let delay = if visible { VANISH } else { Duration::ZERO };
    fade_after(layer, delay, visible, animated, changes);
}

/// Sama seperti `fade`, dengan jeda pilihan sendiri.
pub fn fade_after(
    layer: &CALayer,
    delay: Duration,
    visible: bool,
    animated: bool,
    changes: impl FnOnce(),
) {
    // SAFETY: salinan layer ini hanya dibaca.
    let shown = unsafe { layer.presentationLayer() };
    let from = shown.as_deref().unwrap_or(layer).opacity();
    change(None, changes);
    let key = ns_string!("opacity");
    if !animated {
        layer.removeAnimationForKey(key);
        return;
    }
    let animation = CABasicAnimation::animationWithKeyPath(Some(key));
    // SAFETY: `opacity` memang berupa angka, dan modenya konstanta Core Animation.
    unsafe {
        animation.setFromValue(Some(&NSNumber::new_f32(from)));
        animation.setFillMode(kCAFillModeBackwards);
    }
    let now = layer.convertTime_fromLayer(CACurrentMediaTime(), None);
    animation.setBeginTime(now + delay.as_secs_f64());
    let duration = if visible { APPEAR } else { VANISH };
    animation.setDuration(duration.as_secs_f64());
    layer.addAnimation_forKey(&animation, Some(key));
}

pub fn scaling(scale: f64) -> CGAffineTransform {
    CGAffineTransform {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: scale,
        tx: 0.0,
        ty: 0.0,
    }
}
