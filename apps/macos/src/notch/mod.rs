//! Jendela notch: membuka dan menutup mengikuti kursor, serta menampilkan sampul, visualizer, dan
//! lirik.

mod closed;
pub mod displays;
pub mod face;
pub mod geometry;
pub mod header;
mod motion;
pub mod notice;
mod open;
pub mod panel;
mod pointer;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSColor, NSEvent, NSFontWeightRegular, NSHapticFeedbackManager, NSHapticFeedbackPattern,
    NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer, NSPanel, NSShadow, NSView,
    NSWindow,
};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CAShapeLayer};

use crate::components::container::{fill, host};
use crate::components::panel::{floating_panel, hide_in_recordings, stay_behind};
use crate::features::battery;
use crate::features::calendar::view::CalendarView;
use crate::features::hud::Hud;
use crate::features::hud::Kind;
use crate::features::lyrics;
use crate::features::lyrics::layout::{NEXT_OPACITY, Style};
use crate::features::lyrics::view::LyricView;
use crate::features::mirror::Mirror;
use crate::features::music::Playback;
use crate::features::music::artwork::{self, Artwork};
use crate::features::music::peek::Peek;
use crate::features::music::view::PlayerView;
use crate::features::music::visualizer::Visualizer;
use crate::features::shelf::strip::next_tab;
use crate::features::shelf::view::{Options, Shelf, Store};
use crate::notch::displays::Place;
use crate::notch::geometry::{
    Below, Columns, Hover, InWindow, Layout, OPEN_LYRICS_WIDTH, Point, Rect, Sides, Size, Tab,
    from_screen,
};
use crate::notch::header::HeaderView;
use crate::notch::notice::NoticeView;
use crate::notch::panel::NotchView;
use crate::settings::{
    Backdrop, FONT_SIZES, Front, MAX_NEXT_LINES, Preview, Roll, Settings, accent_color,
};
use crate::utils::animation::{change, reduce_motion};
use crate::utils::drawing::{bitmap, symbol};
use notch_tail_core::features::lyrics::overlay::SHADOW as CONTENT_SHADOW;
use notch_tail_core::features::music::sync::State;
use notch_tail_core::utils::time::{Brief, Linger};

/// Isi notch yang tertutup sudah pudar sepenuhnya setelah ini.
const FADE_DELAY: Duration = Duration::from_millis(500);
/// Notch yang dibuka lewat pintasan menutup lagi setelah ini, kecuali kursor ada di atasnya.
const SHORTCUT_DURATION: Duration = Duration::from_secs(3);
/// Setelah pengaturannya diubah, notch tetap di depan jendela pengaturan selama ini.
const CHANGE_DURATION: Duration = Duration::from_secs(1);
/// Cahaya sewarna sampul di belakangnya.
const GLOW_RADIUS: f64 = 32.0;
const GLOW_OPACITY: f32 = 0.55;
const SHADOW_RADIUS: f64 = 6.0;
const SHADOW_OPACITY: f32 = 0.7;
/// Isi notch muncul sambil membesar dari ukuran ini.
const CONTENT_SCALE: f64 = 0.8;
/// Warna pengganti selama lagu belum punya sampul.
const NO_TINT: [f64; 3] = [0.65; 3];
/// Tingkat jendelanya di atas menu bar.
const LEVEL: isize = 3;

/// Keadaan di layar notch-nya.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    /// Keadaan notch yang sedang diatur di jendela pengaturan.
    pub preview: Option<Preview>,
    /// Lagunya disembunyikan oleh aplikasi layar penuh.
    pub hidden: bool,
    pub front: Front,
    /// Tombol untuk meraih notch yang terkunci sedang ditahan.
    pub unlocked: bool,
    /// Jendela pengaturan atau editor lirik yang sedang dipakai. Notch yang melayang mengalah
    /// padanya.
    pub in_use: Option<&'a NSWindow>,
}

/// Yang berlaku selama satu tick.
struct Tick<'a> {
    state: &'a State,
    settings: &'a Settings,
    place: &'a Place,
    /// Keadaan notch yang sedang diatur di jendela pengaturan.
    preview: Option<Preview>,
    /// Ada aplikasi layar penuh, jadi notch yang tertutup tidak menampilkan lagu.
    hidden: bool,
    /// Mouse tidak bisa meraih notch, misalnya selama main game.
    locked: bool,
    /// Jarak ikon menu bar dari tengah notch, bila ikonnya tampil di sampingnya.
    icon: Option<f64>,
    reduce_motion: bool,
    /// Dihitung dari tengah tepi atas notch.
    mouse: Point,
    now: Instant,
}

