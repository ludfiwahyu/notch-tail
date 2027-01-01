//! Jendela notch: membuka dan menutup mengikuti kursor, serta menampilkan sampul, visualizer, dan
//! lirik.

mod closed;
pub mod displays;
mod face;
mod motion;
mod notice;
mod open;
#[cfg(test)]
pub mod pictures;

use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use notch_tail_core::components::press::Press;
use notch_tail_core::features::lyrics::overlay::SHADOW as CONTENT_SHADOW;
use notch_tail_core::features::music::sync::State;
use notch_tail_core::features::shelf::strip::{Target, next_tab};
use notch_tail_core::notch::geometry::{
    Hover, Layout, PAD_RADII, Point, Pointer, Rect, Sides, Tab,
};
use notch_tail_core::notch::gesture::Swipe;
use notch_tail_core::utils::time::{Brief, Linger};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_CONTROL};
use windows::core::{Result, init_sta};

use crate::components::button::icons;
use crate::components::marquee::Marquee;
use crate::components::panel::Panel;
use crate::components::popup;
use crate::components::scrubber::value_at;
use crate::features::battery;
use crate::features::hud::{Hud, Kind};
use crate::features::lyrics::layout::NEXT_OPACITY;
use crate::features::lyrics::view::LyricView;
use crate::features::mirror::{self, Camera, Mirror};
use crate::features::music::Playback;
use crate::features::music::artwork::{self, Artwork, Picture};
use crate::features::music::peek::Peek;
use crate::features::music::view::{ARTIST, GRAY, PlayerView, Slider, TITLE};
use crate::features::music::visualizer::{self, Bars};
use crate::features::shelf::drag::Stamp;
use crate::features::shelf::drop::{Landing, Registration};
use crate::features::shelf::view::View;
use crate::features::shelf::{Item, Selection, Shelf};
use crate::notch::displays::Place;
use crate::notch::motion::{Look, Motion};
use crate::notch::notice::Notice;
use crate::notch::open::Home;
pub use crate::notch::open::tallest_lyrics;
use crate::settings::{Backdrop, Control, FONT_SIZES, Front, Preview, Settings};
use crate::utils::animation::{Animated, Curve, RESIZING, reduce_motion};
use crate::utils::drawing::{BLACK, Canvas, Paint, WHITE};
use crate::utils::spaces::Cover;
use crate::utils::surface::Surface;
use crate::utils::theme;
use crate::utils::{apps, drawing, window};

const SHADOW_RADIUS: f64 = 6.0;
/// Jarak popup dari notch di atasnya.
const POPUP_GAP: f64 = 12.0;
/// Cahaya sewarna sampul di belakangnya.
const GLOW_RADIUS: f64 = 32.0;
/// Warna pengganti selama lagu belum punya sampul.
const NO_TINT: [f64; 3] = [0.65; 3];
/// Notch yang dibuka lewat pintasan menutup lagi setelah ini, kecuali kursor ada di atasnya.
const SHORTCUT_DURATION: Duration = Duration::from_secs(3);
/// Setelah pengaturannya diubah, notch tetap di depan jendela pengaturan selama ini.
const CHANGE_DURATION: Duration = Duration::from_secs(1);
/// Jarak gulir satu gerigi roda mouse untuk membuka dan menutup notch, dalam poin.
const WHEEL_STEP: f64 = 100.0;
/// Sisi ikon aplikasi pemutar dalam piksel, cukup untuk skala 200%.
const APP_ICON_SIDE: i32 = 64;

/// Yang diminta pengguna lewat tombol di notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Control(Control),
    /// Pindah ke posisi itu, dalam milidetik.
    Seek(i64),
    /// Volume pemutarnya, 0 sampai 100.
    Volume(i64),
    /// Volume Windows atau kecerahan layar, 0 sampai 100.
    Level(Kind, i64),
    /// Rincian baterai.
    Battery,
    /// Menampilkan aplikasi yang memutar lagunya.
    OpenPlayer,
    Refetch,
    /// Menampilkan atau menutup cermin.
    Mirror,
    /// Menyalakan atau mematikan kameranya.
    TapMirror,
    /// Pemutar atau rak file.
    Tab(Tab),
    /// Memilih file untuk dibagikan.
    ShareFiles,
    /// Membuka item yang terpilih di rak.
    OpenItems,
    /// Item yang terpilih mulai dibawa keluar dari rak.
    CarryItems,
    Settings,
    /// Lirik diseret keluar dari notch, lalu dilepas.
    DragLyrics,
    DropLyrics,
}

/// Yang berlaku selama satu tick.
struct Tick<'a> {
    state: &'a State,
    settings: &'a Settings,
    place: &'a Place,
    preview: Option<Preview>,
    reduce_motion: bool,
    now: Instant,
}

/// Yang tampil sekarang, selain liriknya.
#[derive(Clone, Debug, PartialEq)]
struct Scene {
    look: Look,
    bars: Bars,
    bars_paint: Paint,
    title_paint: Paint,
    /// Wajahnya berkedip.
    blinking: bool,
}

/// Ikon aplikasi pemutar. Dibaca di thread lain, karena pembacaannya bisa lama.
#[derive(Default)]
struct AppIcon {
    /// ID aplikasinya.
    app: String,
    coming: Option<Receiver<Picture>>,
    picture: Option<ID2D1Bitmap1>,
}

pub struct Notch {
    /// Dicabut sebelum jendelanya dihancurkan.
    registration: Option<Registration>,
    panel: Panel,
    writer: drawing::Writer,
    /// `None` bila harus dibuat ulang.
    surface: Option<Surface>,
    place: Option<Place>,
    /// Sampul yang sedang tampil, dan alamatnya.
    picture: Option<ID2D1Bitmap1>,
    artwork: Option<String>,
    tint: [f64; 3],
    app_icon: AppIcon,
    /// Warna aksen Windows.
    accent: Paint,

