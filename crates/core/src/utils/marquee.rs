//! Teks satu baris yang bergulir bila tidak muat. Ulangannya menyusul di belakangnya, jadi putarannya
//! tidak pernah terlihat melompat.

use std::time::Duration;

/// Jarak antara akhir teks dan awal ulangannya.
pub const GAP: f64 = 20.0;
/// Diam sebentar sebelum setiap putaran.
pub const DELAY: Duration = Duration::from_secs(3);
const POINTS_PER_SECOND: f64 = 30.0;

/// Jarak satu putaran untuk teks selebar `text`. `None` bila muat di `room`.
pub fn distance(text: f64, room: f64) -> Option<f64> {
    (text > room).then_some(text + GAP)
}

/// Lama satu putaran, termasuk diamnya.
pub fn turn(distance: f64) -> Duration {
    DELAY + Duration::from_secs_f64(distance / POINTS_PER_SECOND)
}

/// Seberapa jauh teksnya sudah bergeser ke kiri.
pub fn offset(distance: f64, elapsed: Duration) -> f64 {
    let elapsed = elapsed.as_secs_f64() % turn(distance).as_secs_f64();
    (elapsed - DELAY.as_secs_f64()).max(0.0) * POINTS_PER_SECOND
}

/// Kapan teksnya mulai bergerak lagi. Nol bila sedang bergerak.
pub fn rest(distance: f64, elapsed: Duration) -> Duration {
    let elapsed = elapsed.as_secs_f64() % turn(distance).as_secs_f64();
    DELAY.saturating_sub(Duration::from_secs_f64(elapsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_text_that_does_not_fit_rolls() {
        assert_eq!(distance(100.0, 100.0), None);
        assert_eq!(distance(100.5, 100.0), Some(120.5));
    }

    #[test]
    fn each_turn_starts_with_a_rest_and_ends_where_the_next_begins() {
        let distance = 300.0;
        assert_eq!(turn(distance), Duration::from_secs(13));
        let at = |ms| offset(distance, Duration::from_millis(ms));
        assert_eq!(at(0), 0.0);
        assert_eq!(at(3_000), 0.0);
        assert!((at(4_000) - 30.0).abs() < 0.001);
        assert!((at(12_990) - distance).abs() < 0.5);
        assert_eq!(at(13_000), 0.0, "ulangannya sudah berada di tempat teksnya");
        assert!((at(17_000) - 30.0).abs() < 0.001);
        let rest = |ms| rest(distance, Duration::from_millis(ms));
        assert_eq!(rest(1_000), Duration::from_secs(2));
        assert_eq!(rest(5_000), Duration::ZERO);
    }
}
