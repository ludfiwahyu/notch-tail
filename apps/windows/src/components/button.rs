//! Tombol berisi ikon.

use notch_tail_core::notch::geometry::Rect;
use windows::core::Result;

use crate::utils::drawing::{Canvas, Paint, WHITE, Writer};

pub const ICON_SIZE: f64 = 14.0;

/// Kode ikon di Segoe Fluent Icons.
pub mod icons {
    pub const SHUFFLE: char = '\u{e8b1}';
    pub const PREVIOUS: char = '\u{e892}';
    pub const PLAY: char = '\u{e768}';
    pub const PAUSE: char = '\u{e769}';
    pub const NEXT: char = '\u{e893}';
    pub const REPEAT: char = '\u{e8ee}';
    pub const REPEAT_ONE: char = '\u{e8ed}';
    // Volume dari bisu sampai keras.
    pub const MUTED: char = '\u{e74f}';
    pub const QUIET: char = '\u{e993}';
    pub const MEDIUM: char = '\u{e994}';
    pub const LOUD: char = '\u{e995}';
    // Kecerahan layar.
    pub const DIM: char = '\u{ec8a}';
    pub const BRIGHT: char = '\u{e706}';
    pub const BACK: char = '\u{eb9e}';
    pub const FORWARD: char = '\u{eb9d}';
    pub const HEART: char = '\u{eb51}';
    pub const FULL_HEART: char = '\u{eb52}';
    pub const REFRESH: char = '\u{e72c}';
    pub const SETTINGS: char = '\u{e713}';
    pub const MUSIC: char = '\u{ec4f}';
    pub const DOWN: char = '\u{e70d}';
    pub const CHECK: char = '\u{e73e}';
    // Bagian-bagian jendela pengaturan.
    pub const TOUCH: char = '\u{e815}';
    pub const PALETTE: char = '\u{e790}';
    pub const MOVE: char = '\u{e7c2}';
    pub const GAME: char = '\u{e7fc}';
    pub const OVERLAY: char = '\u{e8a7}';
    pub const PLAYER: char = '\u{e93c}';
    pub const LYRICS: char = '\u{e90b}';
    pub const INFO: char = '\u{e946}';
    pub const BATTERY: char = '\u{e83f}';
    pub const SHELF: char = '\u{e8b7}';
    pub const HOME: char = '\u{e80f}';
    // Isi rak.
    pub const SHARE: char = '\u{e72d}';
    pub const DROP: char = '\u{e896}';
    pub const FILE: char = '\u{e8a5}';
    pub const LINK: char = '\u{e71b}';
    pub const TEXT: char = '\u{e8e4}';
    pub const CALENDAR: char = '\u{e787}';
    pub const CAMERA: char = '\u{e722}';
    pub const WARNING: char = '\u{e7ba}';
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    White,
    /// Tidak bisa dipakai sekarang.
    Gray,
    /// Tab yang tidak dipilih.
    Dim,
    /// Acak atau ulang sedang menyala.
    Red,
}

impl Ink {
    fn paint(self) -> Paint {
        match self {
            Self::White => WHITE,
            Self::Gray | Self::Dim => Paint::gray(1.0, 0.35),
            Self::Red => Paint::new([1.0, 0.27, 0.23], 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button<Action> {
    pub rect: Rect,
    pub icon: char,
    pub size: f64,
    pub ink: Ink,
    pub action: Action,
    pub hovered: bool,
}

impl<Action> Button<Action> {
    /// Tombol abu-abu tidak menerima klik.
    pub fn is_enabled(&self) -> bool {
        self.ink != Ink::Gray
    }

    pub fn draw(&self, canvas: &Canvas, writer: &Writer) -> Result<()> {
        if self.hovered && self.is_enabled() {
            let radius = self.rect.height / 2.0;
            canvas.rounded(self.rect, radius, Paint::gray(0.7, 0.2));
        }
        let icon = writer.icon(self.icon, self.size)?;
        canvas.write_centered(&icon, self.rect, self.ink.paint());
        Ok(())
    }
}
