//! Tampilan rak file: kotak untuk berbagi di kiri, dan isi yang dititipkan di kanannya.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use notch_tail_core::features::shelf::strip::{
    DASH, DASH_WIDTH, DRAG_DISTANCE, ICON, ICON_TOP, ITEM, ITEM_GAP, RADII, Strip, Target,
};
use notch_tail_core::notch::geometry::{self, Point, Rect, Size};
use notch_tail_core::strings::Strings;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::core::Result;

use super::{Item, Selection, Shelf};
use crate::components::button::icons;
use crate::utils::animation::{Animated, Curve, RESIZING};
use crate::utils::drawing::{Canvas, Font, Paint, WHITE, Writer};

const NAME: Font = Font::Regular(12.0);
/// Jarak nama item dari sisi kiri, kanan, dan bawahnya, dan tinggi dua barisnya.
const NAME_MARGINS: (f64, f64) = (5.0, 4.0);
const NAME_HEIGHT: f64 = 34.0;
const ITEM_RADIUS: f64 = 12.0;
/// Sudut gambar isi file.
const PICTURE_RADIUS: f64 = 3.0;
const SHARE: Font = Font::Bold(13.0);
const SHARE_CIRCLE: f64 = 55.0;
const SHARE_ICON: f64 = 24.0;
const HINT: Font = Font::Regular(15.0);
const GRAY: Paint = Paint::gray(1.0, 0.55);
/// Banyaknya gambar yang ditumpuk di bawah kursor selama isinya dibawa, dan jarak antar gambarnya.
const STACK: usize = 3;
const STACK_STEP: f64 = 7.0;
const BADGE: f64 = 20.0;

#[derive(Clone, Debug, PartialEq)]
enum Face {
    /// Gambar isi file itu sudah jadi.
    Picture(PathBuf),
    Icon(char),
}

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    name: String,
    face: Face,
    selected: bool,
}

/// Yang tampil di tab rak.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// Kotak berbagi, yang juga tombol untuk memilih file.
    pub tile: Rect,
    pub panel: Rect,
    target: Option<Target>,
    strip: Strip,
    items: Vec<Shown>,
    share: &'static str,
    hint: &'static str,
}

/// Item yang sedang ditekan.
#[derive(Clone, Copy)]
struct Pressed {
    id: u64,
    at: Point,
    since: Instant,
}

/// Rak di satu notch.
pub struct View {
    shelf: Rc<Shelf>,
    pub selection: Selection,
    strip: Strip,
    scroll: Animated<f64>,
    bitmaps: HashMap<PathBuf, ID2D1Bitmap1>,
    /// Tekanan terakhir, yang menjadi klik ganda bila diulang.
    last: Option<Pressed>,
    held: bool,
}

impl View {
    pub fn new(shelf: Rc<Shelf>, now: Instant) -> Self {
        Self {
            shelf,
            selection: Selection::default(),
            strip: Strip::default(),
            scroll: Animated::new(0.0, now),
            bitmaps: HashMap::new(),
            last: None,
            held: false,
        }
    }

    #[cfg(test)]
    pub fn shared(&self) -> &Rc<Shelf> {
        &self.shelf
    }

    /// Ada file yang belum punya gambar.
    #[cfg(test)]
    pub fn is_loading(&self) -> bool {
        let store = self.shelf.store.borrow();
        let mut paths = store.items().iter().filter_map(|(_, item)| item.path());
        paths.any(|path| !self.bitmaps.contains_key(path))
    }

    pub fn is_empty(&self) -> bool {
        self.shelf.store.borrow().is_empty()
    }

    /// Mengikuti file yang dipindah, dan membuang yang sudah tidak ada.
    pub fn clean_up(&self) {
        self.shelf.store.borrow_mut().clean_up();
    }

    /// Kartu grafisnya berganti.
    pub fn forget_pictures(&mut self) {
        self.bitmaps.clear();
    }

    /// Dipanggil tiap tick selama raknya tampil. Isinya bisa berubah lewat notch di layar lain.
    pub fn show(
        &mut self,
        canvas: &Canvas,
        notch: Size,
        pixels: f64,
        target: Option<Target>,
        text: &Strings,
        now: Instant,
    ) -> Result<Scene> {
        let shelf = Rc::clone(&self.shelf);
        let store = shelf.store.borrow();
        self.selection.follow(&store);
        let [tile, panel] = geometry::shelf(notch);
        self.strip.place(panel, store.items().len());
        self.scroll.go(self.strip.scroll(), Curve::Jump, now);
        let side = (ICON * pixels).ceil() as i32;
        let items = store.items().iter().map(|(id, item)| {
            Ok(Shown {
                name: item.name(),
                face: self.face(canvas, item, side)?,
                selected: self.selection.contains(*id),
            })
        });
        let items = items.collect::<Result<_>>()?;
        self.bitmaps.retain(|path, _| {
            store
                .items()
                .iter()
                .any(|(_, item)| item.path() == Some(path))
        });
        Ok(Scene {
            tile,
            panel,
            target,
            strip: self.strip,
            items,
            share: text.share_menu,
            hint: text.drop_here,
        })
    }

