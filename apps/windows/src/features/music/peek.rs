//! Judul lagu yang tampil sebentar di notch yang tertutup saat lagu berganti.

use std::time::{Duration, Instant};

use notch_tail_core::notch::closed::TitlePlace;
use notch_tail_core::notch::geometry::Point;
use notch_tail_core::utils::time::Brief;
use windows::core::Result;

use crate::components::button::icons;
use crate::components::marquee::Marquee;
use crate::features::music::Track;
use crate::utils::animation::{Animated, Curve};
use crate::utils::drawing::{Canvas, Font, Paint, Writer};

const DURATION: Duration = Duration::from_secs(3);
const TEXT: Font = Font::Regular(12.0);
const ICON_SIZE: f64 = 12.0;

pub struct Peek {
    active: Brief,
    /// Judul dan artis dalam satu baris, atau judulnya saja di samping notch.
    line: Marquee,
    artist: String,
    /// Tempat terakhirnya, yang tetap dipakai selama judulnya memudar.
    place: Option<TitlePlace>,
    opacity: Animated<f64>,
}

impl Peek {
    pub fn new(now: Instant) -> Self {
        Self {
            active: Brief::default(),
            line: Marquee::new(TEXT, now),
            artist: String::new(),
            place: None,
            opacity: Animated::new(0.0, now),
        }
    }

    pub fn start(&self, now: Instant) {
        self.active.start(DURATION, now);
    }

    pub fn stop(&self) {
        self.active.stop();
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active.is_active(now)
    }

    /// Tanpa `place` judulnya menghilang. Mengembalikan `true` bila harus digambar lagi.
    pub fn arrange(
        &mut self,
        writer: &Writer,
        place: Option<TitlePlace>,
        song: Option<&Track>,
        animated: bool,
        now: Instant,
    ) -> Result<bool> {
        let shown = place.is_some() && song.is_some();
        let old = self.opacity.target();
        let curve = Curve::fade(shown).when(animated);
        self.opacity.go(if shown { 1.0 } else { 0.0 }, curve, now);
        let mut changed = self.opacity.target() != old;
        let (Some(place), Some(song)) = (place, song) else {
            return Ok(changed);
        };
        let (text, area) = match place {
            TitlePlace::Below { line, .. } => (format!("{} - {}", song.name, song.artist), line),
            TitlePlace::Beside { title, .. } => (song.name.clone(), title),
        };
        changed |= self.line.set(writer, &text, area, !animated, now)?;
        changed |= self.place.replace(place) != Some(place);
        if self.artist != song.artist {
            self.artist.clone_from(&song.artist);
            changed = true;
        }
        Ok(changed)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.opacity.is_moving(now)
    }

    /// Kapan gambar berikutnya dibutuhkan selama judulnya bergulir.
    pub fn next_frame(&self, now: Instant) -> Option<Duration> {
        let shown = self.opacity.target() > 0.0;
        shown.then(|| self.line.next_frame(now)).flatten()
    }

    pub fn draw(&self, canvas: &Canvas, writer: &Writer, paint: Paint, now: Instant) -> Result<()> {
        let paint = paint.faded(self.opacity.at(now));
        let Some(place) = self.place.filter(|_| paint.alpha > 0.0) else {
            return Ok(());
        };
        match place {
            TitlePlace::Below { icon, .. } => {
                let note = writer.icon(icons::MUSIC, ICON_SIZE)?;
                canvas.write_centered(&note, icon, paint);
            }
            TitlePlace::Beside { artist: area, .. } => {
                let artist = writer.cut(&self.artist, TEXT, area.width)?;
                let x = area.x + area.width - artist.size.width;
                let y = area.y + (area.height - artist.size.height) / 2.0;
                canvas.write(&artist, Point::new(x, y), paint);
            }
        }
        self.line.draw(canvas, paint, now)
    }
}