    scene: Option<Scene>,
    motion: Option<Motion>,
    /// Isi notch yang terbuka. Tetap ada selama isinya memudar.
    home: Option<Home>,
    open_lyrics: LyricView,
    /// Lirik di bawah notch, atau baris yang sedang dinyanyikan di kirinya.
    closed_lyrics: LyricView,
    /// Baris berikutnya di kanan notch.
    closed_next: LyricView,
    /// Judul lagu dan artis di notch yang terbuka.
    titles: [Marquee; 2],
    /// Judul lagu yang tampil sebentar di notch yang tertutup.
    peek: Peek,
    hud: Hud,
    notice: Notice,
    battery: battery::Watch,
    mirror: Mirror,
    /// Gambar terakhir dari kamera. Tetap ada selama notch-nya menutup.
    reflection: Option<ID2D1Bitmap1>,

    tab: Tab,
    /// Latar tab yang dipilih.
    tab_mark: Animated<Rect>,
    shelf: View,
    /// Yang sedang dibawa ke notch ini.
    landing: Rc<Landing>,
    /// Tombol mouse yang sekarang ditekan mulai ditekan di luar notch, jadi bisa sedang membawa
    /// sesuatu ke sini.
    pressed_outside: bool,

    hover: Hover,
    clicked: bool,
    /// Ada dari tombol mouse ditekan di atas notch sampai dilepas.
    press: Press,
    /// Yang ditekan adalah liriknya, yang bisa diseret keluar.
    moves_lyrics: bool,
    /// Tombol yang sedang ditekan.
    pressed: Option<Action>,
    /// Slider yang sedang digeser, dan nilai yang dituju.
    dragged: Option<(Slider, i64)>,
    volume_open: bool,
    swipe: Swipe,
    /// Seberapa jauh gerakan membuka atau menutup yang sedang berjalan.
    progress: f64,
    /// Notch yang dibuka lewat pintasan tetap terbuka sebentar.
    held: Brief,
    /// Dibuka lewat pintasan, jadi bisa dipakai walaupun terkunci, sampai tertutup lagi.
    summoned: bool,
    /// Tombol untuk meraih notch yang terkunci sedang ditahan.
    pub unlocked: bool,
    /// Menunya sedang terbuka, jadi notch yang terbuka tidak ditutup.
    pub menu_open: bool,
    /// Jendela pengaturan atau editor lirik yang sedang dipakai. Notch yang melayang mengalah
    /// padanya.
    pub in_use: Option<HWND>,
    /// Kursor berada di atas jendela itu.
    yields: bool,
    /// Pengaturannya baru saja diubah, jadi hasilnya harus terlihat.
    changed: Brief,
    /// Yang diperlihatkan selama jendela pengaturan terbuka.
    pub preview: Option<Preview>,
    playing: Linger,
    singing: Linger,
    /// ID lagu terakhir, dan apakah sedang diputar.
    heard: (String, bool),
    cover: Cover,

    /// Notch sedang disembunyikan.
    hidden: bool,

    started: Instant,
    drawn_at: Option<Instant>,
    /// Ada yang berubah sejak gambar terakhir.
    dirty: bool,
}