/// Susunan yang sedang tampil.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    layout: Layout,
    backdrop: Backdrop,
    /// Ukuran notch yang tertutup di susunan ini.
    closed: Size,
    /// Berbayang: terbuka, atau kursor sedang di atasnya.
    raised: bool,
    glowing: bool,
    /// Tidak terlihat sama sekali, di layar penuh yang tidak punya notch asli.
    invisible: bool,
}

pub struct Notch {
    panel: Retained<NSPanel>,
    view: Retained<NotchView>,
    /// Semua isi notch, yang bergeser bersama notch-nya di dalam jendela.
    stage: Retained<NSView>,
    shape: Retained<CAShapeLayer>,
    /// Latar di belakang objek di kiri, di kanan, dan di bawah notch yang tertutup.
    pads: [Retained<CALayer>; 3],
    /// Latar di belakang objek di notch yang terbuka: dua di baris tombol teratas, dan dua di
    /// bawahnya.
    home_pads: [Retained<CALayer>; 4],
    /// Membatasi cahaya sampul pada bentuk notch.
    glow_mask: Retained<CAShapeLayer>,
    glow: Retained<CALayer>,
    art: Retained<CALayer>,
    app_icon: Retained<CALayer>,
    /// Bundle ID aplikasi yang ikonnya sedang tampil.
    app: RefCell<String>,
    visualizer: Visualizer,
    /// Warna visualizer mengikuti sampul. `None` bila warnanya harus dipasang lagi.
    colored: Cell<Option<bool>>,
    face: Retained<CALayer>,
    /// Membatasi isi pada bentuk notch selama bentuknya berubah.
    mask: Retained<CAShapeLayer>,
    /// Semua isi yang dibatasi `mask`.
    content: Retained<NSView>,
    /// Induk kedua lirik di notch yang tertutup.
    closed_words: Retained<CALayer>,
    /// Lirik di bawah notch, atau baris yang sedang dinyanyikan di kirinya.
    closed_lyrics: LyricView,
    /// Baris berikutnya di kanan notch.
    closed_next: LyricView,
    notice: NoticeView,
    pub hud: Hud,
    peek: Peek,
    /// Semua yang hanya tampil saat notch terbuka.
    home: Retained<NSView>,
    open_lyrics: LyricView,
    header: HeaderView,
    player: PlayerView,
    pub calendar: CalendarView,
    pub mirror: Mirror,
    /// Pembagian isi notch yang sedang terpasang.
    columns: Cell<Option<Columns>>,
    pub shelf: Rc<Shelf>,
    /// Isi pasteboard drag terakhir kali tombol mouse tidak ditekan.
    drag_count: Cell<isize>,
    placeholder: Option<Retained<CGImage>>,

    place: RefCell<Option<Rc<Place>>>,
    look: Cell<Option<Look>>,
    hover: Cell<Hover>,
    /// Sampai kapan notch yang dibuka lewat pintasan tetap terbuka.
    held_until: Cell<Option<Instant>>,
    /// Dibuka lewat pintasan, jadi bisa dipakai walaupun terkunci, sampai tertutup lagi.
    summoned: Cell<bool>,
    /// Nomor jendela di depan notch ini, selama notch-nya mengalah.
    behind: Cell<Option<isize>>,
    /// Pengaturannya baru saja diubah, jadi hasilnya harus terlihat.
    changed: Brief,
    /// Seberapa jauh gerakan membuka atau menutup yang sedang berjalan.
    progress: Cell<f64>,
    playing: Linger,
    singing: Linger,
    /// ID lagu terakhir, dan apakah sedang diputar.
    heard: RefCell<(String, bool)>,
    closed_at: Cell<Option<Instant>>,
    ignores_mouse: Cell<bool>,
    /// Alamat sampul yang sedang tampil.
    artwork: RefCell<Option<String>>,
    tint: RefCell<Retained<NSColor>>,
    tab: Cell<Tab>,
    battery: Cell<battery::Watch>,
}

