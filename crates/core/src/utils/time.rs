//! Menulis waktu, dan mengingat kapan sesuatu terakhir menyala.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Menit dan detik, atau jam bila perlu.
pub fn clock(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Tetap menyala beberapa saat setelah penyebabnya berhenti.
#[derive(Default)]
pub struct Linger(Cell<Option<Instant>>);

impl Linger {
    pub fn update(&self, on: bool, delay: Duration, now: Instant) -> bool {
        if on {
            self.0.set(Some(now));
        }
        on || self.0.get().is_some_and(|last| now - last < delay)
    }
}

/// Tampil sebentar, lalu hilang sendiri.
#[derive(Default)]
pub struct Brief(Cell<Option<Instant>>);

impl Brief {
    pub fn start(&self, duration: Duration, now: Instant) {
        self.0.set(Some(now + duration));
    }

    pub fn stop(&self) {
        self.0.take();
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.0.get().is_some_and(|until| now < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_written_like_in_spotify() {
        assert_eq!(clock(-5), "0:00");
        assert_eq!(clock(59_999), "0:59");
        assert_eq!(clock(269_583), "4:29");
        assert_eq!(clock(3_605_000), "1:00:05");
    }

    #[test]
    fn lingers_after_the_song_is_paused() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let delay = Duration::from_secs(3);
        let linger = Linger::default();
        assert!(!linger.update(false, delay, at(0)), "belum pernah diputar");
        assert!(linger.update(true, delay, at(1_000)));
        assert!(linger.update(false, delay, at(3_900)));
        assert!(!linger.update(false, delay, at(4_000)));
        assert!(linger.update(true, delay, at(5_000)));
    }

    #[test]
    fn brief_things_disappear_on_their_own() {
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let brief = Brief::default();
        assert!(!brief.is_active(start));
        brief.start(second, start);
        assert!(brief.is_active(start + second / 2));
        assert!(!brief.is_active(start + second));
        brief.start(second, start + second);
        brief.stop();
        assert!(!brief.is_active(start + second));
    }
}
