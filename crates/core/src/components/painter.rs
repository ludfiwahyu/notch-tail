//! Yang harus disediakan setiap platform untuk menggambar komponen di folder ini.

use crate::notch::geometry::{Point, Rect, Size};
use crate::utils::drawing::{Font, Limit, Paint};

/// Gambar kecil di menu dan tombol. Setiap platform memakai ikon bawaannya sendiri.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Archive,
    Battery,
    Check,
    Clock,
    /// Huruf dan gambar yang disalin.
    Copy,
    Close,
    /// Tombol tutup di title bar.
    CloseWindow,
    /// Objek yang dipisahkan dari latarnya.
    Cutout,
    Delete,
    Download,
    Edit,
    Eye,
    Folder,
    Globe,
    Image,
    Info,
    Less,
    Link,
    Lyrics,
    More,
    /// Panah ke empat arah.
    Move,
    Music,
    Open,
    OpenWith,
    Overlay,
    Pause,
    Pdf,
    Pinyin,
    Play,
    Power,
    /// Mutu gambar.
    Quality,
    Redo,
    Refresh,
    Rename,
    Resize,
    Restart,
    Settings,
    Share,
    Sync,
    Undo,
    Warning,
}

/// Mengukur teks, tanpa menggambarnya.
pub trait Ruler {
    fn measure(&self, text: &str, font: Font, limit: Limit) -> Size;
}

/// Menggambar di satu permukaan. Yang gagal digambar dilewati.
pub trait Painter: Ruler {
    /// Persegi dengan sudut membulat.
    fn rounded(&self, area: Rect, radius: f64, paint: Paint);
    /// Garis setebal `width` di tepi `area`, di sebelah dalamnya.
    fn bordered(&self, area: Rect, radius: f64, width: f64, paint: Paint);
    /// Persegi yang warnanya berubah dari `start` ke `end`, dengan jarak yang sama antar warna.
    fn gradient(&self, area: Rect, radius: f64, ends: (Point, Point), paints: &[Paint]);
    /// Teks dengan sudut kiri atas di `at`.
    fn write(&self, text: &str, font: Font, limit: Limit, at: Point, paint: Paint);
    /// Ikon setinggi `size` di tengah `area`.
    fn icon(&self, icon: Icon, size: f64, area: Rect, paint: Paint);
    /// Yang digambar `draw` hanya terlihat di dalam `area`.
    fn within(&self, area: Rect, draw: &mut dyn FnMut());

    /// Teks satu baris di tengah `area`, dipotong bila tidak muat.
    fn write_centered(&self, text: &str, font: Font, area: Rect, paint: Paint) {
        let limit = Limit::Cut(area.width);
        let size = self.measure(text, font, limit);
        let at = Point::new(
            area.x + (area.width - size.width.min(area.width)) / 2.0,
            area.y + (area.height - size.height) / 2.0,
        );
        self.write(text, font, limit, at, paint);
    }
}

/// Alat gambar tiruan untuk tes: semua huruf sama lebarnya, dan yang digambar dicatat.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Sketch {
        pub texts: RefCell<Vec<(String, Rect, Paint)>>,
        pub shapes: RefCell<Vec<(Rect, Paint)>>,
    }

    impl Ruler for Sketch {
        fn measure(&self, text: &str, font: Font, limit: Limit) -> Size {
            let (Font::Regular(size) | Font::Bold(size) | Font::Icon(size)) = font;
            let whole = text.chars().count() as f64 * size * 0.55;
            let line = size * 1.33;
            match limit {
                Limit::Nothing => Size::new(whole, line),
                Limit::Cut(width) => Size::new(whole.min(width), line),
                Limit::Wrap(width) => {
                    let lines = (whole / width).ceil().max(1.0);
                    Size::new(whole.min(width), lines * line)
                }
            }
        }
    }

    impl Painter for Sketch {
        fn rounded(&self, area: Rect, _: f64, paint: Paint) {
            self.shapes.borrow_mut().push((area, paint));
        }

        fn bordered(&self, area: Rect, _: f64, _: f64, paint: Paint) {
            self.shapes.borrow_mut().push((area, paint));
        }

        fn gradient(&self, area: Rect, _: f64, _: (Point, Point), paints: &[Paint]) {
            self.shapes.borrow_mut().push((area, paints[0]));
        }

        fn write(&self, text: &str, font: Font, limit: Limit, at: Point, paint: Paint) {
            let Size { width, height } = self.measure(text, font, limit);
            let area = Rect::new(at.x, at.y, width, height);
            self.texts.borrow_mut().push((text.into(), area, paint));
        }

        fn icon(&self, _: Icon, _: f64, area: Rect, paint: Paint) {
            self.shapes.borrow_mut().push((area, paint));
        }

        fn within(&self, _: Rect, draw: &mut dyn FnMut()) {
            draw();
        }
    }
}
