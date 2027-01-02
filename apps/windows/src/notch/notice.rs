//! Keterangan sesaat di kiri dan kanan notch yang tertutup, misalnya saat pengisi daya dipasang.

use std::time::Instant;

use notch_tail_core::notch::geometry::{Point, Rect};
use notch_tail_core::utils::time::Brief;
use windows::core::Result;

use crate::features::battery::{NOTICE_DURATION, Picture};
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{Canvas, Font, WHITE, Writer};

const TEXT: Font = Font::Regular(12.0);

pub struct Notice {
    active: Brief,
    /// Teks di kiri dan gambar di kanan. Tetap ada selama keterangannya memudar.
    content: Option<(&'static str, Picture)>,
    /// Kedua sisi notch.
    sides: [Rect; 2],
    opacity: Animated<f64>,
}

impl Notice {
    pub fn new(now: Instant) -> Self {
        Self {
            active: Brief::default(),
            content: None,
            sides: [Rect::default(); 2],
            opacity: Animated::new(0.0, now),
        }
    }

    pub fn show(&mut self, text: &'static str, picture: Picture, now: Instant) {
        self.content = Some((text, picture));
        self.active.start(NOTICE_DURATION, now);
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active.is_active(now)
    }

    /// Dipanggil tiap tick. Mengembalikan `true` bila harus digambar lagi.
    pub fn arrange(
        &mut self,
        visible: bool,
        sides: [Rect; 2],
        animated: bool,
        now: Instant,
    ) -> bool {
        let old = (self.opacity.target(), self.sides);
        let curve = Curve::fade(visible).when(animated);
        self.opacity.go(if visible { 1.0 } else { 0.0 }, curve, now);
        if visible {
            self.sides = sides;
        }
        (self.opacity.target(), self.sides) != old
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.opacity.is_moving(now)
    }

    /// Teks rata kiri di sisi kiri, gambar rata kanan di sisi kanan.
    pub fn draw(&self, canvas: &Canvas, writer: &Writer, now: Instant) -> Result<()> {
        let opacity = self.opacity.at(now);
        let Some((text, picture)) = self.content.filter(|_| opacity > 0.0) else {
            return Ok(());
        };
        let [left, right] = self.sides;
        let text = writer.cut(text, TEXT, left.width)?;
        let y = left.y + (left.height - text.size.height) / 2.0;
        canvas.write(&text, Point::new(left.x, y), WHITE.faded(opacity));
        picture.draw(canvas, writer, right, opacity)
    }
}
