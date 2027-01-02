//! Wajah kecil yang berkedip di samping notch selama tidak ada lagu. Titik asalnya di tengah wajah,
//! dan y bertambah ke bawah.

use std::time::Duration;

use super::geometry::{Point, Rect, Size};

pub const SIZE: Size = Size::new(24.0, 20.0);
const EYE: f64 = 4.0;
/// Jarak mata dari tengah wajah.
const EYE_DISTANCE: f64 = 7.0;
const EYE_HEIGHT: f64 = 6.0;
const NOSE: Size = Size::new(3.0, 4.0);
const NOSE_HEIGHT: f64 = 1.0;
const MOUTH: Size = Size::new(14.0, 6.0);
const MOUTH_DEPTH: f64 = 3.0;
pub const MOUTH_STROKE: f64 = 2.0;

pub const BLINK_INTERVAL: Duration = Duration::from_secs(3);
pub const BLINK_DURATION: Duration = Duration::from_millis(200);
/// Tinggi mata di tengah kedipan, dibandingkan dengan mata yang terbuka.
pub const BLINK_HEIGHT: f64 = 0.25;

/// Kedua mata saat terbuka.
pub fn eyes() -> [Rect; 2] {
    [-1.0, 1.0].map(|side| {
        let left = side * EYE_DISTANCE - EYE / 2.0;
        Rect::new(left, -EYE_HEIGHT - EYE / 2.0, EYE, EYE)
    })
}

pub fn nose() -> Rect {
    let top = -NOSE_HEIGHT - NOSE.height / 2.0;
    Rect::new(-NOSE.width / 2.0, top, NOSE.width, NOSE.height)
}

/// Mulutnya: ujung kiri, titik kendali lengkungannya, dan ujung kanan.
pub fn mouth() -> [Point; 3] {
    let half = MOUTH.width / 2.0;
    [
        Point::new(-half, MOUTH_DEPTH),
        Point::new(0.0, MOUTH_DEPTH + MOUTH.height),
        Point::new(half, MOUTH_DEPTH),
    ]
}

/// Tinggi mata dibandingkan dengan mata yang terbuka.
pub fn blink(elapsed: Duration) -> f64 {
    let Some(blinking) = since_blink(elapsed) else {
        return 1.0;
    };
    // Menutup di paruh pertama, membuka lagi di paruh kedua.
    let half = BLINK_DURATION.as_secs_f64() / 2.0;
    let open = (blinking.as_secs_f64() - half).abs() / half;
    BLINK_HEIGHT + (1.0 - BLINK_HEIGHT) * open
}

/// Kapan kedipan berikutnya. Nol bila sedang berkedip.
pub fn rest(elapsed: Duration) -> Duration {
    (BLINK_INTERVAL - BLINK_DURATION).saturating_sub(phase(elapsed))
}

fn since_blink(elapsed: Duration) -> Option<Duration> {
    phase(elapsed).checked_sub(BLINK_INTERVAL - BLINK_DURATION)
}

fn phase(elapsed: Duration) -> Duration {
    Duration::from_secs_f64(elapsed.as_secs_f64() % BLINK_INTERVAL.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_fits_and_is_symmetric() {
        let [left, right] = eyes();
        assert_eq!(left.x, -right.x - right.width);
        let half = SIZE.height / 2.0;
        assert!(left.y >= -half && left.x >= -SIZE.width / 2.0);
        let [start, _, end] = mouth();
        assert_eq!(start.x, -end.x);
        assert!(nose().y > left.y && start.y > nose().y + nose().height);
        assert!(MOUTH_DEPTH + MOUTH.height / 2.0 + MOUTH_STROKE / 2.0 <= half);
    }

    #[test]
    fn eyes_close_for_a_moment_every_few_seconds() {
        let at = |ms| blink(Duration::from_millis(ms));
        assert_eq!(at(0), 1.0);
        assert_eq!(at(2_799), 1.0);
        assert!((at(2_900) - BLINK_HEIGHT).abs() < 0.01);
        assert!((at(5_900) - BLINK_HEIGHT).abs() < 0.01);
        assert_eq!(rest(Duration::from_millis(800)), Duration::from_secs(2));
        assert_eq!(rest(Duration::from_millis(2_900)), Duration::ZERO);
    }
}
