//! Nilai yang bergerak ke tujuannya. Setiap gambar menghitung ulang nilainya dari waktu.

use std::f64::consts::PI;
use std::time::{Duration, Instant};

use notch_tail_core::notch::geometry::{Point, Rect, Segment};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

/// Pegas dengan parameter yang sama seperti di macOS.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    response: f64,
    damping: f64,
}

// Tiga pegas untuk bentuk notch, dan satu yang tidak memantul untuk isinya.
pub const OPENING: Spring = Spring::new(0.42, 0.8);
pub const CLOSING: Spring = Spring::new(0.45, 1.0);
pub const RESIZING: Spring = Spring::new(0.38, 0.8);
pub const SMOOTH: Spring = Spring::new(0.35, 1.0);

/// Sisa jarak yang sudah tidak terlihat.
const SETTLED: f64 = 0.001;

/// Isi yang menghilang lenyap secepat ini, dan isi penggantinya baru muncul setelahnya. Dengan begitu
/// dua isi di tempat yang sama tidak pernah tampil bertumpuk.
const VANISH: Duration = Duration::from_millis(100);
const APPEAR: Duration = Duration::from_millis(250);

impl Spring {
    const fn new(response: f64, damping: f64) -> Self {
        Self { response, damping }
    }

    fn frequency(self) -> f64 {
        2.0 * PI / self.response
    }

    /// Sisa jarak ke tujuan: 1 di awal, lalu mendekati 0. Negatif saat pegasnya memantul.
    fn remaining(self, seconds: f64) -> f64 {
        let (frequency, damping) = (self.frequency(), self.damping);
        let decay = (-damping * frequency * seconds).exp();
        if damping >= 1.0 {
            return decay * (1.0 + frequency * seconds);
        }
        let bounce = (1.0 - damping * damping).sqrt();
        let angle = frequency * bounce * seconds;
        decay * (angle.cos() + damping / bounce * angle.sin())
    }

    fn duration(self) -> Duration {
        // Redaman kritis butuh sedikit lebih lama karena suku `1 + frequency * seconds`.
        let seconds = -SETTLED.ln() / (self.damping * self.frequency());
        Duration::from_secs_f64(1.4 * seconds)
    }
}

/// Cara sebuah nilai sampai ke tujuannya.
#[derive(Clone, Copy, Debug)]
pub enum Curve {
    Jump,
    Spring(Spring),
    /// Mulai dan berhenti perlahan.
    Ease(Duration),
    /// Kecepatannya tetap, dimulai setelah jeda.
    Linear {
        delay: Duration,
        duration: Duration,
    },
}

impl Curve {
    /// Memunculkan atau menghilangkan sesuatu.
    pub fn fade(visible: bool) -> Self {
        Self::fade_after(if visible { VANISH } else { Duration::ZERO }, visible)
    }

    /// Sama seperti `fade`, dengan jeda pilihan sendiri.
    pub fn fade_after(delay: Duration, visible: bool) -> Self {
        let duration = if visible { APPEAR } else { VANISH };
        Self::Linear { delay, duration }
    }

    /// Seketika bila gerakannya dimatikan.
    pub fn when(self, animated: bool) -> Self {
        if animated { self } else { Self::Jump }
    }

    fn remaining(self, elapsed: Duration) -> f64 {
        let fraction = |elapsed: Duration, duration: Duration| {
            (elapsed.as_secs_f64() / duration.as_secs_f64()).min(1.0)
        };
        match self {
            Self::Jump => 0.0,
            _ if elapsed >= self.duration() => 0.0,
            Self::Spring(spring) => spring.remaining(elapsed.as_secs_f64()),
            Self::Ease(duration) => {
                let t = fraction(elapsed, duration);
                1.0 - t * t * (3.0 - 2.0 * t)
            }
            Self::Linear { delay, duration } => {
                1.0 - fraction(elapsed.saturating_sub(delay), duration)
            }
        }
    }

    fn duration(self) -> Duration {
        match self {
            Self::Jump => Duration::ZERO,
            Self::Spring(spring) => spring.duration(),
            Self::Ease(duration) => duration,
            Self::Linear { delay, duration } => delay + duration,
        }
    }
}

/// Nilai yang bisa berada di antara dua nilai lain.
pub trait Mix: Copy + PartialEq {
    /// `to` bila `rest` 0, `from` bila `rest` 1.
    fn mix(from: Self, to: Self, rest: f64) -> Self;
}

impl Mix for f64 {
    fn mix(from: Self, to: Self, rest: f64) -> Self {
        to + (from - to) * rest
    }
}

impl Mix for Point {
    fn mix(from: Self, to: Self, rest: f64) -> Self {
        Self::new(f64::mix(from.x, to.x, rest), f64::mix(from.y, to.y, rest))
    }
}