impl Notch {
    pub fn new(mtm: MainThreadMarker, settings: &Settings, store: Rc<Store>) -> Self {
        let panel = floating_panel(mtm, LEVEL);
        let view = NotchView::new(mtm);
        panel.setContentView(Some(&view));

        let shape = CAShapeLayer::new();
        shape.setFillColor(Some(&NSColor::blackColor().CGColor()));
        shape.setShadowColor(Some(&NSColor::blackColor().CGColor()));
        shape.setShadowRadius(SHADOW_RADIUS);
        shape.setShadowOffset(NSSize::ZERO);
        let art = CALayer::new();
        art.setMasksToBounds(true);
        let app_icon = CALayer::new();
        app_icon.setOpacity(0.0);
        let glow = CALayer::new();
        glow.setShadowRadius(GLOW_RADIUS);
        glow.setShadowOffset(NSSize::ZERO);
        let (glow_window, glow_mask) = (CALayer::new(), CAShapeLayer::new());
        glow_window.addSublayer(&glow);
        // SAFETY: mask hanya dipakai oleh layer ini.
        unsafe { glow_window.setMask(Some(&glow_mask)) };
        let visualizer = Visualizer::new();
        let face = face::new();
        let stage = NSView::new(mtm);
        stage.setWantsLayer(true);
        view.addSubview(&stage);
        let backdrop = host(&stage);
        backdrop.addSublayer(&shape);
        backdrop.addSublayer(&glow_window);
        let pads = [(); 3].map(|()| CALayer::new());
        for pad in &pads {
            pad.setOpacity(0.0);
            backdrop.addSublayer(pad);
        }
        backdrop.addSublayer(&art);
        backdrop.addSublayer(&app_icon);
        backdrop.addSublayer(&visualizer.layer);
        backdrop.addSublayer(&face);

        let content = NSView::new(mtm);
        content.setWantsLayer(true);
        fill(&stage, &content);
        let mask = CAShapeLayer::new();
        if let Some(layer) = content.layer() {
            // SAFETY: mask hanya dipakai oleh layer ini.
            unsafe { layer.setMask(Some(&mask)) };
        }
        let closed = host(&content);
        let closed_words = CALayer::new();
        closed_words.setOpacity(0.0);
        closed.addSublayer(&closed_words);
        let closed_lyrics = LyricView::new(&closed_words);
        let closed_next = LyricView::new(&closed_words);
        closed_next.layer.setOpacity(NEXT_OPACITY);
        let notice = NoticeView::new(&closed);

        let home = NSView::new(mtm);
        home.setWantsLayer(true);
        home.setAlphaValue(0.0);
        home.setHidden(true);
        fill(&content, &home);
        // Yang pertama dan paling bawah, karena `shade` tidak memberinya bayangan.
        let ground = host(&home);
        let home_pads = [(); 4].map(|()| CALayer::new());
        for pad in &home_pads {
            ground.addSublayer(pad);
        }
        let decorations = host(&home);
        let open_lyrics = LyricView::new(&decorations);
        let player = PlayerView::new(&home);
        let calendar = CalendarView::new(&home);
        let mirror = Mirror::new(&home);
        let text = settings.language.strings();
        let shelf = Shelf::new(&home, &decorations, store, text);
        // Paling atas, supaya tombolnya tidak tertutup wadah pemutar yang seluas jendela.
        let header = HeaderView::new(&home, &decorations);
        view.ivars()
            .shelf
            .set(Rc::clone(&shelf))
            .unwrap_or_else(|_| unreachable!("baru saja dibuat"));
        // Di atas isi notch yang terbuka, karena HUD juga menggantikan tombol di kanan atasnya.
        let (peek, hud) = (Peek::new(&content), Hud::new(&content));

        let this = Self {
            panel,
            view,
            stage,
            shape,
            pads,
            home_pads,
            glow_mask,
            glow,
            art,
            app_icon,
            app: RefCell::default(),
            visualizer,
            colored: Cell::default(),
            face,
            mask,
            content,
            closed_words,
            closed_lyrics,
            closed_next,
            notice,
            hud,
            peek,
            home,
            open_lyrics,
            header,
            player,
            calendar,
            mirror,
            columns: Cell::default(),
            shelf,
            drag_count: Cell::default(),
            placeholder: placeholder(),
            place: RefCell::default(),
            look: Cell::default(),
            hover: Cell::new(Hover::new(Instant::now())),
            held_until: Cell::default(),
            summoned: Cell::default(),
            behind: Cell::default(),
            changed: Brief::default(),
            progress: Cell::default(),
            playing: Linger::default(),
            singing: Linger::default(),
            heard: RefCell::default(),
            closed_at: Cell::default(),
            ignores_mouse: Cell::new(true),
            artwork: RefCell::default(),
            tint: RefCell::new(NSColor::whiteColor()),
            tab: Cell::default(),
            battery: Cell::new(battery::Watch::new(battery::read())),
        };
        this.show_picture(None);
        this
    }

