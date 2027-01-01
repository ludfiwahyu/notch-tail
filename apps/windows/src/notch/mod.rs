//! Jendela notch: membuka dan menutup mengikuti kursor, serta menampilkan sampul, visualizer, dan
//! lirik.

mod closed;
pub mod displays;
mod motion;
mod open;
pub mod panel;
#[cfg(test)]
pub mod pictures;

use std::time::{Duration, Instant};

use notch_tail_core::features::music::sync::State;
use notch_tail_core::notch::geometry::{Hover, Layout, Point, Pointer, Rect};
use notch_tail_core::utils::time::Linger;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::Result;

use crate::components::button::icons;
use crate::components::scrubber::value_at;
use crate::features::lyrics::layout::NEXT_OPACITY;
use crate::features::lyrics::view::LyricView;
use crate::features::music::artwork::{self, Artwork};
use crate::features::music::visualizer::{self, Bars};
use crate::notch::displays::Place;
use crate::notch::motion::{Look, Motion};
use crate::notch::open::{Home, tallest_lyrics};
use crate::notch::panel::Panel;
use crate::settings::{Control, FONT_SIZES, Fullscreen, Preview, Settings};
use crate::utils::animation::{Curve, RESIZING, reduce_motion};
use crate::utils::drawing::{BLACK, Canvas, Paint, WHITE};
use crate::utils::surface::Surface;
use crate::utils::theme;
use crate::utils::{drawing, spaces};

const SHADOW_RADIUS: f64 = 6.0;
/// Cahaya sewarna sampul di belakangnya.
const GLOW_RADIUS: f64 = 32.0;
/// Warna pengganti selama lagu belum punya sampul.
const NO_TINT: [f64; 3] = [0.65; 3];
const FULLSCREEN_INTERVAL: Duration = Duration::from_millis(500);

/// Yang diminta pengguna lewat tombol di notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Control(Control),
    /// Pindah ke posisi itu, dalam milidetik.
    Seek(i64),
    Refetch,
    Settings,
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
}

pub struct Notch {
    panel: Panel,
    writer: drawing::Writer,
    /// `None` bila harus dibuat ulang.
    surface: Option<Surface>,
    place: Option<Place>,
    /// Sampul yang sedang tampil, dan alamatnya.
    picture: Option<ID2D1Bitmap1>,
    artwork: Option<String>,
    tint: [f64; 3],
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

    hover: Hover,
    clicked: bool,
    /// Tombol yang sedang ditekan.
    pressed: Option<Action>,
    /// Posisi lagu yang sedang dituju slider.
    dragged: Option<i64>,
    /// Menunya sedang terbuka, jadi notch yang terbuka tidak ditutup.
    pub menu_open: bool,
    /// Yang diperlihatkan selama jendela pengaturan terbuka.
    pub preview: Option<Preview>,
    playing: Linger,
    singing: Linger,
    /// ID lagu terakhir.
    heard: String,
    /// Jendela yang memenuhi layar notch, dan kapan terakhir diperiksa.
    fullscreen: (Option<HWND>, Option<Instant>),

    /// Notch sedang disembunyikan.
    hidden: bool,

    started: Instant,
    drawn_at: Option<Instant>,
    /// Ada yang berubah sejak gambar terakhir.
    dirty: bool,
}