    fn face(&mut self, canvas: &Canvas, item: &Item, side: i32) -> Result<Face> {
        let path = match item {
            Item::File { path, .. } => path,
            Item::Link { .. } => return Ok(Face::Icon(icons::LINK)),
            Item::Text { .. } => return Ok(Face::Icon(icons::TEXT)),
        };
        if !self.bitmaps.contains_key(path) {
            let Some(picture) = self.shelf.pictures.get(path, side) else {
                return Ok(Face::Icon(icons::FILE));
            };
            let bitmap = canvas.bitmap(&picture.pixels, picture.width, picture.height)?;
            self.bitmaps.insert(path.clone(), bitmap);
        }
        Ok(Face::Picture(path.clone()))
    }

    /// Item di titik itu.
    pub fn at(&self, point: Point, now: Instant) -> Option<u64> {
        let index = self.strip.scrolled(self.scroll.at(now)).at(point)?;
        let store = self.shelf.store.borrow();
        store.items().get(index).map(|(id, _)| *id)
    }

    /// Menekan item di titik itu. `add` berarti item lain tetap terpilih. Mengembalikan `true` bila
    /// ini klik ganda.
    pub fn press(&mut self, id: u64, at: Point, add: bool, now: Instant) -> bool {
        // SAFETY: fungsinya hanya membaca pengaturan mouse.
        let longest = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        let twice = self
            .last
            .is_some_and(|last| last.id == id && now - last.since <= longest && !add);
        self.selection.select(id, add);
        self.last = (!twice).then_some(Pressed { id, at, since: now });
        self.held = !twice;
        twice
    }

    /// Mouse bergerak ke titik itu. Mengembalikan `true` sekali, begitu itemnya mulai dibawa.
    pub fn drag(&mut self, to: Point) -> bool {
        let Some(last) = self.last.filter(|_| self.held) else {
            return false;
        };
        let carried = (to.x - last.at.x).hypot(to.y - last.at.y) > DRAG_DISTANCE;
        if carried {
            self.held = false;
            self.last = None;
        }
        carried
    }

    pub fn is_held(&self) -> bool {
        self.held
    }

    pub fn release(&mut self) {
        self.held = false;
    }

    /// Roda mouse diputar di atas deretan item. Mengembalikan `false` bila semuanya sudah terlihat.
    pub fn scroll(&mut self, point: Point, items: f64, still: bool, now: Instant) -> bool {
        if self.strip.fits() || !self.strip.area.contains(point) {
            return false;
        }
        self.strip.scroll_by(items * (ITEM.width + ITEM_GAP));
        let curve = Curve::Spring(RESIZING).when(!still);
        self.scroll.go(self.strip.scroll(), curve, now);
        true
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.scroll.is_moving(now)
    }

    pub fn selected(&self) -> Vec<Item> {
        self.selection.items(&self.shelf.store.borrow())
    }

    pub fn draw(
        &self,
        scene: &Scene,
        canvas: &Canvas,
        writer: &Writer,
        accent: Paint,
        now: Instant,
    ) -> Result<()> {
        for (area, radius, own) in [
            (scene.tile, RADII[0], Target::Share),
            (scene.panel, RADII[1], Target::Shelf),
        ] {
            let paint = if scene.target == Some(own) {
                accent
            } else {
                Paint::gray(1.0, 0.14)
            };
            canvas.dashed(area, radius, DASH_WIDTH, DASH, paint)?;
        }
        draw_share(scene, canvas, writer)?;
        if scene.items.is_empty() {
            return draw_hint(scene, canvas, writer);
        }
        canvas.within(scene.strip.area, |canvas| {
            let strip = scene.strip.scrolled(self.scroll.at(now));
            for (index, area) in strip.visible() {
                self.draw_item(&scene.items[index], area, canvas, writer, accent)?;
            }
            Ok(())
        })
    }