    /// Memindahkan notch ke layar itu, atau menyembunyikannya bila layarnya tidak ada.
    pub fn move_to(&self, place: Option<Place>) {
        if self.place.borrow().as_deref() == place.as_ref() {
            return;
        }
        let Some(place) = place else {
            self.place.take();
            self.mirror.stop();
            self.panel.orderOut(None);
            return;
        };
        self.panel.setFrame_display(place.window, true);
        self.stage.setFrameSize(place.stage);
        change(None, || {
            self.shape.setContentsScale(place.pixels);
            self.mask.setContentsScale(place.pixels);
        });
        self.header.place(place.notch, place.stage);
        self.shelf.place(place.notch, place.stage);
        self.columns.take();
        // Disusun ulang tanpa animasi di tick berikutnya. Sampai saat itu, notch-nya sudah di tempat
        // yang baru.
        let layout = self.look.take().map(|look| place.spot.settle(look.layout));
        let at = layout.map_or(Point::ZERO, |layout| layout.at);
        self.stage.setFrameOrigin(place.stage_origin(at));
        self.place.replace(Some(Rc::new(place)));
        self.panel.orderFrontRegardless();
    }

    /// Mengikuti pengaturan yang tidak diperiksa tiap tick.
    pub fn configure(&self, settings: &Settings) {
        hide_in_recordings(&self.panel, settings.hide_in_recordings);
        let black = |darkness| NSColor::colorWithWhite_alpha(0.0, darkness).CGColor();
        let darkness = settings.darkness();
        change(None, || {
            let ground = if settings.backdrop == Backdrop::Objects {
                0.0
            } else {
                darkness
            };
            self.shape.setFillColor(Some(&black(ground)));
            for pad in self.pads.iter().chain(&self.home_pads) {
                pad.setBackgroundColor(Some(&black(darkness)));
            }
        });
        self.shade(settings.backdrop != Backdrop::Black);
        let menu = lyrics::menu(self.panel.mtm(), settings);
        self.view.ivars().menu.replace(Some(menu));
        self.shelf.set_accent(accent_color(settings));
        self.shelf
            .set_service(&settings.share_service, settings.language.strings());
    }

    /// Tanpa latar hitam, isinya tetap terbaca karena bayangannya sendiri.
    fn shade(&self, shaded: bool) {
        let (radius, opacity) = CONTENT_SHADOW;
        let shadow = shaded.then(|| {
            let shadow = NSShadow::new();
            shadow.setShadowBlurRadius(radius);
            shadow.setShadowColor(Some(&NSColor::colorWithWhite_alpha(0.0, opacity)));
            shadow
        });
        // Latar objeknya tidak dibayangi, supaya kepekatannya tetap seperti yang dipilih.
        let inside = self.home.subviews().into_iter().skip(1);
        let outside = self.content.subviews().into_iter();
        for view in outside.filter(|view| *view != self.home).chain(inside) {
            view.setShadow(shadow.as_deref());
        }
        change(None, || {
            for layer in [&*self.closed_words, &self.visualizer.layer, &self.face] {
                layer.setShadowOffset(NSSize::ZERO);
                layer.setShadowRadius(radius);
                layer.setShadowOpacity(if shaded { opacity as f32 } else { 0.0 });
            }
        });
    }

    /// Nomor jendelanya, untuk layar kunci.
    pub fn window_number(&self) -> isize {
        self.panel.windowNumber()
    }

    /// Mengembalikan jendelanya ke semua space, setelah dilepas dari layar kunci.
    pub fn return_to_desktop(&self) {
        if self.place.borrow().is_some() {
            self.panel.orderOut(None);
            // Notch yang tadinya mengalah menyusul di tick berikutnya.
            self.behind.take();
            stay_behind(&self.panel, None, LEVEL);
        }
    }

    /// UUID layar tempat notch ini berada.
    pub fn display(&self) -> Option<String> {
        self.place.borrow().as_ref().map(|place| place.id.clone())
    }

