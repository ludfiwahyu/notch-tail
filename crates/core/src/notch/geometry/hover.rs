//! Kapan notch membuka dan menutup.

use std::time::{Duration, Instant};

use super::*;

/// Membuka setelah kursor diam sebentar di atas notch, menutup setelah kursor pergi.
#[derive(Clone, Copy, Debug)]
pub struct Hover {
    pub open: bool,
    pub inside: bool,
    since: Instant,
    /// Baru saja ditutup dengan sengaja, jadi tidak terbuka lagi sebelum kursor pergi.
    dismissed: bool,
}

/// Keadaan kursor di satu tick.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub inside: bool,
    pub clicked: bool,
    /// Menahan notch tetap terbuka, misalnya selama slider digeser.
    pub hold: bool,
    /// Lama kursor harus diam sebelum notch terbuka. `None` berarti hanya klik yang membukanya.
    pub delay: Option<Duration>,
}

impl Hover {
    pub fn new(now: Instant) -> Self {
        Self {
            open: false,
            inside: false,
            since: now,
            dismissed: false,
        }
    }

    pub fn update(&mut self, pointer: Pointer, now: Instant) {
        let Pointer {
            inside,
            clicked,
            hold,
            delay,
        } = pointer;
        // Tanpa jeda, hitungannya mulai lagi begitu kursor boleh membuka notch.
        if self.inside != inside || (delay.is_none() && !self.open) {
            self.inside = inside;
            self.since = now;
        }
        self.dismissed &= inside;
        let waited = now - self.since;
        self.open = if self.open {
            hold || inside || waited < CLOSE_DELAY
        } else {
            let rested = delay.is_some_and(|delay| inside && waited >= delay);
            hold || clicked || (rested && !self.dismissed)
        };
    }

    /// Menutup notch walaupun kursor masih di atasnya.
    pub fn dismiss(&mut self) {
        self.open = false;
        self.dismissed = self.inside;
    }
}
