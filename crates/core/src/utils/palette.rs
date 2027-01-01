//! Warna jendela pengaturan dan popup, yang mengikuti mode terang atau gelap dan warna aksen sistem.

use crate::settings::Color;
use crate::utils::drawing::Paint;

/// Warna yang dipilih pengguna di pengaturan sistemnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub accent: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub sidebar: Paint,
    pub page: Paint,
    /// Kotak setiap kelompok, garis tepinya, dan pemisah barisnya.
    pub card: Paint,
    pub line: Paint,
    pub label: Paint,
    pub secondary: Paint,
    /// Pengaturan yang sedang tidak ada pengaruhnya.
    pub disabled: Paint,
    /// Tombol popup, dan saklar yang mati.
    pub control: Paint,
    pub hovered: Paint,
    /// Kotak teks yang bisa diedit. Tidak tembus pandang.
    pub field: Paint,
    /// Daftar pilihan yang sedang terbuka.
    pub list: Paint,
    pub accent: Paint,
    /// Tulisan di atas warna aksen.
    pub on_accent: Paint,
}

impl Palette {
    /// Tulisannya lebih terang daripada latarnya.
    pub fn is_dark(&self) -> bool {
        self.page.color[0] < self.label.color[0]
    }

    pub fn new(theme: Theme) -> Self {
        // Semua garis dan isian memakai satu warna dasar yang tembus pandang.
        let (ink, [sidebar, page, list, field]) = if theme.dark {
            (1.0, [0.155, 0.118, 0.18, 0.09])
        } else {
            (0.0, [0.91, 0.965, 0.985, 1.0])
        };
        let shade = |alpha| Paint::gray(ink, alpha);
        let accent = Paint::from(theme.accent).visible_on(Paint::gray(page, 1.0));
        let [red, green, blue] = accent.color;
        let light = 0.299 * red + 0.587 * green + 0.114 * blue;
        let on_accent = Paint::gray(if light > 0.65 { 0.0 } else { 1.0 }, 1.0);
        Self {
            sidebar: Paint::gray(sidebar, 1.0),
            page: Paint::gray(page, 1.0),
            card: shade(0.04),
            line: shade(0.1),
            label: shade(0.9),
            secondary: shade(0.58),
            disabled: shade(0.3),
            control: shade(0.12),
            hovered: shade(0.07),
            field: Paint::gray(field, 1.0),
            list: Paint::gray(list, 1.0),
            accent,
            on_accent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_readable_on_any_accent() {
        let on = |accent| {
            let palette = Palette::new(Theme { dark: true, accent });
            palette.on_accent.color[0]
        };
        assert_eq!(on(Color(0, 120, 212)), 1.0);
        assert_eq!(on(Color(255, 210, 60)), 0.0);
    }
}