impl Notch {
    pub fn new(panel: Panel, shelf: Rc<Shelf>) -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            registration: None,
            panel,
            writer: drawing::Writer::new()?,
            surface: None,
            place: None,
            picture: None,
            artwork: None,
            tint: NO_TINT,
            app_icon: AppIcon::default(),
            accent: accent(),
            scene: None,
            motion: None,
            home: None,
            open_lyrics: LyricView::new(now),
            closed_lyrics: LyricView::new(now),
            closed_next: LyricView::new(now),
            titles: [TITLE, ARTIST].map(|font| Marquee::new(font, now)),
            peek: Peek::new(now),
            hud: Hud::new(now),
            notice: Notice::new(now),
            battery: battery::Watch::new(battery::read()),
            mirror: Mirror::default(),
            reflection: None,
            tab: Tab::default(),
            tab_mark: Animated::new(Rect::default(), now),
            shelf: View::new(shelf, now),
            landing: Rc::default(),
            pressed_outside: false,
            hover: Hover::new(now),
            clicked: false,
            press: Press::default(),
            moves_lyrics: false,
            pressed: None,
            dragged: None,
            volume_open: false,
            swipe: Swipe::default(),
            progress: 0.0,
            held: Brief::default(),
            summoned: false,
            unlocked: false,
            menu_open: false,
            in_use: None,
            yields: false,
            changed: Brief::default(),
            preview: None,
            playing: Linger::default(),
            singing: Linger::default(),
            heard: (String::new(), false),
            cover: Cover::default(),
            hidden: false,
            started: now,
            drawn_at: None,
            dirty: false,
        })
    }

    pub fn is_open(&self) -> bool {
        self.hover.open
    }

    /// File, tautan, dan teks bisa dibawa ke notch ini dengan mouse.
    pub fn accept_drops(&mut self, shelf: &Rc<Shelf>) {
        match Registration::new(self.panel.window, &self.landing, shelf) {
            Ok(registration) => self.registration = Some(registration),
            Err(error) => eprintln!("rak tidak bisa menerima file: {error}"),
        }
    }

    /// Yang baru saja dilepas di notch ini.
    pub fn take_drop(&self) -> Option<(Target, Vec<Item>)> {
        self.landing.take()
    }

    pub fn window(&self) -> HWND {
        self.panel.window
    }

    /// Item yang terpilih di rak.
    pub fn selected_items(&self) -> Vec<Item> {
        self.shelf.selected()
    }

    /// Kursor berada di atas item rak.
    pub fn can_pick(&self) -> bool {
        self.item_under_cursor().is_some()
    }

    /// Memilih item di bawah kursor. Item lain tetap terpilih bila item itu sudah termasuk.
    pub fn pick(&mut self) {
        if let Some(id) = self.item_under_cursor() {
            self.shelf.selection.select(id, false);
            self.dirty = true;
        }
    }

    fn item_under_cursor(&self) -> Option<u64> {
        self.shelf_item_at(self.mouse()?, Instant::now())
    }

    pub fn selection(&self) -> &Selection {
        &self.shelf.selection
    }

    /// Gambar item yang terpilih, untuk di bawah kursor selama dibawa.
    pub fn stamp(&self) -> Option<Stamp> {
        let (surface, place) = (self.surface.as_ref()?, self.place.as_ref()?);
        let RECT {
            left, top, right, ..
        } = place.window;
        // Di tengah atas jendelanya, di mana pun notch-nya berada.
        let middle = place.locate(POINT {
            x: left + (right - left) / 2,
            y: top,
        });
        let drawn = surface.picture(|canvas| {
            canvas.scaled(middle, 1.0, |canvas| {
                self.shelf.draw_carried(canvas, &self.writer, self.accent)
            })
        });
        let (pixels, row) = drawn
            .inspect_err(|error| eprintln!("yang dibawa gagal digambar: {error}"))
            .ok()?;
        let area = View::carried_area();
        let side = (area.width * place.pixels).ceil() as usize;
        let left = (row / 2).saturating_sub(side / 2);
        let lines = pixels.chunks_exact(row).take(side);
        Some(Stamp {
            pixels: lines
                .flat_map(|line| &line[left..left + side])
                .copied()
                .collect(),
            width: side,
        })
    }

    /// Layar notch, dan batas bawah notch yang paling tinggi di layar itu, dalam piksel. Notch yang
    /// melayang tidak membatasi apa pun.
    pub fn lowest(&self) -> Option<(RECT, i32)> {
        let Place {
            screen,
            window,
            spot,
            ..
        } = self.place.as_ref()?;
        let lowest = if spot.floats() {
            screen.top
        } else {
            window.bottom
        };
        Some((*screen, lowest))
    }

    /// Tempat popup tepat di bawah notch yang sedang tampil, atau di atasnya.
    pub fn beside(&self) -> Option<popup::Place> {
        let height = self.scene.as_ref().map(|scene| scene.look.layout.height);
        let area = Rect::new(0.0, 0.0, 0.0, height.unwrap_or_default());
        self.popup_beside(area, POPUP_GAP)
    }

    /// Tempat popup di bawah atau di atas bagian notch itu, sejauh `gap`.
    fn popup_beside(&self, area: Rect, gap: f64) -> Option<popup::Place> {
        let place = self.place.as_ref()?;
        let on_screen = |y| {
            let point = Point::new(area.x + area.width / 2.0, y);
            place.on_screen(self.origin() + point)
        };
        let (middle, above) = on_screen(area.y - gap);
        let (_, below) = on_screen(area.y + area.height + gap);
        Some(popup::Place::Beside {
            middle,
            above,
            below,
        })
    }

    /// Tengah tepi atas notch yang sedang tampil, dihitung dari tengah tepi atas layar.
    fn origin(&self) -> Point {
        let scene = self.scene.as_ref();
        scene.map_or(Point::ZERO, |scene| scene.look.layout.at)
    }

    /// Kursor sedang berada di layar notch ini.
    pub fn has_cursor(&self) -> bool {
        let place = self.place.as_ref();
        place.is_some_and(|place| window::has_cursor(place.screen))
    }

    /// Mengikuti warna aksen Windows, dan layar yang dipasang, dicabut, atau berubah skalanya.
    /// Tanpa `place` notch-nya menghilang.
    pub fn move_to(&mut self, place: Option<Place>, settings: &Settings) -> Result<()> {
        self.accent = accent();
        self.panel.hide_in_recordings(settings.hide_in_recordings);
        if self.place == place {
            return Ok(());
        }
        let Some(new) = &place else {
            self.panel.show(false);
            self.place = None;
            self.mirror.stop();
            self.forget_surface();
            return Ok(());
        };
        self.panel.place(new.window)?;
        let extent = new.extent();
        // Di tempat lain semuanya disusun ulang tanpa animasi di tick berikutnya.
        if self.place.as_ref().map(|old| (old.screen, old.spot)) != Some((new.screen, new.spot)) {
            self.scene = None;
        }
        if self.place.as_ref().map(Place::extent) != Some(extent)
            && let Some(surface) = &mut self.surface
            && let Err(error) = surface.resize(&extent)
        {
            eprintln!("gambar dibuat ulang: {error}");
            self.forget_surface();
        }
        self.place = place;
        self.dirty = true;
        Ok(())
    }

    /// Kartu grafisnya berganti.
    fn forget_surface(&mut self) {
        self.picture = None;
        self.artwork = None;
        self.app_icon = AppIcon::default();
        self.reflection = None;
        self.shelf.forget_pictures();
        self.surface = None;
    }

    /// Pintasan untuk membuka atau menutup notch.
    pub fn toggle_open(&mut self, now: Instant) {
        if self.hover.open {
            self.hover.dismiss();
            self.held.stop();
        } else {
            self.held.start(SHORTCUT_DURATION, now);
            self.summoned = true;
        }
    }

    /// Mouse tidak bisa meraih notch, misalnya selama main game.
    fn is_locked(&self, settings: &Settings) -> bool {
        self.yields || !self.summoned && settings.is_locked(self.cover.front(), self.unlocked)
    }

    /// Notch yang melayang mengalah pada jendela yang sedang dipakai, supaya semua isi jendela itu
    /// bisa dilihat dan diklik. Setelah pengaturannya diubah, notch-nya sebentar di depan.
    fn make_way(&mut self, place: &Place, now: Instant) {
        // Popup yang sedang terbuka dipakai bersama jendelanya, dan tetap di atas notch.
        if self.menu_open {
            return;
        }
        if self.changed.is_active(now) && window::is_pressed() {
            self.changed.start(CHANGE_DURATION, now);
        }
        let window = self.in_use.filter(|_| place.spot.floats());
        self.yields = window.is_some_and(|window| window::has_cursor(window::area(window)));
        let window = window.filter(|_| !self.changed.is_active(now));
        self.panel.stay_behind(window);
    }

    /// Pengaturannya baru saja diubah.
    pub fn show_change(&self, now: Instant) {
        self.changed.start(CHANGE_DURATION, now);
    }

    /// Jendela pengaturan yang tertinggal di belakang permainan atau film tidak membuka notch di
    /// atasnya.
    fn shown_preview(&self) -> Option<Preview> {
        let Front { covers, game } = self.cover.front();
        self.preview.filter(|_| !covers && !game)
    }

    /// Memperlihatkan judul lagu dari awal, setelah tampilannya diatur.
    pub fn show_title(&self, now: Instant) {
        self.peek.start(now);
    }

    /// Pintasan untuk menampilkan atau menyembunyikan judul lagu.
    pub fn toggle_peek(&self, now: Instant) {
        if self.peek.is_active(now) {
            self.peek.stop();
        } else {
            self.peek.start(now);
        }
    }

    /// Volume atau kecerahan baru saja diubah. `level` antara 0 dan 1.
    pub fn show_level(&mut self, kind: Kind, level: f32, now: Instant) {
        self.hud.show(kind, (level * 100.0).round() as i64, now);
    }

    fn is_showing_level(&self, now: Instant) -> bool {
        self.hud.is_active(now) || self.is_dragging(Slider::Level)
    }

    fn is_dragging(&self, slider: Slider) -> bool {
        self.dragged.is_some_and(|(dragged, _)| dragged == slider)
    }

    /// Notch tidak terlihat, karena layarnya dicabut atau tertutup aplikasi layar penuh.
    pub fn is_hidden(&self) -> bool {
        self.hidden || self.place.is_none()
    }

    /// Tempat popup di bawah atau di atas baterai di notch yang terbuka.
    pub fn beside_battery(&self) -> Option<popup::Place> {
        let (area, _) = self.home.as_ref()?.battery?;
        self.popup_beside(area, 0.0)
    }

    pub fn toggle_mirror(&mut self) {
        self.tab = Tab::Player;
        self.mirror.toggle();
    }

    /// Mengembalikan `true` bila izin kameranya harus diubah di pengaturan Windows.
    pub fn tap_mirror(&mut self) -> bool {
        self.mirror.tap()
    }

    /// Roda mouse diputar di atas notch. `notches` positif ke atas.
    pub fn scroll(&mut self, notches: f64, now: Instant) {
        if !self.scroll_shelf(-notches, now) {
            self.swipe.scroll((0.0, -notches * WHEEL_STEP), now);
        }
    }

    /// Menggeser deretan item di rak. `false` bila kursornya di luar deretan itu.
    pub fn scroll_shelf(&mut self, items: f64, now: Instant) -> bool {
        let Some(mouse) = self.mouse().filter(|_| self.shows_shelf()) else {
            return false;
        };
        let scrolled = self.shelf.scroll(mouse, items, reduce_motion(), now);
        self.dirty |= scrolled;
        scrolled
    }

    fn shows_shelf(&self) -> bool {
        self.hover.open && self.tab == Tab::Shelf
    }

    /// Dipanggil tiap tick.
    pub fn update(&mut self, state: &State, settings: &Settings, now: Instant) -> Result<()> {
        let Some(place) = self.place.clone() else {
            return Ok(());
        };
        let app = state.playback().map(|song| song.app.as_str());
        let (window, choice) = (self.panel.window, settings.fullscreen);
        let hidden = self.cover.hides(place.screen, window, choice, app, now);
        self.hidden = hidden;
        self.panel.show(!hidden);
        if hidden {
            self.hover = Hover::new(now);
            self.dragged = None;
            self.mirror.stop();
            return Ok(());
        }
        if self.surface.is_none() {
            self.surface = Some(Surface::new(self.panel.window, &place.extent())?);
            self.dirty = true;
        }
        self.watch_battery(settings, now);
        self.watch_song(state.playback(), settings, now);
        let mouse = place.locate(cursor()) - self.origin();
        let was_open = self.hover.open;
        let reduce_motion = reduce_motion();
        self.landing.enabled.set(settings.shelf);
        self.make_way(&place, now);
        self.follow_mouse(mouse, settings, !reduce_motion, now);
        let open = self.hover.open;
        if !settings.shelf {
            self.tab = Tab::Player;
        } else if open && !was_open {
            self.shelf.clean_up();
        }
        if !open {
            self.tab = next_tab(self.tab, settings, self.shelf.is_empty());
        }
        if open != was_open {
            for lyrics in [
                &mut self.open_lyrics,
                &mut self.closed_lyrics,
                &mut self.closed_next,
            ] {
                lyrics.skip_roll();
            }
            if !open {
                self.mirror.stop();
            }
            // Popup yang sedang terbuka tetap di atasnya.
            if open && !self.menu_open {
                self.panel.raise();
            }
        }

        let tick = Tick {
            state,
            settings,
            place: &place,
            preview: self.shown_preview(),
            reduce_motion,
            now,
        };
        self.show(&tick, mouse)
    }

    fn watch_battery(&mut self, settings: &Settings, now: Instant) {
        let text = settings.language.strings();
        let news = self.battery.update(battery::read, text, now);
        if let (Some(news), Some(battery)) = (news, self.battery.battery())
            && settings.power_notices
        {
            let picture = battery::Picture {
                battery,
                percentage: true,
                icons: true,
            };
            self.notice.show(news, picture, now);
        }
    }

    /// Judul lagu tampil sebentar saat lagunya berganti atau dilanjutkan.
    fn watch_song(&mut self, song: Option<&Playback>, settings: &Settings, now: Instant) {
        let playing = song.is_some_and(|song| song.playing);
        let id = song.map_or("", |song| &song.track.id);
        if (self.heard.0.as_str(), self.heard.1) == (id, playing) {
            return;
        }
        if settings.peek && playing {
            self.peek.start(now);
        }
        if self.heard.0 != id {
            // Lebar liriknya dihitung dari awal.
            self.closed_lyrics.forget_width();
            self.closed_next.forget_width();
        }
        self.heard = (id.to_string(), playing);
    }

    /// Menyusun isi notch untuk lagu dan pengaturan saat ini.
    fn show(&mut self, tick: &Tick, mouse: Point) -> Result<()> {
        let &Tick {
            state,
            settings,
            now,
            ..
        } = tick;
        self.show_artwork(state.artwork().map(AsRef::as_ref))?;
        self.show_app(state.playback())?;

        let open = self.hover.open;
        let layout = if open {
            let (layout, home) = self.show_open(tick, mouse)?;
            if self.home.as_ref() != Some(&home) {
                self.home = Some(home);
                self.dirty = true;
            }
            layout
        } else {
            self.show_closed(tick)?
        };
        let layout = tick.place.spot.settle(layout);
        let playing = state.playback().is_some_and(|song| song.playing);
        let color = if settings.colored_bars {
            self.tint
        } else {
            NO_TINT
        };
        let scene = Scene {
            look: Look {
                layout,
                closed: tick.place.closed,
                backdrop: settings.backdrop,
                darkness: settings.darkness(),
                raised: settings.shadow
                    && settings.backdrop == Backdrop::Black
                    && (open || self.hover.inside),
                glowing: settings.glow
                    && playing
                    && open
                    && self.tab == Tab::Player
                    && layout.art_opacity > 0.0,
                singing: layout.has_closed_lyrics(),
            },
            bars: Bars::new(playing && !open, tick.reduce_motion),
            bars_paint: Paint::new(color, 1.0),
            title_paint: if settings.tint {
                Paint::new(self.tint, 1.0)
            } else {
                GRAY
            },
            blinking: layout.sides == Sides::Face && !tick.reduce_motion,
        };
        self.arrange(scene, !tick.reduce_motion, now);
        self.show_news(layout, tick)
    }

    /// Menggerakkan semua bagian ke susunan yang baru.
    fn arrange(&mut self, scene: Scene, animated: bool, now: Instant) {
        if self.scene.as_ref() == Some(&scene) {
            return;
        }
        let old = self.scene.as_ref().map(|old| old.look);
        let look = scene.look;
        // Tanpa susunan sebelumnya tidak ada yang bisa digerakkan.
        match (&mut self.motion, old) {
            (Some(motion), Some(old)) => motion.go(look, old.layout.open, animated, now),
            _ => self.motion = Some(Motion::new(look, now)),
        }
        // Lirik ikut bergerak bersama bentuk notch, kecuali kalau baru muncul.
        let spring = Curve::Spring(RESIZING).when(animated);
        let layout = look.layout;
        if layout.open {
            let curve = spring.when(old.is_some_and(|old| old.layout.open));
            self.open_lyrics.place(layout.lyrics, curve, now);
        } else if look.singing {
            let curve = spring.when(old.is_some_and(|old| old.singing));
            self.closed_lyrics.place(layout.lyrics, curve, now);
            if layout.next != Rect::default() {
                self.closed_next.place(layout.next, curve, now);
            }
        }
        self.scene = Some(scene);
        self.dirty = true;
    }

    fn show_artwork(&mut self, artwork: Option<&Artwork>) -> Result<()> {
        let url = artwork.map(|artwork| artwork.url.as_str());
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        if self.artwork.as_deref() == url {
            return Ok(());
        }
        let picture = artwork.and_then(|artwork| artwork::decode(&artwork.data));
        self.tint = picture.as_ref().map_or(NO_TINT, |picture| picture.tint);
        self.picture = picture
            .map(|picture| {
                let canvas = &surface.canvas;
                canvas.bitmap(&picture.pixels, picture.width, picture.height)
            })
            .transpose()?;
        self.artwork = url.map(str::to_string);
        self.dirty = true;
        Ok(())
    }

    /// Ikon aplikasi yang memutar lagunya, di sudut sampul.
    fn show_app(&mut self, song: Option<&Playback>) -> Result<()> {
        let icon = &mut self.app_icon;
        if let Some(song) = song
            && icon.app != song.app
        {
            let (sender, coming) = mpsc::channel();
            let app = song.app.clone();
            *icon = AppIcon {
                app: app.clone(),
                coming: Some(coming),
                picture: None,
            };
            thread::spawn(move || {
                let picture = init_sta()
                    .ok()
                    .and_then(|_| apps::icon(&app, APP_ICON_SIDE));
                // Gagal hanya bila lagunya sudah berasal dari aplikasi lain.
                let _ = picture.map(|picture| sender.send(picture));
            });
            self.dirty = true;
        }
        let picture = icon.coming.as_ref().and_then(|icon| icon.try_recv().ok());
        if let (Some(picture), Some(surface)) = (picture, &self.surface) {
            let canvas = &surface.canvas;
            icon.picture = Some(canvas.bitmap(&picture.pixels, picture.width, picture.height)?);
            icon.coming = None;
            self.dirty = true;
        }
        Ok(())
    }

    fn follow_mouse(&mut self, mouse: Point, settings: &Settings, animated: bool, now: Instant) {
        let pressed = window::is_pressed();
        // Jendela lain bisa mengambil alih mouse sebelum tombolnya dilepas.
        if !pressed {
            self.dragged = None;
            self.press.end();
            self.shelf.release();
            self.landing.leave();
        }
        let mut clicked = std::mem::take(&mut self.clicked);
        match self.follow_swipe(settings, animated, now) {
            Some(true) => clicked = true,
            Some(false) => {
                self.hover.dismiss();
                self.held.stop();
            }
            None => {}
        }
        let carrying = self.landing.is_over();
        // Jendela yang di-drag melewati notch tidak membukanya.
        let passing = !self.hover.open && !clicked && pressed && !carrying;
        let layout = self.scene.as_ref().map(|scene| scene.look.layout);
        let landing = layout.map(|layout| {
            if settings.wide_drop {
                layout.drop_area()
            } else {
                layout.hover_area()
            }
        });
        let near = landing.is_some_and(|area| area.contains(mouse));
        let area = if carrying {
            landing
        } else {
            layout.map(Layout::hover_area)
        };
        // Kursor di popup yang menutupi notch juga tidak membukanya.
        let covered = self.menu_open && !self.hover.open;
        let locked = self.is_locked(settings);
        let inside =
            !passing && !covered && !locked && area.is_some_and(|area| area.contains(mouse));
        if carrying && inside {
            self.tab = Tab::Shelf;
            clicked |= !self.hover.open;
        }
        if !pressed {
            self.pressed_outside = !near;
        }
        let dragging = self.dragged.is_some();
        // HUD dan judul lagu di bawah kursor tidak langsung tertutup oleh notch yang membuka.
        let busy = self.is_showing_level(now) || self.peek.is_active(now);
        self.hover.update(
            Pointer {
                inside,
                clicked,
                hold: self.shown_preview() == Some(Preview::Open)
                    || self.held.is_active(now)
                    || (dragging || self.menu_open) && self.hover.open,
                delay: (settings.open_on_hover && !busy)
                    .then(|| Duration::from_secs_f64(settings.hover_delay)),
            },
            now,
        );
        self.summoned &= self.hover.open;
        // Lirik di bawah notch yang tertutup tidak membuka notch, tetapi bisa diklik dan diseret. Di
        // luar semua itu, klik tembus ke jendela di belakangnya.
        let on_lyrics = layout.is_some_and(|layout| layout.has_lyrics_at(mouse));
        let held = dragging || self.press.is_held();
        // Windows hanya menawarkan yang sedang dibawa ke jendela yang bisa diklik.
        let receives = settings.shelf && pressed && self.pressed_outside && near;
        self.panel
            .set_clickable(held || !locked && (inside || on_lyrics || receives));
    }

    /// Menggulir ke bawah membuka notch, ke atas menutupnya. Mengembalikan `true` atau `false`
    /// begitu jaraknya cukup.
    fn follow_swipe(&mut self, settings: &Settings, animated: bool, now: Instant) -> Option<bool> {
        let open = self.hover.open;
        let turn = self.swipe.follow(open, settings, now);
        if self.progress != turn.progress
            && let Some(motion) = &mut self.motion
        {
            self.progress = turn.progress;
            motion.swipe(turn.progress, open, animated, now);
            self.dirty = true;
        }
        turn.opens
    }

    /// Tombol mouse ditekan di atas notch. Mengembalikan yang langsung berubah.
    pub fn press(&mut self) -> Option<Action> {
        let mouse = self.mouse()?;
        self.press.begin(mouse);
        self.moves_lyrics = self.has_draggable_lyrics_at(mouse);
        if self.moves_lyrics {
            // SAFETY: jendelanya milik notch ini. Dilepas lagi di `release`.
            unsafe { SetCapture(self.panel.window) };
        }
        self.pressed = self.button_at(mouse);
        if let Some(action) = self.press_item(mouse) {
            return action;
        }
        let (slider, area, max) = self.slider(|_, area| area.contains(mouse))?;
        let value = value_at(area, mouse, max);
        self.dragged = Some((slider, value));
        // SAFETY: jendelanya milik notch ini. Dilepas lagi di `release`.
        unsafe { SetCapture(self.panel.window) };
        self.live(slider, value)
    }

    /// Mouse bergerak di atas notch. Mengembalikan yang langsung berubah.
    pub fn drag(&mut self) -> Option<Action> {
        let mouse = self.mouse()?;
        if self.press.is_held() && self.press.follow(mouse) && self.moves_lyrics {
            return Some(Action::DragLyrics);
        }
        if self.shelf.drag(mouse) {
            self.press.end();
            // Yang dibawa boleh kembali ke notch, misalnya untuk dibagikan.
            self.pressed_outside = true;
            // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
            let _ = unsafe { ReleaseCapture() };
            return Some(Action::CarryItems);
        }
        let (slider, old) = self.dragged?;
        let (_, area, max) = self.slider(|other, _| other == slider)?;
        let value = value_at(area, mouse, max);
        self.dragged = Some((slider, value));
        self.live(slider, value).filter(|_| value != old)
    }

    /// Item rak di titik itu ditekan. `None` bila tidak ada item di sana.
    fn press_item(&mut self, mouse: Point) -> Option<Option<Action>> {
        let now = Instant::now();
        let id = self.shelf_item_at(mouse, now)?;
        let add = window::is_down(VK_CONTROL);
        let twice = self.shelf.press(id, mouse, add, now);
        self.dirty = true;
        // SAFETY: jendelanya milik notch ini. Dilepas lagi di `drag` atau `release`.
        unsafe { SetCapture(self.panel.window) };
        Some(twice.then_some(Action::OpenItems))
    }

    fn shelf_item_at(&self, mouse: Point, now: Instant) -> Option<u64> {
        self.shows_shelf()
            .then(|| self.shelf.at(mouse, now))
            .flatten()
    }

    /// Yang berubah selama slider-nya masih digeser. Posisi lagu baru berubah setelah dilepas.
    fn live(&mut self, slider: Slider, value: i64) -> Option<Action> {
        match slider {
            Slider::Position => None,
            Slider::Volume => Some(Action::Volume(value)),
            Slider::Level => {
                let kind = self.hud.kind()?;
                self.hud.show(kind, value, Instant::now());
                Some(Action::Level(kind, value))
            }
        }
    }

    /// Tombol mouse dilepas. Mengembalikan yang diminta pengguna.
    pub fn release(&mut self) -> Option<Action> {
        self.drag();
        let pressed = self.pressed.take();
        let was_dragged = self.press.end();
        if std::mem::take(&mut self.moves_lyrics) {
            // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
            let _ = unsafe { ReleaseCapture() };
            if was_dragged {
                return Some(Action::DropLyrics);
            }
        }
        if let Some((slider, value)) = self.dragged.take() {
            // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
            let _ = unsafe { ReleaseCapture() };
            return self.live(slider, value).or(Some(Action::Seek(value)));
        }
        if !self.hover.open {
            self.clicked = true;
            return None;
        }
        let mouse = self.mouse()?;
        if self.tab == Tab::Shelf && pressed.is_none() {
            // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
            let _ = unsafe { ReleaseCapture() };
            let on_item = self.shelf.is_held();
            self.shelf.release();
            if !on_item && self.shelf_item_at(mouse, Instant::now()).is_none() {
                self.shelf.selection.clear();
            }
        }
        let action = pressed.filter(|pressed| self.button_at(mouse) == Some(*pressed))?;
        if action == Action::Control(Control::Volume) {
            self.volume_open = !self.volume_open;
            return None;
        }
        if let Action::Tab(tab) = action {
            self.tab = tab;
            return None;
        }
        Some(action)
    }

    /// Lirik di titik itu bisa diseret keluar dari notch.
    fn has_draggable_lyrics_at(&self, mouse: Point) -> bool {
        let layout = self.scene.as_ref().map(|scene| scene.look.layout);
        // Tempatnya bisa berisi keterangan, misalnya bahwa liriknya tidak ditemukan.
        layout.is_some_and(|layout| {
            layout.has_lyrics_at(mouse) && !(layout.open && self.open_lyrics.is_empty())
        })
    }

    /// Lirik yang dilepas di titik itu, dalam piksel layar, kembali ke notch ini.
    pub fn accepts_lyrics(&self, (x, y): (i32, i32)) -> bool {
        let (Some(place), Some(scene)) = (&self.place, &self.scene) else {
            return false;
        };
        let area = scene.look.layout.drop_area();
        !self.hidden && area.contains(place.locate(POINT { x, y }) - self.origin())
    }

    /// Kursor, dihitung dari tengah tepi atas notch.
    fn mouse(&self) -> Option<Point> {
        Some(self.place.as_ref()?.locate(cursor()) - self.origin())
    }

    fn button_at(&self, mouse: Point) -> Option<Action> {
        let home = self.home.as_ref().filter(|_| self.hover.open)?;
        let mut buttons = home.buttons();
        let button = buttons.find(|button| button.is_enabled() && button.rect.contains(mouse));
        let player = home.player.as_ref();
        let cover = player.is_some_and(|player| player.cover.contains(mouse));
        let battery = home.battery.is_some_and(|(area, _)| area.contains(mouse));
        let mirror = home.mirror.is_some_and(|tile| tile.area.contains(mouse));
        let shelf = home.shelf.as_ref();
        let share = shelf.is_some_and(|shelf| shelf.tile.contains(mouse));
        button
            .map(|button| button.action)
            .or_else(|| cover.then_some(Action::OpenPlayer))
            .or_else(|| battery.then_some(Action::Battery))
            .or_else(|| mirror.then_some(Action::TapMirror))
            .or_else(|| share.then_some(Action::ShareFiles))
    }

    /// Slider pertama yang dipilih `wanted`, letaknya, dan nilai terbesarnya.
    fn slider(&self, wanted: impl Fn(Slider, Rect) -> bool) -> Option<(Slider, Rect, i64)> {
        let level = self.hud.slider().map(|area| (Slider::Level, area, 100));
        let home = self.home.as_ref().filter(|_| self.hover.open);
        let player = home.and_then(|home| home.player.as_ref());
        let mut sliders = level
            .into_iter()
            .chain(player.into_iter().flat_map(PlayerView::sliders));
        sliders.find(|(slider, area, _)| wanted(*slider, *area))
    }

    /// Kapan gambar berikutnya dibutuhkan. `None` berarti tidak ada yang bergerak.
    pub fn next_frame(&self, now: Instant) -> Option<Duration> {
        if self.surface.is_none() || self.hidden {
            return None;
        }
        let (scene, motion) = (self.scene.as_ref()?, self.motion.as_ref()?);
        let camera = self.mirror.camera();
        if self.dirty
            || motion.is_moving(now)
            || self.is_content_moving(now)
            || camera.is_some_and(Camera::has_news)
        {
            return Some(Duration::ZERO);
        }
        let since = self.drawn_at.map_or(Duration::MAX, |drawn| now - drawn);
        let bars = (scene.bars == Bars::Moving).then(|| visualizer::FRAME.saturating_sub(since));
        let face = scene.blinking.then(|| {
            // Setelah kedipannya selesai, satu gambar lagi membuka matanya sepenuhnya.
            let just_blinked = since < face::BLINK_INTERVAL
                && face::rest(now.saturating_duration_since(self.started) - since)
                    == Duration::ZERO;
            if just_blinked {
                Duration::ZERO
            } else {
                face::rest(now - self.started)
            }
        });
        let home = self.home.as_ref().filter(|_| scene.look.layout.open);
        let titles = self.titles.iter().zip(home.map_or(&[][..], Home::titles));
        titles
            .filter_map(|(title, _)| title.next_frame(now))
            .chain(bars)
            .chain(face)
            .chain(self.peek.next_frame(now))
            .chain(camera.map(|_| mirror::POLL))
            .min()
    }

    /// Lirik atau judul lagu sedang bergerak.
    fn is_content_moving(&self, now: Instant) -> bool {
        self.open_lyrics.is_moving(now)
            || self.closed_lyrics.is_moving(now)
            || self.closed_next.is_moving(now)
            || self.peek.is_moving(now)
            || self.hud.is_moving(now)
            || self.notice.is_moving(now)
            || self.tab_mark.is_moving(now)
            || self.shelf.is_moving(now)
    }

    pub fn draw(&mut self, now: Instant) {
        // Setelah gerakan terakhir selesai, satu gambar lagi memasang nilai akhirnya.
        let motion = self.motion.as_ref();
        self.dirty =
            motion.is_some_and(|motion| motion.is_moving(now)) || self.is_content_moving(now);
        self.drawn_at = Some(now);
        self.reflect();
        let Some(surface) = &self.surface else {
            return;
        };
        if let Err(error) = surface.draw(|canvas| self.paint(canvas, now)) {
            eprintln!("gambar dibuat ulang: {error}");
            self.forget_surface();
        }
    }

    /// Mengambil gambar terbaru dari kamera.
    fn reflect(&mut self) {
        let frame = self.mirror.camera().and_then(Camera::take);
        if let (Some(frame), Some(surface)) = (frame, &self.surface) {
            let picture = surface.canvas.bitmap(&frame.pixels, frame.side, frame.side);
            match picture {
                Ok(picture) => self.reflection = Some(picture),
                Err(error) => eprintln!("gambar kamera dilewati: {error}"),
            }
        }
    }

    fn paint(&self, canvas: &Canvas, now: Instant) -> Result<()> {
        let (Some(motion), Some(scene)) = (&self.motion, &self.scene) else {
            return Ok(());
        };
        canvas.scaled(motion.at.at(now), motion.swipe_scale.at(now), |canvas| {
            self.paint_scene(canvas, motion, scene, now)
        })
    }

    fn paint_scene(
        &self,
        canvas: &Canvas,
        motion: &Motion,
        scene: &Scene,
        now: Instant,
    ) -> Result<()> {
        let outline = canvas.path(&motion.outline.at(now))?;
        let shadow = motion.shadow.at(now);
        if shadow > 0.0 {
            let paint = BLACK.faded(shadow);
            let shadow = canvas.blurred(paint, SHADOW_RADIUS, |canvas| {
                canvas.fill(&outline, BLACK);
            })?;
            canvas.image(&shadow);
        }
        let ground = motion.ground.at(now);
        if ground > 0.0 {
            canvas.fill(&outline, BLACK.faded(ground));
        }

        let (art, radius) = (motion.art.at(now), motion.art_radius.at(now));
        let glow = motion.glow.at(now);
        let halo = (glow > 0.0)
            .then(|| {
                let paint = Paint::new(self.tint, glow);
                canvas.blurred(paint, GLOW_RADIUS, |canvas| {
                    canvas.rounded(art, radius, WHITE);
                })
            })
            .transpose()?;
        let level_glow = self.hud.glow(canvas, now)?;
        let content = |canvas: &Canvas| {
            self.paint_artwork(canvas, art, radius, motion.art_opacity.at(now))?;
            let icon = motion.app_icon_opacity.at(now);
            if let Some(picture) = self.app_icon.picture.as_ref().filter(|_| icon > 0.0) {
                canvas.picture(picture, motion.app_icon.at(now), 0.0, icon)?;
            }
            let bars = motion.bars_opacity.at(now);
            if bars > 0.0 {
                let paint = scene.bars_paint.faded(bars);
                let elapsed = now - self.started;
                scene.bars.draw(canvas, motion.bars.at(now), elapsed, paint);
            }
            canvas.faded(motion.face_opacity.at(now), |canvas| {
                let elapsed = scene.blinking.then(|| now - self.started);
                face::draw(canvas, motion.bars.at(now), elapsed)
            })?;
            self.peek
                .draw(canvas, &self.writer, scene.title_paint, now)?;
            let words = motion.words_opacity.at(now);
            self.closed_lyrics.draw(canvas, words, now)?;
            self.closed_next
                .draw(canvas, words * f64::from(NEXT_OPACITY), now)?;
            let home = motion.home_opacity.at(now) * motion.swipe_opacity.at(now);
            canvas.faded(home, |canvas| {
                canvas.scaled(Point::ZERO, motion.home_scale.at(now), |canvas| {
                    if let Some(home) = &self.home {
                        if !home.tabs.is_empty() {
                            let mark = self.tab_mark.at(now);
                            canvas.rounded(mark, mark.height / 2.0, Paint::gray(1.0, 0.14));
                        }
                        home.draw(canvas, &self.writer, self.reflection.as_ref())?;
                        if let Some(scene) = &home.shelf {
                            self.shelf
                                .draw(scene, canvas, &self.writer, self.accent, now)?;
                        }
                        if let Some(player) = &home.player
                            && !player.titles.is_empty()
                        {
                            let [title, artist] = &self.titles;
                            title.draw(canvas, WHITE, now)?;
                            artist.draw(canvas, player.tint, now)?;
                        }
                    }
                    self.open_lyrics.draw(canvas, 1.0, now)
                })
            })?;
            self.notice.draw(canvas, &self.writer, now)?;
            self.hud
                .draw(canvas, &self.writer, level_glow.as_ref(), now)
        };
        // Tanpa latar hitam, isinya tetap terbaca karena bayangannya sendiri.
        let backdrop = scene.look.backdrop;
        let content_shadow = (backdrop != Backdrop::Black)
            .then(|| {
                let (radius, opacity) = CONTENT_SHADOW;
                let mut drawn = Ok(());
                let shadow = canvas.blurred(BLACK.faded(opacity), radius, |canvas| {
                    drawn = content(canvas);
                });
                drawn.and(shadow)
            })
            .transpose()?;
        canvas.clipped(&outline, |canvas| {
            if let Some(halo) = &halo {
                canvas.image(halo);
            }
            self.paint_pads(canvas, motion, now)?;
            if let Some(shadow) = &content_shadow {
                canvas.image(shadow);
            }
            content(canvas)
        })
    }

    /// Latar di belakang setiap objek, di tema yang hanya gelap di belakangnya.
    fn paint_pads(&self, canvas: &Canvas, motion: &Motion, now: Instant) -> Result<()> {
        let (open, closed) = PAD_RADII;
        for pad in &motion.pads {
            let darkness = pad.darkness.at(now);
            if darkness > 0.0 {
                canvas.rounded(pad.area.at(now), closed, BLACK.faded(darkness));
            }
        }
        let home = motion.home_opacity.at(now) * motion.swipe_opacity.at(now);
        let darkness = motion.home_pads.at(now) * home;
        if darkness <= 0.0 {
            return Ok(());
        }
        canvas.scaled(Point::ZERO, motion.home_scale.at(now), |canvas| {
            for pad in self.home.iter().flat_map(Home::pads) {
                canvas.rounded(pad, open, BLACK.faded(darkness));
            }
            Ok(())
        })
    }

    /// Sampul, atau not musik di kotak abu-abu.
    fn paint_artwork(&self, canvas: &Canvas, area: Rect, radius: f64, opacity: f64) -> Result<()> {
        if opacity <= 0.0 {
            return Ok(());
        }
        if let Some(picture) = &self.picture {
            return canvas.picture(picture, area, radius, opacity);
        }
        canvas.rounded(area, radius, Paint::gray(0.18, opacity));
        let icon = self.writer.icon(icons::MUSIC, 0.48 * area.width)?;
        canvas.write_centered(&icon, area, Paint::gray(1.0, 0.6 * opacity));
        Ok(())
    }
}

/// Warna aksen Windows, yang terlihat di latar notch.
fn accent() -> Paint {
    Paint::from(theme::read().accent).visible_on(BLACK)
}

fn cursor() -> POINT {
    let (x, y) = window::cursor();
    POINT { x, y }
}
