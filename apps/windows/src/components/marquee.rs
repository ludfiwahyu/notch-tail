//! Teks satu baris yang bergulir bila tidak muat. Hitungannya ada di `core`.

use std::time::{Duration, Instant};

use notch_tail_core::notch::geometry::{Point, Rect};
use notch_tail_core::utils::marquee::{distance, offset, rest};
use windows::core::Result;

use crate::utils::drawing::{Canvas, Font, Paint, Text, Writer};

pub struct Marquee {
    font: Font,
    text: String,
    area: Rect,
    /// Teks yang panjang dipotong dengan elipsis, tanpa digulir.
    still: bool,
    /// `None` sebelum ada isinya.
    line: Option<Text>,
    /// Jarak satu putaran, bila teksnya bergulir.
    distance: Option<f64>,
    since: Instant,
}

impl Marquee {
    pub fn new(font: Font, now: Instant) -> Self {
        Self {
            font,
            text: String::new(),
            area: Rect::default(),
            still: false,
            line: None,
            distance: None,
            since: now,
        }
    }

    /// Mengembalikan `true` bila harus digambar lagi.
    pub fn set(
        &mut self,
        writer: &Writer,
        text: &str,
        area: Rect,
        still: bool,
        now: Instant,
    ) -> Result<bool> {
        if self.line.is_some() && (self.text.as_str(), self.area, self.still) == (text, area, still)
        {
            return Ok(false);
        }
        let whole = writer.line(text, self.font)?;
        let turn = distance(whole.size.width, area.width);
        let line = if turn.is_some() && still {
            writer.cut(text, self.font, area.width)?
        } else {
            whole
        };
        if self.text != text {
            self.text = text.to_string();
            self.since = now;
        }
        self.line = Some(line);
        self.distance = turn.filter(|_| !still);
        (self.area, self.still) = (area, still);
        Ok(true)
    }

    /// Kapan gambar berikutnya dibutuhkan. `None` berarti teksnya diam.
    pub fn next_frame(&self, now: Instant) -> Option<Duration> {
        Some(rest(self.distance?, now - self.since))
    }

    pub fn draw(&self, canvas: &Canvas, paint: Paint, now: Instant) -> Result<()> {
        let Some(line) = &self.line else {
            return Ok(());
        };
        let y = self.area.y + (self.area.height - line.size.height) / 2.0;
        let Some(distance) = self.distance else {
            canvas.write(line, Point::new(self.area.x, y), paint);
            return Ok(());
        };
        let left = self.area.x - offset(distance, now - self.since);
        canvas.within(self.area, |canvas| {
            for x in [left, left + distance] {
                canvas.write_moving(line, Point::new(x, y), paint);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(-50.0, 0.0, 100.0, 16.0);
    const LONG: &str = "Judul lagu yang jauh lebih panjang daripada tempatnya";

    #[test]
    fn a_long_title_rolls_unless_animations_are_off() {
        let now = Instant::now();
        let writer = Writer::new().unwrap();
        let mut marquee = Marquee::new(Font::Regular(13.0), now);
        let mut set = |text, still, now| {
            let changed = marquee.set(&writer, text, AREA, still, now).unwrap();
            let width = marquee.line.as_ref().unwrap().size.width;
            (changed, marquee.next_frame(now), width > AREA.width)
        };
        assert_eq!(set("Pendek", false, now), (true, None, false));
        assert_eq!(set("Pendek", false, now), (false, None, false));
        let rest = Duration::from_secs(3);
        assert_eq!(set(LONG, false, now), (true, Some(rest), true));
        let later = now + Duration::from_secs(5);
        assert_eq!(set(LONG, false, later), (false, Some(Duration::ZERO), true));
        assert_eq!(set(LONG, true, later), (true, None, false));
    }
}
