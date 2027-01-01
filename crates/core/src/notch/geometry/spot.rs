//! Tempat notch di layar, menurut pilihan pengguna.

use super::*;

/// Jarak notch yang melayang dari tepi layar, menu bar, dan taskbar.
pub(super) const EDGE: f64 = 8.0;

/// Tempat notch di satu layar. Koordinatnya dimulai dari tengah tepi atas layar, sedangkan isi notch
/// dari tengah tepi atas notch-nya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    screen: Size,
    /// Bagian layar yang boleh ditempati notch.
    room: Rect,
    /// Tengah tepi atas notch, sebelum digeser supaya seluruhnya tetap di layar.
    wanted: Point,
    /// Tidak menempel di tepi atas layar.
    floats: bool,
    /// Piksel per poin.
    pixels: f64,
}

impl Spot {
    /// `free` adalah bagian layar tanpa menu bar, taskbar, dan Dock. Pilihan pengguna, `across` dari
    /// kiri ke kanan dan `down` dari atas ke bawah, antara 0 dan 100.
    pub fn new(
        screen: Size,
        free: Rect,
        closed: Size,
        (across, down): (f64, f64),
        pixels: f64,
    ) -> Self {
        let floats = down > 0.0;
        let room = if floats {
            free.grown(-EDGE)
        } else {
            Rect::new(-screen.width / 2.0, 0.0, screen.width, screen.height)
        };
        let wanted = Point::new(
            (across / 100.0 - 0.5) * (screen.width - closed.width),
            down / 100.0 * (screen.height - closed.height),
        );
        Self {
            screen,
            room,
            wanted,
            floats,
            pixels,
        }
    }

    /// Melayang, jadi tidak menempel di tepi atas layar.
    pub fn floats(self) -> bool {
        self.floats
    }

    /// Jarak notch dari ikon menu bar yang berjarak `icon` dari tengah layar. Notch yang melayang
    /// tidak berada di samping ikon mana pun.
    pub fn distance_to(self, icon: f64) -> Option<f64> {
        (!self.floats).then_some(icon - self.wanted.x)
    }

    /// Susunan itu di tempat ini. Notch yang membesar di dekat tepi layar hanya melebar ke arah yang
    /// masih muat.
    pub fn settle(self, layout: Layout) -> Layout {
        let layout = Layout {
            floats: self.floats,
            ..layout
        };
        let at = self.origin(layout.body());
        Layout { at, ..layout }
    }

    /// Bagian layar yang cukup untuk semua notch yang paling besar seukuran `largest`, termasuk
    /// bayangannya.
    pub fn window(self, largest: Size) -> Rect {
        let Point { x, y } = self.origin(largest);
        let Size { width, height } = largest;
        let needed = Rect::new(x - width / 2.0, y, width, height).grown(SHADOW);
        let half = self.screen.width / 2.0;
        let (left, top) = (needed.x.max(-half), needed.y.max(0.0));
        let right = (needed.x + needed.width).min(half);
        let bottom = (needed.y + needed.height).min(self.screen.height);
        Rect::new(left, top, right - left, bottom - top)
    }

    /// Tengah tepi atas notch seluas `size`: sedekat mungkin dengan pilihan pengguna, tepat di batas
    /// piksel.
    fn origin(self, size: Size) -> Point {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.room;
        let side = size.width / 2.0;
        let x = if size.width < width {
            self.wanted.x.clamp(x + side, x + width - side)
        } else {
            x + width / 2.0
        };
        // Bila layarnya terlalu pendek, tepi atasnya yang tetap terlihat.
        let y = self.wanted.y.min(y + height - size.height).max(y);
        let whole = |value: f64| (value * self.pixels).round() / self.pixels;
        Point::new(whole(x), whole(y))
    }
}
