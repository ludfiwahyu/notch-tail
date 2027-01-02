//! Cermin: gambar kamera di samping pemutar.

mod camera;

use std::time::Duration;

use notch_tail_core::features::mirror;
use notch_tail_core::notch::geometry::{Point, Rect};
use notch_tail_core::strings::Strings;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::core::Result;

use crate::components::button::icons;
use crate::utils::drawing::{Canvas, Font, Paint, Writer};

pub use camera::Camera;
#[cfg(test)]
pub use camera::{Frame, tests as pretend};

pub type Mirror = mirror::Mirror<Camera>;

/// Jarak memeriksa gambar baru dari kamera. Lebih pendek daripada jarak gambarnya sendiri, supaya
/// gerakannya rata.
pub const POLL: Duration = Duration::from_millis(8);

const RADIUS: f64 = 13.0;
const LABEL: Font = Font::Regular(10.0);
const GRAY: Paint = Paint::gray(0.5, 1.0);
/// Jarak tulisan dari tepi kotaknya dan dari ikonnya.
const GAP: f64 = 8.0;

/// Kotak cerminnya. Gambar kameranya datang terpisah, karena berganti lebih sering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub area: Rect,
    icon: char,
    label: &'static str,
    radius: f64,
}

impl Tile {
    pub fn new(area: Rect, round: bool, denied: bool, text: &Strings) -> Self {
        let (icon, label) = if denied {
            (icons::WARNING, text.camera_denied)
        } else {
            (icons::CAMERA, text.mirror)
        };
        Self {
            area,
            icon,
            label,
            radius: if round { area.width / 2.0 } else { RADIUS },
        }
    }

    /// Tanpa gambar dari kamera, kotaknya berisi keterangan.
    pub fn draw(
        &self,
        canvas: &Canvas,
        writer: &Writer,
        picture: Option<&ID2D1Bitmap1>,
    ) -> Result<()> {
        let area = self.area;
        canvas.rounded(area, self.radius, Paint::gray(0.08, 1.0));
        match picture {
            Some(picture) => canvas.picture(picture, area, self.radius, 1.0)?,
            None => {
                let icon = writer.icon(self.icon, area.width / 3.5)?;
                let label = writer.centered(self.label, LABEL, area.width - 2.0 * GAP)?;
                let height = icon.size.height + GAP + label.size.height;
                let y = area.y + (area.height - height) / 2.0;
                let x = area.x + (area.width - icon.size.width) / 2.0;
                canvas.write(&icon, Point::new(x, y), GRAY);
                let y = y + icon.size.height + GAP;
                canvas.write(&label, Point::new(area.x + GAP, y), GRAY);
            }
        }
        canvas.bordered(area, self.radius, 1.0, Paint::gray(1.0, 0.04));
        Ok(())
    }
}