    pub fn is_open(&self) -> bool {
        self.hover.get().open
    }

    /// Kursor sedang di layar tempat notch ini berada.
    pub fn is_under_cursor(&self) -> bool {
        let place = self.place.borrow();
        place.as_ref().is_some_and(|place| has_cursor(place.screen))
    }

    /// Notch yang melayang mengalah pada jendela yang sedang dipakai, supaya semua isi jendela itu
    /// bisa dilihat dan diklik. Setelah pengaturannya diubah, notch-nya sebentar di depan.
    /// Mengembalikan `true` bila kursornya di atas jendela itu.
    fn make_way(&self, window: Option<&NSWindow>, now: Instant) -> bool {
        if self.changed.is_active(now) && NSEvent::pressedMouseButtons() != 0 {
            self.changed.start(CHANGE_DURATION, now);
        }
        let yields = window.is_some_and(|window| has_cursor(window.frame()));
        let window = window.filter(|_| !self.changed.is_active(now));
        let number = window.map(|window| window.windowNumber());
        if self.behind.replace(number) != number {
            stay_behind(&self.panel, window, LEVEL);
        }
        yields
    }

    /// Pengaturannya baru saja diubah.
    pub fn show_change(&self) {
        self.changed.start(CHANGE_DURATION, Instant::now());
    }

    /// Lirik yang diseret ke titik di layar itu kembali ke notch ini.
    pub fn accepts_lyrics(&self, point: NSPoint) -> bool {
        let place = self.place.borrow();
        let (Some(place), Some(look)) = (&*place, self.look.get()) else {
            return false;
        };
        let area = look.layout.drop_area();
        area.contains(from_screen(point, place.screen) - look.layout.at)
    }

    /// Tepi bawah notch yang terbuka dengan lirik paling banyak. Notch yang melayang tidak membatasi
    /// apa pun, jadi hasilnya tepi atas layar.
    pub fn lowest(&self) -> f64 {
        let place = self.place.borrow();
        place.as_ref().map_or(0.0, |place| {
            let NSRect { origin, size } = place.screen;
            if place.spot.floats() {
                origin.y + size.height
            } else {
                place.window.origin.y
            }
        })
    }

    /// Tengah tepi atas notch yang sedang tampil, dihitung dari tengah tepi atas layar.
    fn origin(&self) -> Point {
        self.look.get().map_or(Point::ZERO, |look| look.layout.at)
    }

    pub fn set_tab(&self, tab: Tab) {
        self.tab.set(tab);
    }

    pub fn toggle_volume(&self) {
        self.player.toggle_volume();
    }

    pub fn toggle_mirror(&self) {
        self.tab.set(Tab::Player);
        self.mirror.toggle();
    }

    pub fn toggle_battery(&self, settings: &Settings) {
        self.header.toggle_popover(settings.language.strings());
    }

    pub fn close_battery(&self) {
        self.header.close_popover();
    }

    /// Pintasan untuk membuka atau menutup notch.
    pub fn toggle_open(&self) {
        let mut hover = self.hover.get();
        if hover.open {
            hover.dismiss();
            self.hover.set(hover);
            self.held_until.take();
        } else {
            self.held_until
                .set(Some(Instant::now() + SHORTCUT_DURATION));
            self.summoned.set(true);
        }
    }

    /// Memperlihatkan judul lagu dari awal, setelah tampilannya diatur.
    pub fn show_title(&self) {
        self.peek.start(Instant::now());
    }

    /// Pintasan untuk menampilkan atau menyembunyikan judul lagu.
    pub fn toggle_peek(&self) {
        let now = Instant::now();
        if self.peek.is_active(now) {
            self.peek.stop();
        } else {
            self.peek.start(now);
        }
    }

    fn watch_battery(&self, settings: &Settings, now: Instant) {
        let mut watch = self.battery.get();
        let news = watch.update(battery::read, settings.language.strings(), now);
        self.battery.set(watch);
        if let (Some(news), Some(battery)) = (news, watch.battery())
            && settings.power_notices
        {
            let image = battery::image(battery, true, true);
            self.notice.show(news, &image, now);
        }
    }