impl Mix for Rect {
    fn mix(from: Self, to: Self, rest: f64) -> Self {
        Self::new(
            f64::mix(from.x, to.x, rest),
            f64::mix(from.y, to.y, rest),
            f64::mix(from.width, to.width, rest).max(0.0),
            f64::mix(from.height, to.height, rest).max(0.0),
        )
    }
}

impl Mix for Segment {
    fn mix(from: Self, to: Self, rest: f64) -> Self {
        let point = |from, to| Point::mix(from, to, rest);
        match (from, to) {
            (Self::Move(from), Self::Move(to)) => Self::Move(point(from, to)),
            (Self::Line(from), Self::Line(to)) => Self::Line(point(from, to)),
            (
                Self::Curve { control, to: end },
                Self::Curve {
                    control: new_control,
                    to: new_end,
                },
            ) => Self::Curve {
                control: point(control, new_control),
                to: point(end, new_end),
            },
            // Susunan bagian garis tepi notch selalu sama.
            _ => to,
        }
    }
}

impl<T: Mix, const N: usize> Mix for [T; N] {
    fn mix(from: Self, to: Self, rest: f64) -> Self {
        std::array::from_fn(|index| T::mix(from[index], to[index], rest))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Animated<T> {
    from: T,
    to: T,
    curve: Curve,
    since: Instant,
}

impl<T: Mix> Animated<T> {
    pub fn new(value: T, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            curve: Curve::Jump,
            since: now,
        }
    }

    pub fn at(&self, now: Instant) -> T {
        let rest = self.curve.remaining(now - self.since);
        T::mix(self.from, self.to, rest)
    }

    /// Nilai setelah gerakannya selesai.
    pub fn target(&self) -> T {
        self.to
    }

    /// Gerakan yang belum selesai diteruskan dari tempatnya.
    pub fn go(&mut self, to: T, curve: Curve, now: Instant) {
        if self.to != to {
            *self = Self {
                from: self.at(now),
                to,
                curve,
                since: now,
            };
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.from != self.to && now - self.since < self.curve.duration()
    }
}

/// Pengguna mematikan efek animasi di Settings.
pub fn reduce_motion() -> bool {
    let mut animated = BOOL::from(true);
    // SAFETY: SPI_GETCLIENTAREAANIMATION menulis satu BOOL ke alamat itu.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && !animated.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use notch_tail_core::notch::geometry::{Below, Layout, Sides, Size};

    #[test]
    fn a_spring_settles_on_its_target() {
        let start = Instant::now();
        for spring in [OPENING, CLOSING, RESIZING, SMOOTH] {
            let mut value = Animated::new(10.0, start);
            value.go(20.0, Curve::Spring(spring), start);
            assert_eq!(value.at(start), 10.0);
            assert!(value.is_moving(start));
            let end = start + spring.duration();
            assert!(!value.is_moving(end));
            assert_eq!(value.at(end), 20.0);
            let just_before = end - Duration::from_millis(1);
            let jump = (value.at(just_before) - 20.0).abs();
            assert!(jump < 0.02, "{spring:?} melompat {jump} di akhir");
        }
    }

    #[test]
    fn only_bouncy_springs_pass_their_target() {
        let highest = |spring: Spring| {
            let steps = (0..1000).map(|step| 1.0 - spring.remaining(f64::from(step) / 1000.0));
            steps.fold(0.0, f64::max)
        };
        assert!(highest(OPENING) > 1.005);
        assert!(highest(CLOSING) <= 1.0);
    }

    #[test]
    fn an_interrupted_move_continues_from_where_it_is() {
        let start = Instant::now();
        let mut value = Animated::new(0.0, start);
        value.go(100.0, Curve::Spring(SMOOTH), start);
        let middle = start + Duration::from_millis(80);
        let here = value.at(middle);
        assert!(here > 0.0 && here < 100.0);
        value.go(0.0, Curve::Spring(CLOSING), middle);
        assert_eq!(value.at(middle), here);
    }

    #[test]
    fn content_appears_only_after_the_old_one_is_gone() {
        let start = Instant::now();
        let mut shown = Animated::new(0.0, start);
        shown.go(1.0, Curve::fade(true), start);
        assert_eq!(shown.at(start + VANISH), 0.0);
        assert_eq!(shown.at(start + VANISH + APPEAR), 1.0);
    }

    #[test]
    fn outlines_change_part_by_part() {
        let notch = Size::new(185.0, 32.0);
        let small = Layout::closed(notch, Sides::Empty, Below::Nothing).outline();
        let large = Layout::closed(notch, Sides::Song, Below::Row).outline();
        assert_eq!(Mix::mix(small, large, 1.0), small);
        assert_eq!(Mix::mix(small, large, 0.0), large);
        assert_ne!(Mix::mix(small, large, 0.5), small);
    }
}
