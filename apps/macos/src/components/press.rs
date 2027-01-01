//! Membedakan klik dari seretan.

use std::cell::Cell;

use objc2_foundation::NSPoint;

/// Kursor yang bergeser kurang dari ini, dalam poin, masih dianggap klik.
const DISTANCE: f64 = 6.0;

/// Satu tekanan tombol mouse, dari ditekan sampai dilepas.
#[derive(Default)]
pub struct Press {
    start: Cell<Option<NSPoint>>,
    dragged: Cell<bool>,
}

impl Press {
    pub fn begin(&self, point: NSPoint) {
        self.start.set(Some(point));
        self.dragged.set(false);
    }

    /// Mengembalikan `true` sejak kursor cukup jauh dari tempat tombolnya ditekan.
    pub fn follow(&self, point: NSPoint) -> bool {
        if let Some(start) = self.start.get() {
            let distance = (point.x - start.x).hypot(point.y - start.y);
            self.dragged.set(self.dragged.get() || distance > DISTANCE);
        }
        self.dragged.get()
    }

    /// Tombolnya dilepas. Mengembalikan `true` bila tadi menyeret, bukan mengeklik.
    pub fn end(&self) -> bool {
        self.start.take();
        self.dragged.take()
    }

    /// Tombolnya masih ditekan.
    pub fn is_held(&self) -> bool {
        self.start.get().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_movements_are_still_clicks() {
        let at = |x| NSPoint::new(x, 0.0);
        let press = Press::default();
        press.begin(at(10.0));
        assert!(!press.follow(at(15.0)));
        assert!(!press.end(), "klik");
        press.begin(at(10.0));
        assert!(press.follow(at(20.0)));
        assert!(press.follow(at(11.0)), "kembali ke tempat semula");
        assert!(press.is_held());
        assert!(press.end(), "seretan");
        assert!(!press.is_held());
    }
}