    /// Judul lagu tampil sebentar saat lagunya berganti atau dilanjutkan.
    fn watch_song(&self, song: Option<&Playback>, settings: &Settings, now: Instant) {
        let playing = song.is_some_and(|song| song.playing);
        let id = song.map_or("", |song| &song.track.id);
        let mut heard = self.heard.borrow_mut();
        if (&*heard.0, heard.1) == (id, playing) {
            return;
        }
        if settings.peek && playing {
            self.peek.start(now);
        }
        if *heard.0 != *id {
            self.closed_lyrics.forget_width();
            self.closed_next.forget_width();
        }
        *heard = (id.to_string(), playing);
    }

    /// Dipanggil tiap tick. `icon` adalah jarak ikon menu bar dari tepi kanan layarnya, yang sama di
    /// semua layar.
    pub fn update(&self, state: &State, settings: &Settings, around: Around, icon: Option<f64>) {
        let Around {
            preview,
            hidden,
            front,
            unlocked,
            in_use,
        } = around;
        let Some(place) = self.place.borrow().clone() else {
            return;
        };
        let now = Instant::now();
        let yields = self.make_way(in_use.filter(|_| place.spot.floats()), now);
        let tick = Tick {
            state,
            settings,
            place: &place,
            // Jendela pengaturan yang tertinggal di belakang permainan atau film tidak membuka notch
            // di atasnya.
            preview: preview.filter(|_| !front.covers && !front.game),
            hidden,
            locked: yields || !self.summoned.get() && settings.is_locked(front, unlocked),
            icon: icon
                .and_then(|icon| place.spot.distance_to(place.screen.size.width / 2.0 - icon)),
            reduce_motion: reduce_motion(),
            mouse: from_screen(NSEvent::mouseLocation(), place.screen) - self.origin(),
            now,
        };
        let song = state.playback();
        let playing = song.is_some_and(|song| song.playing);
        self.show_artwork(state.artwork());
        self.show_colors(settings);
        self.show_app(state);
        self.watch_battery(settings, now);
        self.watch_song(song, settings, now);
        self.shelf.follow();

        let was_open = self.hover.get().open;
        let hover = self.follow_mouse(&tick);
        if !settings.shelf {
            self.tab.set(Tab::Player);
        }
        if hover.open != was_open {
            for lyrics in [&self.open_lyrics, &self.closed_lyrics, &self.closed_next] {
                lyrics.skip_roll();
            }
        }
        if hover.open && !was_open {
            self.calendar.open();
            if settings.shelf {
                self.shelf.clean_up();
            }
        } else if was_open && !hover.open {
            self.mirror.stop();
        }
        if !hover.open {
            let last = self.tab.get();
            self.tab
                .set(next_tab(last, settings, self.shelf.is_empty()));
        }
        self.shelf.options.set(Options {
            copy_only: settings.copy_on_drag,
            remove_after_drag: settings.remove_after_drag,
        });
        let delay = Duration::from_secs_f64(settings.pause_delay);
        let lingering = self.playing.update(playing, delay, now);
        let active = lingering && song.is_some() && !hidden;
        let (layout, closed) = if hover.open {
            (self.show_open(&tick), place.closed)
        } else {
            self.show_closed(&tick, active)
        };
        let layout = place.spot.settle(layout);
        let look = Look {
            layout,
            backdrop: settings.backdrop,
            closed,
            raised: settings.shadow
                && settings.backdrop == Backdrop::Black
                && (hover.open || hover.inside),
            glowing: settings.glow
                && playing
                && hover.open
                && self.tab.get() == Tab::Player
                && layout.art_opacity > 0.0,
            invisible: hidden
                && !place.has_notch
                && !hover.open
                && layout.sides == Sides::Empty
                && layout.below == Below::Nothing,
        };
        self.arrange(look, &tick);
        let stage = place.stage_origin(layout.at);
        let in_window = |area: Rect| {
            let NSRect { origin, size } = area.in_window(place.stage);
            NSRect::new(NSPoint::new(stage.x + origin.x, stage.y + origin.y), size)
        };
        let lyrics = self.draggable_lyrics(layout).map(in_window);
        self.view.ivars().lyrics.set(lyrics);
        let [share, _] = geometry::shelf(place.notch);
        self.view.ivars().share.set(in_window(share));
        self.show_news(look, &tick);
        self.visualizer
            .set_playing(playing && !hover.open, tick.reduce_motion);
    }

    /// Volume atau kecerahan baru saja diubah lewat keyboard.
    pub fn show_level(&self, kind: Kind, level: f32) {
        self.hud.show(kind, level, Instant::now());
    }