    fn draw_item(
        &self,
        item: &Shown,
        area: Rect,
        canvas: &Canvas,
        writer: &Writer,
        accent: Paint,
    ) -> Result<()> {
        if item.selected {
            canvas.rounded(area, ITEM_RADIUS, accent.faded(0.15));
            canvas.bordered(area, ITEM_RADIUS, 2.0, accent.faded(0.8));
        }
        let x = area.x + (area.width - ICON) / 2.0;
        let icon = Rect::new(x, area.y + ICON_TOP, ICON, ICON);
        self.draw_face(&item.face, icon, canvas, writer)?;
        let (side, bottom) = NAME_MARGINS;
        let size = Size::new(area.width - 2.0 * side, NAME_HEIGHT);
        let name = writer.label(&item.name, NAME, size)?;
        let y = area.y + area.height - bottom - NAME_HEIGHT;
        canvas.write_moving(&name, Point::new(area.x + side, y), WHITE);
        Ok(())
    }

    fn draw_face(&self, face: &Face, area: Rect, canvas: &Canvas, writer: &Writer) -> Result<()> {
        let icon = match face {
            Face::Picture(path) => match self.bitmaps.get(path) {
                Some(picture) => return canvas.whole_picture(picture, area, PICTURE_RADIUS),
                None => icons::FILE,
            },
            Face::Icon(icon) => *icon,
        };
        canvas.rounded(area, ITEM_RADIUS, Paint::gray(0.2, 1.0));
        canvas.write_centered(&writer.icon(icon, 24.0)?, area, WHITE);
        Ok(())
    }

    /// Ruang untuk `draw_carried`, dengan titik asal di tengah tepi atasnya.
    pub fn carried_area() -> Rect {
        let side = ICON + STACK_STEP * (STACK - 1) as f64 + BADGE;
        Rect::new(-side / 2.0, 0.0, side, side)
    }

    /// Gambar item yang terpilih selama dibawa: ditumpuk, dengan banyaknya di sudutnya.
    pub fn draw_carried(&self, canvas: &Canvas, writer: &Writer, accent: Paint) -> Result<()> {
        let items = self.selected();
        let all = Self::carried_area();
        let place = |index: usize| {
            let shift = index as f64 * STACK_STEP;
            Rect::new(
                all.x + BADGE / 2.0 + shift,
                all.y + BADGE / 2.0 + shift,
                ICON,
                ICON,
            )
        };
        for (index, item) in items.iter().enumerate().take(STACK).rev() {
            let face = match item {
                Item::File { path, .. } => Face::Picture(path.clone()),
                Item::Link { .. } => Face::Icon(icons::LINK),
                Item::Text { .. } => Face::Icon(icons::TEXT),
            };
            self.draw_face(&face, place(index), canvas, writer)?;
        }
        if items.len() > 1 {
            let first = place(0);
            let badge = Rect::new(first.x - BADGE / 2.0, first.y - BADGE / 2.0, BADGE, BADGE);
            canvas.rounded(badge, BADGE / 2.0, accent);
            let count = writer.line(&items.len().to_string(), Font::Bold(12.0))?;
            canvas.write_centered(&count, badge, WHITE.visible_on(accent));
        }
        Ok(())
    }
}

fn draw_share(scene: &Scene, canvas: &Canvas, writer: &Writer) -> Result<()> {
    let tile = scene.tile;
    let label = writer.cut(scene.share, SHARE, tile.width - 2.0 * DASH)?;
    let height = SHARE_CIRCLE + 5.0 + label.size.height;
    let circle = Rect::new(
        tile.x + (tile.width - SHARE_CIRCLE) / 2.0,
        tile.y + (tile.height - height) / 2.0,
        SHARE_CIRCLE,
        SHARE_CIRCLE,
    );
    canvas.rounded(circle, SHARE_CIRCLE / 2.0, Paint::gray(1.0, 0.09));
    let icon = writer.icon(icons::SHARE, SHARE_ICON)?;
    canvas.write_centered(&icon, circle, Paint::gray(1.0, 0.65));
    let at = Point::new(
        tile.x + (tile.width - label.size.width) / 2.0,
        circle.y + SHARE_CIRCLE + 5.0,
    );
    canvas.write(&label, at, Paint::gray(1.0, 0.8));
    Ok(())
}

fn draw_hint(scene: &Scene, canvas: &Canvas, writer: &Writer) -> Result<()> {
    let panel = scene.panel;
    let middle = panel.y + panel.height / 2.0;
    let icon = Rect::new(panel.x, middle - 28.0, panel.width, 28.0);
    canvas.write_centered(&writer.icon(icons::DROP, 22.0)?, icon, GRAY);
    let hint = Rect::new(panel.x, middle + 8.0, panel.width, 22.0);
    let text = writer.cut(scene.hint, HINT, panel.width - 2.0 * DASH)?;
    canvas.write_centered(&text, hint, GRAY);
    Ok(())
}
