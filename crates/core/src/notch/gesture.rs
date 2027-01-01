//! Menggulir di atas notch untuk membuka atau menutupnya.

use std::time::{Duration, Instant};

use crate::settings::Settings;

/// Gerakannya dianggap selesai setelah diam selama ini.
const TIMEOUT: Duration = Duration::from_millis(300);
/// Gerakan vertikal harus sekian kali gerakan horizontalnya.
const DOMINANCE: f64 = 1.5;
const NOISE: f64 = 0.2;
/// Umpan balik notch saat jaraknya sudah tercapai.
const PROGRESS: f64 = 20.0;

/// Jarak gulir yang sudah ditempuh, positif ke bawah.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swipe {
    distance: f64,
    at: Option<Instant>,
}

impl Swipe {
    pub fn scroll(&mut self, (x, y): (f64, f64), now: Instant) {
        if y.abs() < DOMINANCE * x.abs() || y.abs() <= NOISE {
            return;
        }
        let distance = self.distance(now);
        self.distance = if distance * y < 0.0 { y } else { distance + y };
        self.at = Some(now);
    }

    pub fn end(&mut self) {
        *self = Self::default();
    }

    pub fn distance(self, now: Instant) -> f64 {
        match self.at {
            Some(at) if now - at < TIMEOUT => self.distance,
            _ => 0.0,
        }
    }
}

/// Hasil gulirannya di satu tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// `true` bila notch harus membuka, `false` bila harus menutup.
    pub opens: Option<bool>,
    /// Seberapa jauh gerakan yang belum selesai.
    pub progress: f64,
}

impl Swipe {
    /// Menggulir ke bawah membuka notch, ke atas menutupnya.
    pub fn follow(&mut self, open: bool, settings: &Settings, now: Instant) -> Turn {
        let distance = self.distance(now);
        let wanted = settings.gestures
            && if open {
                settings.close_gesture && distance < 0.0
            } else {
                distance > 0.0
            };
        let needed = settings.gesture_distance;
        if wanted && distance.abs() > needed {
            self.end();
            return Turn {
                opens: Some(!open),
                progress: 0.0,
            };
        }
        Turn {
            opens: None,
            progress: if wanted {
                progress(distance, needed)
            } else {
                0.0
            },
        }
    }
}

/// Seberapa jauh gerakannya menuju `needed`. Negatif berarti sedang menutup.
pub fn progress(distance: f64, needed: f64) -> f64 {
    distance / needed * PROGRESS
}

/// Notch sedikit membesar atau mengecil mengikuti gerakannya.
pub fn scale(progress: f64) -> f64 {
    (1.0 + progress * 0.01).max(0.6)
}

/// Isi notch yang terbuka memudar saat hampir ditutup.
pub fn opacity(progress: f64) -> f64 {
    1.0 - (progress.abs() * 0.1).min(0.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_adds_up_until_it_turns_or_rests() {
        let start = Instant::now();
        let mut swipe = Swipe::default();
        swipe.scroll((0.0, 30.0), start);
        swipe.scroll((10.0, 30.0), start);
        assert_eq!(swipe.distance(start), 60.0);
        swipe.scroll((40.0, 30.0), start);
        assert_eq!(swipe.distance(start), 60.0, "gerakan horizontal diabaikan");
        swipe.scroll((0.0, -20.0), start);
        assert_eq!(swipe.distance(start), -20.0, "berbalik arah");
        assert_eq!(swipe.distance(start + TIMEOUT), 0.0);
        swipe.scroll((0.0, -5.0), start + TIMEOUT);
        assert_eq!(swipe.distance(start + TIMEOUT), -5.0);
    }

    #[test]
    fn scrolling_far_enough_opens_and_closes_the_notch() {
        let now = Instant::now();
        let mut settings = Settings {
            gestures: true,
            close_gesture: true,
            gesture_distance: 100.0,
            ..Settings::default()
        };
        let scrolled = |distance: f64, open, settings: &Settings| {
            let mut swipe = Swipe::default();
            swipe.scroll((0.0, distance), now);
            let turn = swipe.follow(open, settings, now);
            (turn.opens, turn.progress, swipe.distance(now))
        };
        assert_eq!(scrolled(50.0, false, &settings), (None, 10.0, 50.0));
        assert_eq!(scrolled(120.0, false, &settings), (Some(true), 0.0, 0.0));
        assert_eq!(scrolled(-120.0, true, &settings), (Some(false), 0.0, 0.0));
        // Menggulir ke arah yang tidak berguna tidak berbuat apa-apa.
        assert_eq!(scrolled(-120.0, false, &settings), (None, 0.0, -120.0));
        settings.close_gesture = false;
        assert_eq!(scrolled(-120.0, true, &settings), (None, 0.0, -120.0));
        settings.gestures = false;
        assert_eq!(scrolled(120.0, false, &settings), (None, 0.0, 120.0));
    }
}