    fn show_artwork(&self, artwork: Option<&Arc<Artwork>>) {
        let url = artwork.map(|artwork| artwork.url.as_str());
        if self.artwork.borrow().as_deref() == url {
            return;
        }
        self.artwork.replace(url.map(str::to_string));
        let picture = artwork.and_then(|artwork| artwork::decode(&artwork.data));
        self.show_picture(picture.as_ref());
    }

    fn show_picture(&self, picture: Option<&artwork::Picture>) {
        let image = picture.map(|picture| &picture.image);
        let image = image.or(self.placeholder.as_ref());
        change(None, || {
            // SAFETY: `contents` memang CGImage.
            unsafe { self.art.setContents(image.map(|image| (**image).as_ref())) };
        });
        let [red, green, blue] = picture.map_or(NO_TINT, |picture| picture.tint);
        let tint = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0);
        change(None, || self.glow.setShadowColor(Some(&tint.CGColor())));
        self.player.set_color(tint.clone());
        self.tint.replace(tint);
        self.colored.take();
    }

    /// Warna visualizer dan judul lagu: dari sampul, atau abu-abu.
    fn show_colors(&self, settings: &Settings) {
        let gray = NSColor::colorWithWhite_alpha(0.65, 1.0);
        let tint = self.tint.borrow();
        if self.colored.replace(Some(settings.colored_bars)) != Some(settings.colored_bars) {
            let color = if settings.colored_bars { &tint } else { &gray };
            self.visualizer.set_color(&color.CGColor());
        }
        self.peek
            .set_color(if settings.tint { &tint } else { &gray });
    }

    /// Ikon aplikasi yang memutar lagunya, di sudut sampul.
    fn show_app(&self, state: &State) {
        let Some(song) = state.playback() else {
            return;
        };
        if *self.app.borrow() == song.app {
            return;
        }
        self.app.replace(song.app.clone());
        let icon = artwork::app_icon(&song.app);
        // SAFETY: `contents` menerima NSImage.
        change(None, || unsafe {
            self.app_icon
                .setContents(icon.as_deref().map(|icon| icon.as_ref()));
        });
    }
}

impl Drop for Notch {
    fn drop(&mut self) {
        self.mirror.stop();
        self.panel.orderOut(None);
    }
}

/// Kursor berada di dalam `area`, dalam koordinat layar AppKit.
fn has_cursor(NSRect { origin, size }: NSRect) -> bool {
    let NSPoint { x, y } = NSEvent::mouseLocation();
    (origin.x..=origin.x + size.width).contains(&x)
        && (origin.y..=origin.y + size.height).contains(&y)
}

fn vibrate() {
    NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
        NSHapticFeedbackPattern::Alignment,
        NSHapticFeedbackPerformanceTime::Default,
    );
}

/// Tinggi lirik paling banyak yang bisa dipilih di pengaturan.
pub fn tallest_lyrics() -> f64 {
    let tallest = Settings {
        font_size: FONT_SIZES.1,
        next_lines: MAX_NEXT_LINES,
        roll: Roll::Up,
        smaller_next: false,
        ..Settings::default()
    };
    open_style(&tallest, OPEN_LYRICS_WIDTH, false, 1.0).height(true, true)
}

fn open_style(settings: &Settings, width: f64, still: bool, pixels: f64) -> Style {
    let (size, next_lines) = (settings.font_size, settings.next_lines);
    Style::new(settings, size, width, next_lines, still, pixels)
}

/// Pengganti sampul: not musik di kotak abu-abu.
fn placeholder() -> Option<Retained<CGImage>> {
    let size = NSSize::new(100.0, 100.0);
    bitmap(size, 2.0, || {
        NSColor::colorWithWhite_alpha(0.18, 1.0).setFill();
        objc2_app_kit::NSRectFill(NSRect::new(NSPoint::ZERO, size));
        // SAFETY: konstanta AppKit.
        let weight = unsafe { NSFontWeightRegular };
        let icon = symbol(
            "music.note",
            48.0,
            weight,
            &NSColor::colorWithWhite_alpha(1.0, 0.6),
        );
        let NSSize { width, height } = icon.size();
        icon.drawInRect(NSRect::new(
            NSPoint::new((size.width - width) / 2.0, (size.height - height) / 2.0),
            icon.size(),
        ));
    })
}