impl Notch {
    pub fn new(panel: Panel) -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            panel,
            writer: drawing::Writer::new()?,
            surface: None,
            place: None,
            picture: None,
            artwork: None,
            tint: NO_TINT,
            accent: accent(),
            scene: None,
            motion: None,
            home: None,
            open_lyrics: LyricView::new(now),
            closed_lyrics: LyricView::new(now),
            closed_next: LyricView::new(now),
            hover: Hover::new(now),
            clicked: false,
            pressed: None,
            dragged: None,
            menu_open: false,
            preview: None,
            playing: Linger::default(),
            singing: Linger::default(),
            heard: String::new(),
            fullscreen: (None, None),
            hidden: false,
            started: now,
            drawn_at: None,
            dirty: false,
        })
    }

    pub fn is_open(&self) -> bool {
        self.hover.open
    }

    /// Layar notch, dan batas bawah notch yang paling tinggi di layar itu, dalam piksel.
    pub fn lowest(&self) -> Option<(RECT, i32)> {
        let place = self.place.as_ref()?;
        Some((place.screen, place.window.bottom))
    }

    /// Mengikuti warna aksen Windows, dan layar yang dipasang, dicabut, atau berubah skalanya.
    pub fn move_to_screen(&mut self, settings: &Settings) -> Result<()> {
        self.accent = accent();
        let place = displays::place(settings, tallest_lyrics());
        if self.place == place {
            return Ok(());
        }
        if let Some(place) = &place {
            self.panel.place(place.window)?;
        } else {
            self.panel.show(false);
        }
        self.place = place;
        self.forget_surface();
        // Disusun ulang tanpa animasi di tick berikutnya.
        self.scene = None;
        Ok(())
    }

    /// Kartu grafisnya berganti, atau ukuran jendelanya berubah.
    fn forget_surface(&mut self) {
        self.picture = None;
        self.artwork = None;
        self.surface = None;
    }

    /// Dipanggil tiap tick.
    pub fn update(&mut self, state: &State, settings: &Settings, now: Instant) -> Result<()> {
        let Some(place) = self.place.clone() else {
            return Ok(());
        };
        let hidden = self.is_covered(state, settings, &place, now);
        self.hidden = hidden;
        self.panel.show(!hidden);
        if hidden {
            self.hover = Hover::new(now);
            self.dragged = None;
            return Ok(());
        }
        if self.surface.is_none() {
            self.surface = Some(Surface::new(self.panel.window, &place.extent())?);
            self.dirty = true;
        }
        let mouse = place.locate(cursor());
        let was_open = self.hover.open;
        self.follow_mouse(mouse, settings, now);
        let open = self.hover.open;
        if open != was_open {
            for lyrics in [
                &mut self.open_lyrics,
                &mut self.closed_lyrics,
                &mut self.closed_next,
            ] {
                lyrics.skip_roll();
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
            preview: self.preview,
            reduce_motion: reduce_motion(),
            now,
        };
        self.show(&tick, mouse)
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
        let song_id = closed::song_id(state);
        if self.heard != song_id {
            self.heard = song_id.to_string();
            self.closed_lyrics.forget_width();
            self.closed_next.forget_width();
        }

        let open = self.hover.open;
        let (layout, singing) = if open {
            let (layout, home) = self.show_open(tick, mouse)?;
            if self.home.as_ref() != Some(&home) {
                self.home = Some(home);
                self.dirty = true;
            }
            (layout, false)
        } else {
            self.show_closed(tick)?
        };
        let playing = state.playback().is_some_and(|song| song.playing);
        let color = if settings.colored_bars {
            self.tint
        } else {
            NO_TINT
        };
        let scene = Scene {
            look: Look {
                layout,
                raised: settings.shadow && (open || self.hover.inside),
                glowing: settings.glow && playing && open,
                singing,
            },
            bars: Bars::new(playing && !open, tick.reduce_motion),
            bars_paint: Paint::new(color, 1.0),
        };
        self.arrange(scene, !tick.reduce_motion, now);
        Ok(())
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

    /// Ada aplikasi layar penuh yang membuat notch-nya harus menghilang.
    fn is_covered(
        &mut self,
        state: &State,
        settings: &Settings,
        place: &Place,
        now: Instant,
    ) -> bool {
        let (_, checked_at) = self.fullscreen;
        if checked_at.is_none_or(|checked_at| now - checked_at >= FULLSCREEN_INTERVAL) {
            let window = spaces::fullscreen(place.screen, self.panel.window);
            self.fullscreen = (window, Some(now));
        }
        let Some(window) = self.fullscreen.0 else {
            return false;
        };
        match settings.fullscreen {
            Fullscreen::Always => true,
            Fullscreen::Never => false,
            Fullscreen::Player => {
                let app = state.playback().map(|song| song.app.as_str());
                app.is_some_and(|app| spaces::belongs_to(window, app))
            }
        }
    }

    fn follow_mouse(&mut self, mouse: Point, settings: &Settings, now: Instant) {
        let pressed = is_down(VK_LBUTTON) || is_down(VK_RBUTTON);
        // Jendela lain bisa mengambil alih mouse sebelum tombolnya dilepas.
        if !pressed {
            self.dragged = None;
        }
        let clicked = std::mem::take(&mut self.clicked);
        // Jendela yang di-drag melewati notch tidak membukanya.
        let passing = !self.hover.open && !clicked && pressed;
        let layout = self.scene.as_ref().map(|scene| scene.look.layout);
        let area = layout.map(Layout::hover_area);
        // Kursor di popup yang menutupi notch juga tidak membukanya.
        let covered = self.menu_open && !self.hover.open;
        let inside = !passing && !covered && area.is_some_and(|area| area.contains(mouse));
        let dragging = self.dragged.is_some();
        self.hover.update(
            Pointer {
                inside,
                clicked,
                hold: self.preview == Some(Preview::Open)
                    || (dragging || self.menu_open) && self.hover.open,
                delay: settings
                    .open_on_hover
                    .then(|| Duration::from_secs_f64(settings.hover_delay)),
            },
            now,
        );
        self.panel.set_clickable(inside || dragging);
    }

    /// Tombol mouse ditekan di atas notch.
    pub fn press(&mut self) {
        let Some(mouse) = self.mouse() else {
            return;
        };
        self.pressed = self.button_at(mouse);
        if let Some((area, max)) = self.slider()
            && area.contains(mouse)
        {
            self.dragged = Some(value_at(area, mouse, max));
            // SAFETY: jendelanya milik notch ini. Dilepas lagi di `release`.
            unsafe { SetCapture(self.panel.window) };
        }
    }

    pub fn drag(&mut self) {
        if self.dragged.is_some()
            && let (Some(mouse), Some((area, max))) = (self.mouse(), self.slider())
        {
            self.dragged = Some(value_at(area, mouse, max));
        }
    }

    /// Tombol mouse dilepas. Mengembalikan yang diminta pengguna.
    pub fn release(&mut self) -> Option<Action> {
        self.drag();
        let pressed = self.pressed.take();
        if let Some(position) = self.dragged.take() {
            // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
            let _ = unsafe { ReleaseCapture() };
            return Some(Action::Seek(position));
        }
        if !self.hover.open {
            self.clicked = true;
            return None;
        }
        let mouse = self.mouse()?;
        pressed.filter(|pressed| self.button_at(mouse) == Some(*pressed))
    }

    fn mouse(&self) -> Option<Point> {
        Some(self.place.as_ref()?.locate(cursor()))
    }

    fn button_at(&self, mouse: Point) -> Option<Action> {
        let home = self.home.as_ref().filter(|_| self.hover.open)?;
        let mut buttons = home.buttons();
        let button = buttons.find(|button| button.is_enabled() && button.rect.contains(mouse));
        button.map(|button| button.action)
    }

    /// Letak slider posisi dan durasi lagunya, bila bisa digeser.
    fn slider(&self) -> Option<(Rect, i64)> {
        let home = self.home.as_ref().filter(|_| self.hover.open)?;
        home.player.as_ref()?.slider()
    }

    /// Kapan gambar berikutnya dibutuhkan. `None` berarti tidak ada yang bergerak.
    pub fn next_frame(&self, now: Instant) -> Option<Duration> {
        if self.surface.is_none() || self.hidden {
            return None;
        }
        let moving = self.motion.as_ref()?.is_moving(now)
            || self.open_lyrics.is_moving(now)
            || self.closed_lyrics.is_moving(now)
            || self.closed_next.is_moving(now);
        if self.dirty || moving {
            return Some(Duration::ZERO);
        }
        let bars = self.scene.as_ref()?.bars == Bars::Moving;
        let since = self.drawn_at.map_or(Duration::MAX, |drawn| now - drawn);
        bars.then(|| visualizer::FRAME.saturating_sub(since))
    }

    pub fn draw(&mut self, now: Instant) {
        // Setelah gerakan terakhir selesai, satu gambar lagi memasang nilai akhirnya.
        self.dirty = self
            .motion
            .as_ref()
            .is_some_and(|motion| motion.is_moving(now))
            || self.open_lyrics.is_moving(now)
            || self.closed_lyrics.is_moving(now)
            || self.closed_next.is_moving(now);
        self.drawn_at = Some(now);
        let Some(surface) = &self.surface else {
            return;
        };
        if let Err(error) = surface.draw(|canvas| self.paint(canvas, now)) {
            eprintln!("gambar dibuat ulang: {error}");
            self.forget_surface();
        }
    }

    fn paint(&self, canvas: &Canvas, now: Instant) -> Result<()> {
        let (Some(motion), Some(scene)) = (&self.motion, &self.scene) else {
            return Ok(());
        };
        let outline = canvas.path(&motion.outline.at(now))?;
        let shadow = motion.shadow.at(now);
        if shadow > 0.0 {
            let paint = BLACK.faded(shadow);
            let shadow = canvas.blurred(paint, SHADOW_RADIUS, |canvas| {
                canvas.fill(&outline, BLACK);
            })?;
            canvas.image(&shadow);
        }
        canvas.fill(&outline, BLACK);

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
        canvas.clipped(&outline, |canvas| {
            if let Some(halo) = &halo {
                canvas.image(halo);
            }
            self.paint_artwork(canvas, art, radius, motion.art_opacity.at(now))?;
            let bars = motion.bars_opacity.at(now);
            if bars > 0.0 {
                let paint = scene.bars_paint.faded(bars);
                let elapsed = now - self.started;
                scene.bars.draw(canvas, motion.bars.at(now), elapsed, paint);
            }
            let words = motion.words_opacity.at(now);
            self.closed_lyrics.draw(canvas, words, now)?;
            self.closed_next
                .draw(canvas, words * f64::from(NEXT_OPACITY), now)?;
            canvas.faded(motion.home_opacity.at(now), |canvas| {
                canvas.scaled(Point::ZERO, motion.home_scale.at(now), |canvas| {
                    if let Some(home) = &self.home {
                        home.draw(canvas, &self.writer)?;
                    }
                    self.open_lyrics.draw(canvas, 1.0, now)
                })
            })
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
    let mut point = POINT::default();
    // SAFETY: `point` hidup selama ditulis. Gagal hanya selama layar terkunci.
    let read = unsafe { GetCursorPos(&mut point) };
    if read.is_err() {
        return POINT {
            x: i32::MIN / 2,
            y: i32::MIN / 2,
        };
    }
    point
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: fungsinya hanya membaca keadaan tombol.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}
