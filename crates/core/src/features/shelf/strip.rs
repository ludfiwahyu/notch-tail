//! Letak isi rak: kotak berbagi di kiri, dan deretan item yang bisa digeser di kanannya.

use crate::notch::geometry::{Point, Rect, Size, Tab};
use crate::settings::Settings;

pub const ITEM: Size = Size::new(115.0, 108.0);
/// Jarak antar item.
pub const ITEM_GAP: f64 = 8.0;
/// Sisi gambar di dalam item, dan jaraknya dari tepi atas item.
pub const ICON: f64 = 56.0;
pub const ICON_TOP: f64 = 10.0;
/// Jarak deretan item dari tepi rak.
pub const PANEL_PADDING: f64 = 8.0;
/// Tebal garis putus-putus di tepi kedua kotak, dan sudut kotaknya.
pub const DASH_WIDTH: f64 = 3.0;
pub const DASH: f64 = 10.0;
pub const RADII: [f64; 2] = [12.0, 16.0];
/// Kursor harus bergeser sejauh ini sebelum item ikut terbawa.
pub const DRAG_DISTANCE: f64 = 3.0;

/// Tempat isi yang sedang dibawa akan jatuh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Share,
    Shelf,
}

impl Target {
    /// Item dari rak ini sendiri (`own`) tidak perlu dititipkan lagi, tetapi boleh dibagikan.
    pub fn of(over_share: bool, own: bool) -> Option<Self> {
        match (over_share, own) {
            (true, _) => Some(Self::Share),
            (false, false) => Some(Self::Shelf),
            (false, true) => None,
        }
    }
}

/// Tab pemutar dan rak ditampilkan. `empty` berarti raknya kosong.
pub fn has_tabs(settings: &Settings, empty: bool) -> bool {
    settings.shelf && (settings.always_tabs || !empty)
}

/// Tab yang tampil saat notch dibuka lagi, setelah ditutup di tab `last`.
pub fn next_tab(last: Tab, settings: &Settings, empty: bool) -> Tab {
    if !settings.shelf {
        Tab::Player
    } else if settings.remember_tab {
        last
    } else if settings.open_shelf && !empty {
        Tab::Shelf
    } else {
        Tab::Player
    }
}

/// Deretan item di dalam rak.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strip {
    pub area: Rect,
    count: usize,
    scroll: f64,
}

impl Strip {
    /// `panel` adalah kotak rak, dan `count` banyaknya item.
    pub fn place(&mut self, panel: Rect, count: usize) {
        self.area = Rect::new(
            panel.x + PANEL_PADDING,
            panel.y + PANEL_PADDING,
            panel.width - 2.0 * PANEL_PADDING,
            panel.height - 2.0 * PANEL_PADDING,
        );
        self.count = count;
        self.scroll_by(0.0);
    }

    /// Jarak gulir paling jauh.
    fn most(&self) -> f64 {
        let width = self.count as f64 * (ITEM.width + ITEM_GAP) - ITEM_GAP;
        (width - self.area.width).max(0.0)
    }

    /// Semua itemnya muat, jadi tidak bisa digeser.
    pub fn fits(&self) -> bool {
        self.most() == 0.0
    }

    /// `change` positif menggeser ke item berikutnya.
    pub fn scroll_by(&mut self, change: f64) {
        self.scroll = (self.scroll + change).clamp(0.0, self.most());
    }

    pub fn scroll(&self) -> f64 {
        self.scroll
    }

    /// Deretan yang sama selagi masih bergerak ke tempat terakhirnya.
    pub fn scrolled(self, scroll: f64) -> Self {
        Self { scroll, ..self }
    }

    pub fn item(&self, index: usize) -> Rect {
        Rect::new(
            self.area.x + index as f64 * (ITEM.width + ITEM_GAP) - self.scroll,
            self.area.y + (self.area.height - ITEM.height) / 2.0,
            ITEM.width,
            ITEM.height,
        )
    }

    /// Item yang setidaknya sebagian terlihat.
    pub fn visible(&self) -> impl Iterator<Item = (usize, Rect)> {
        let Rect { x, width, .. } = self.area;
        let items = (0..self.count).map(|index| (index, self.item(index)));
        items.filter(move |(_, item)| item.x < x + width && item.x + item.width > x)
    }

    pub fn at(&self, point: Point) -> Option<usize> {
        if !self.area.contains(point) {
            return None;
        }
        let mut items = self.visible();
        items
            .find(|(_, item)| item.contains(point))
            .map(|(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Rect = Rect::new(-100.0, 40.0, 400.0, 124.0);

    fn strip(count: usize) -> Strip {
        let mut strip = Strip::default();
        strip.place(PANEL, count);
        strip
    }

    #[test]
    fn a_few_items_do_not_move() {
        let mut strip = strip(3);
        assert!(strip.fits());
        let first = strip.item(0);
        strip.scroll_by(50.0);
        assert_eq!(strip.item(0), first);
        assert_eq!(first.x, PANEL.x + PANEL_PADDING);
        assert_eq!(strip.visible().count(), 3);
    }

    #[test]
    fn many_items_scroll_between_the_first_and_the_last() {
        let mut strip = strip(10);
        assert!(!strip.fits());
        strip.scroll_by(-10.0);
        assert_eq!(strip.item(0).x, strip.area.x);
        strip.scroll_by(1e6);
        let last = strip.item(9);
        let edge = strip.area.x + strip.area.width;
        assert!((last.x + last.width - edge).abs() < 1e-9);
        assert_eq!(strip.at(Point::new(edge - 1.0, 100.0)), Some(9));
        assert!(strip.visible().all(|(index, _)| index > 5));
        // Isinya berkurang selagi digeser.
        strip.place(PANEL, 1);
        assert_eq!(strip.item(0).x, strip.area.x);
    }

    #[test]
    fn points_outside_the_shelf_hit_nothing() {
        let strip = strip(10);
        let inside = Point::new(strip.area.x + 1.0, 100.0);
        assert_eq!(strip.at(inside), Some(0));
        assert_eq!(strip.at(Point::new(strip.area.x - 1.0, 100.0)), None);
        let gap = strip.area.x + ITEM.width + ITEM_GAP / 2.0;
        assert_eq!(strip.at(Point::new(gap, 100.0)), None);
    }

    #[test]
    fn the_notch_opens_at_the_chosen_tab() {
        let settings = Settings::default();
        let next = |settings: &Settings, empty| next_tab(Tab::Shelf, settings, empty);
        assert_eq!(next(&settings, false), Tab::Shelf);
        assert_eq!(next(&settings, true), Tab::Player);
        let remembers = Settings {
            remember_tab: true,
            ..settings.clone()
        };
        assert_eq!(next(&remembers, true), Tab::Shelf);
        assert_eq!(next_tab(Tab::Player, &remembers, false), Tab::Player);
        let off = Settings {
            shelf: false,
            ..remembers
        };
        assert_eq!(next(&off, false), Tab::Player);
        assert!(!has_tabs(&off, false));
        let quiet = Settings {
            always_tabs: false,
            ..settings
        };
        assert!(has_tabs(&quiet, false) && !has_tabs(&quiet, true));
    }

    #[test]
    fn own_items_can_only_be_shared() {
        assert_eq!(Target::of(true, true), Some(Target::Share));
        assert_eq!(Target::of(false, true), None);
        assert_eq!(Target::of(false, false), Some(Target::Shelf));
    }
}
