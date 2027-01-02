//! Batang-batang yang bergerak selama lagu diputar.
//!
//! Tingginya acak semu dan berulang, bukan dihitung dari suara. Seluruh gerakannya diserahkan
//! sekaligus ke Core Animation, jadi aplikasi ini tidak ikut bekerja selama batangnya bergerak.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, ns_string};
use objc2_quartz_core::{CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming};

use crate::utils::animation::{change, scaling};

const BAR_WIDTH: f64 = 2.0;
const HEIGHT: f64 = 12.0;
/// Tinggi batang saat diam, dibanding tinggi penuhnya.
const REST: f64 = 0.35;
const STEP_SECONDS: f64 = 0.3;
/// Tinggi setiap batang dari waktu ke waktu.
const PATTERN: [[f64; 8]; 4] = [
    [0.45, 0.90, 0.60, 0.75, 0.35, 1.00, 0.55, 0.80],
    [1.00, 0.50, 0.85, 0.40, 0.95, 0.65, 0.35, 0.70],
    [0.60, 0.80, 0.35, 1.00, 0.70, 0.45, 0.90, 0.50],
    [0.35, 0.65, 0.95, 0.55, 0.80, 0.40, 0.75, 1.00],
];

pub struct Visualizer {
    pub layer: Retained<CALayer>,
    bars: [Retained<CALayer>; PATTERN.len()],
    motion: Cell<Motion>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Motion {
    #[default]
    Resting,
    Moving,
    /// Tinggi yang berbeda-beda tanpa gerakan, untuk Reduce Motion.
    Still,
}

impl Visualizer {
    pub fn new() -> Self {
        let layer = CALayer::new();
        // Jarak antar batang sama dengan lebarnya.
        let width = (2 * PATTERN.len() - 1) as f64 * BAR_WIDTH;
        layer.setBounds(NSRect::new(NSPoint::ZERO, NSSize::new(width, HEIGHT)));
        let bars = std::array::from_fn(|index| {
            let bar = CALayer::new();
            let size = NSSize::new(BAR_WIDTH, HEIGHT);
            bar.setBounds(NSRect::new(NSPoint::ZERO, size));
            let x = (2 * index) as f64 * BAR_WIDTH + BAR_WIDTH / 2.0;
            bar.setPosition(NSPoint::new(x, HEIGHT / 2.0));
            bar.setCornerRadius(BAR_WIDTH / 2.0);
            bar.setAffineTransform(scaling_y(REST));
            layer.addSublayer(&bar);
            bar
        });
        Self {
            layer,
            bars,
            motion: Cell::default(),
        }
    }

    pub fn set_color(&self, color: &CGColor) {
        change(None, || {
            for bar in &self.bars {
                bar.setBackgroundColor(Some(color));
            }
        });
    }

    /// Dipanggil tiap tick.
    pub fn set_playing(&self, playing: bool, reduce_motion: bool) {
        let motion = match (playing, reduce_motion) {
            (false, _) => Motion::Resting,
            (true, false) => Motion::Moving,
            (true, true) => Motion::Still,
        };
        if self.motion.replace(motion) == motion {
            return;
        }
        for (bar, heights) in self.bars.iter().zip(PATTERN) {
            let height = if motion == Motion::Still {
                heights[0]
            } else {
                REST
            };
            change(None, || bar.setAffineTransform(scaling_y(height)));
            let key = ns_string!("height");
            if motion == Motion::Moving {
                bar.addAnimation_forKey(&movement(heights), Some(key));
            } else {
                bar.removeAnimationForKey(key);
            }
        }
    }
}

fn movement(heights: [f64; 8]) -> Retained<CAKeyframeAnimation> {
    let animation =
        CAKeyframeAnimation::animationWithKeyPath(Some(ns_string!("transform.scale.y")));
    // Kembali ke awal, supaya sambungan antar putaran tidak terlihat.
    let values: Vec<_> = heights
        .iter()
        .chain(&heights[..1])
        .map(|&height| NSNumber::new_f64(height))
        .collect();
    let values = NSArray::from_retained_slice(&values);
    // SAFETY: `transform.scale.y` memang berupa angka.
    unsafe { animation.setValues(Some(values.cast_unchecked())) };
    animation.setDuration(STEP_SECONDS * heights.len() as f64);
    animation.setRepeatCount(f32::INFINITY);
    animation.setRemovedOnCompletion(false);
    animation.setPreferredFrameRateRange(CAFrameRateRange {
        minimum: 24.0,
        maximum: 24.0,
        preferred: 24.0,
    });
    animation
}

fn scaling_y(height: f64) -> objc2_core_foundation::CGAffineTransform {
    objc2_core_foundation::CGAffineTransform {
        a: 1.0,
        ..scaling(height)
    }
}
