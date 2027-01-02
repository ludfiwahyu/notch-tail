//! Lirik yang dilepas dari notch dan melayang di atas aplikasi lain. Kapan tampil, ukuran, dan
//! letaknya dihitung di `core`.

use std::time::Instant;

use notch_tail_core::components::press::Press;
use notch_tail_core::features::lyrics::overlay::{
    CORNER_RADIUS, Floating, PADDING, RETURNING_OPACITY, SHADOW, Screen, WIDEST, style,
};
use notch_tail_core::features::music::sync::State;
use notch_tail_core::notch::geometry::{Point, Rect};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::core::Result;

use crate::components::panel::Panel;
use crate::features::lyrics::view::LyricView;
use crate::notch::displays;
use crate::settings::Settings;
use crate::utils::animation::{Animated, Curve, RESIZING, reduce_motion};
use crate::utils::drawing::{BLACK, Canvas, Writer};
use crate::utils::spaces::Cover;
use crate::utils::surface::{Extent, Surface};
use crate::utils::window::{self, USUAL_DPI};

pub struct Overlay {
    panel: Panel,
    writer: Writer,
    /// Hanya ada selama liriknya terlihat.
    surface: Option<(Surface, Extent)>,
    lyrics: LyricView,
    floating: Floating,
    /// Ada dari tombol mouse ditekan di atasnya sampai dilepas.
    press: Press,
    cover: Cover,
    /// Mouse boleh meraihnya walaupun terkunci.
    pub unlocked: bool,
    /// Jendela pengaturan sedang terlihat. Selama itu liriknya tidak disembunyikan layar penuh.
    pub configuring: bool,
    /// Kursor berada di atas jendela aplikasi ini yang ada di depan liriknya.
    yields: bool,
    backdrop: Animated<Rect>,
    /// Kepekatan latarnya, menurut pilihan pengguna.
    darkness: f64,
    opacity: Animated<f64>,
    /// Kembali ke notch bila dilepas sekarang.
    returning: bool,
    /// Ada yang berubah sejak gambar terakhir.
    dirty: bool,
}

impl Overlay {
    pub fn new(panel: Panel) -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            panel,
            writer: Writer::new()?,
            surface: None,
            lyrics: LyricView::new(now),
            floating: Floating::default(),
            press: Press::default(),
            cover: Cover::default(),
            unlocked: false,
            configuring: false,
            yields: false,
            backdrop: Animated::new(Rect::default(), now),
            darkness: 0.0,
            opacity: Animated::new(0.0, now),
            returning: false,
            dirty: false,
        })
    }

    /// Mengikuti pengaturan yang tidak diperiksa tiap tick.
    pub fn configure(&mut self, settings: &Settings) {
        self.panel.hide_in_recordings(settings.hide_in_recordings);
        self.darkness = settings.overlay_backdrop / 100.0;
        self.dirty = true;
    }

    /// Mengalah pada jendela aplikasi ini yang sedang terlihat, kecuali selama liriknya diseret.
    pub fn make_way(&mut self, window: Option<HWND>, now: Instant) {
        let held = self.floating.is_dragged() || self.press.is_held();
        self.yields = self.panel.make_way(window.filter(|_| !held), now);
    }

    /// Pengaturannya baru saja diubah, dan hasilnya terlihat di liriknya.
    pub fn show_change(&self, now: Instant) {
        self.panel.show_change(now);
    }

    /// Dipanggil tiap tick. `preview` menampilkannya walaupun tidak ada lagu.
    pub fn update(
        &mut self,
        state: &State,
        settings: &Settings,
        preview: bool,
        now: Instant,
    ) -> Result<()> {
        let still = reduce_motion();
        let app = state.playback().map(|song| song.app.as_str());
        let hidden = settings.overlay && self.is_covered(settings, app, now);
        self.arrange(state, settings, (preview, hidden), still, now)?;
        self.panel.show(self.surface.is_some());
        let visible = self.opacity.target() > 0.0;
        let scale = near(self.floating.top()).scale;
        // Klik tembus ke aplikasi di belakangnya, kecuali diminta atau selama diseret dari notch.
        let reachable = self.is_reachable(settings);
        let covers = reachable && visible && self.floating.frame(scale).contains(cursor());
        self.panel
            .set_clickable(covers || self.floating.is_dragged() || self.press.is_held());
        Ok(())
    }

    /// Aplikasi layar penuh menyembunyikan liriknya, kecuali selama liriknya sedang diatur. `player`
    /// adalah aplikasi yang memutar lagunya.
    fn is_covered(&mut self, settings: &Settings, player: Option<&str>, now: Instant) -> bool {
        let screen = displays::frame(monitor(self.floating.top()));
        let (window, choice) = (self.panel.window, settings.fullscreen);
        self.cover.hides(screen, window, choice, player, now) && !self.configuring
    }

    fn is_reachable(&self, settings: &Settings) -> bool {
        !self.yields && settings.reaches_overlay(self.cover.front(), self.unlocked)
    }

    /// Menyusun isinya di jendela yang belum tentu terlihat. Urutan pilihannya sama seperti di
    /// `Floating::follow`.
    fn arrange(
        &mut self,
        state: &State,
        settings: &Settings,
        looks: (bool, bool),
        still: bool,
        now: Instant,
    ) -> Result<()> {
        let moment = self.floating.follow(state, settings, looks, still, now);
        if moment.new_song {
            self.lyrics.forget_width();
        }
        if moment.visible {
            let appears = self.surface.is_none();
            if appears {
                self.lyrics.skip_roll();
            }
            let content = &moment.content;
            let screen = near(self.floating.top());
            let style = style(settings, screen, still, screen.scale);
            self.dirty |= self
                .lyrics
                .show(&self.writer, &style, content, moment.progress, now)?;
            let height = style.height(content.pinyin, content.meaning);
            if self.floating.fit(self.lyrics.widest(), height, screen) {
                self.resize(!still && !appears, now);
            }
            let position = settings.overlay_position;
            let position = position.map(|[x, y]| Point::new(x, y));
            self.floating.settle(position, near);
            self.follow_top()?;
        }
        let opacity = if moment.visible { 1.0 } else { 0.0 };
        if self.opacity.target() != opacity {
            let fade = Curve::fade(moment.visible).when(!still);
            self.opacity.go(opacity, fade, now);
            self.dirty = true;
        }
        if !moment.visible && !self.opacity.is_moving(now) {
            self.surface = None;
        }
        Ok(())
    }

    /// Menyesuaikan latar dan tempat teksnya.
    fn resize(&mut self, animated: bool, now: Instant) {
        let size = self.floating.size();
        let spring = Curve::Spring(RESIZING).when(animated);
        let area = Rect::new(-size.width / 2.0, 0.0, size.width, size.height);
        self.backdrop.go(area, spring, now);
        let words = Rect::new(
            area.x + PADDING.width,
            PADDING.height,
            size.width - 2.0 * PADDING.width,
            size.height - 2.0 * PADDING.height,
        );
        self.lyrics.place(words, spring, now);
        self.dirty = true;
    }

    /// Memindahkan jendelanya. Lebarnya selalu cukup untuk teks yang paling lebar.
    fn follow_top(&mut self) -> Result<()> {
        let (top, size) = (self.floating.top(), self.floating.size());
        let (area, extent) = window_at(top, size.height, near(top).scale);
        self.panel.place(area)?;
        match &mut self.surface {
            Some((_, old)) if *old == extent => return Ok(()),
            Some((surface, old)) => {
                surface.resize(&extent)?;
                *old = extent;
            }
            slot => *slot = Some((Surface::new(self.panel.window, &extent)?, extent)),
        }
        self.dirty = true;
        Ok(())
    }

    /// Tombol mouse ditekan di atasnya.
    pub fn press(&self) {
        self.press.begin(self.point());
        // SAFETY: jendelanya milik struct ini. Dilepas lagi di `release`.
        unsafe { SetCapture(self.panel.window) };
    }

    /// Mouse bergerak. Mengembalikan `true` bila liriknya sedang diseret.
    pub fn moved(&self) -> bool {
        self.press.is_held() && self.press.follow(self.point())
    }

    /// Tombol mouse dilepas. Mengembalikan `true` bila tadi menyeret liriknya.
    pub fn release(&self) -> bool {
        // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
        let _ = unsafe { ReleaseCapture() };
        self.press.end()
    }

    /// Letak kursor dalam poin, untuk membedakan klik dari seretan.
    fn point(&self) -> Point {
        let (Point { x, y }, scale) = (cursor(), near(self.floating.top()).scale);
        Point::new(x / scale, y / scale)
    }

    /// Jendelanya sedang ada di layar.
    pub fn is_shown(&self) -> bool {
        self.surface.is_some()
    }

    pub fn is_dragged(&self) -> bool {
        self.floating.is_dragged()
    }

    /// Diseret oleh kursor. `returning` berarti kembali ke notch bila dilepas di sana.
    pub fn drag(&mut self, returning: bool) -> Result<()> {
        let mouse = cursor();
        self.floating
            .drag(mouse, self.surface.is_some(), near(mouse));
        if self.returning != returning {
            self.returning = returning;
            self.dirty = true;
        }
        self.follow_top()
    }

    /// Selesai diseret. Mengembalikan letaknya yang seluruhnya terlihat di layar.
    pub fn drop(&mut self) -> Point {
        self.press.end();
        self.returning = false;
        self.dirty = true;
        self.floating.drop(near)
    }

    /// Ada yang harus digambar sekarang.
    pub fn is_moving(&self, now: Instant) -> bool {
        self.surface.is_some()
            && (self.dirty
                || self.lyrics.is_moving(now)
                || self.backdrop.is_moving(now)
                || self.opacity.is_moving(now))
    }

    pub fn draw(&mut self, now: Instant) {
        // Setelah gerakan terakhir selesai, satu gambar lagi memasang nilai akhirnya.
        self.dirty = false;
        self.dirty = self.is_moving(now);
        let Some((surface, _)) = &self.surface else {
            return;
        };
        if let Err(error) = surface.draw(|canvas| self.paint(canvas, now)) {
            eprintln!("gambar lirik melayang dibuat ulang: {error}");
            self.surface = None;
        }
    }

    fn paint(&self, canvas: &Canvas, now: Instant) -> Result<()> {
        let returning = if self.returning {
            RETURNING_OPACITY
        } else {
            1.0
        };
        canvas.faded(self.opacity.at(now) * returning, |canvas| {
            let backdrop = self.backdrop.at(now);
            canvas.rounded(backdrop, CORNER_RADIUS, BLACK.faded(self.darkness));
            let (radius, opacity) = SHADOW;
            let mut drawn = Ok(());
            let shadow = canvas.blurred(BLACK.faded(opacity), radius, |canvas| {
                drawn = self.lyrics.draw(canvas, 1.0, now);
            })?;
            drawn?;
            canvas.image(&shadow);
            self.lyrics.draw(canvas, 1.0, now)
        })
    }
}

/// Jendela untuk latar setinggi `height` yang tengah atasnya di `top`, dalam piksel.
fn window_at(top: Point, height: f64, pixels: f64) -> (RECT, Extent) {
    // Lebar genap, supaya tengahnya tepat di batas piksel.
    let half = (WIDEST * pixels / 2.0).ceil() as i32;
    let (x, y) = (top.x.round() as i32, top.y.round() as i32);
    let height = (height * pixels).ceil() as i32;
    let area = RECT {
        left: x - half,
        top: y,
        right: x + half,
        bottom: y + height,
    };
    let extent = Extent {
        width: 2 * half as u32,
        height: height as u32,
        origin: (half, 0),
        pixels,
    };
    (area, extent)
}

fn monitor(Point { x, y }: Point) -> HMONITOR {
    let point = POINT {
        x: x as i32,
        y: y as i32,
    };
    // SAFETY: tanpa syarat. Selalu ada layar yang terdekat.
    unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) }
}

/// Layar yang paling dekat dengan titik itu.
fn near(point: Point) -> Screen {
    // Gagal hanya selama tidak ada layar yang terpasang.
    let (work, dpi) = window::workspace(monitor(point)).unwrap_or((RECT::default(), 96));
    let RECT {
        left,
        top,
        right,
        bottom,
    } = work;
    let [left, top, right, bottom] = [left, top, right, bottom].map(f64::from);
    Screen {
        area: Rect::new(left, top, right - left, bottom - top),
        scale: f64::from(dpi) / USUAL_DPI,
    }
}

/// Letak kursor dalam piksel layar.
fn cursor() -> Point {
    let (x, y) = window::cursor();
    Point::new(f64::from(x), f64::from(y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    use crate::notch::pictures::{bmp, folder};
    use crate::settings::{Front, Fullscreen};
    use crate::utils::window::{Handler, Window};
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_TOPMOST, WS_POPUP};
    use windows::core::{init_mta, w};

    /// Lirik contoh yang melayang. Piksel, lebar gambar, dan ukuran latarnya.
    fn picture(overlay: &mut Overlay, settings: &Settings) -> (Vec<[u8; 4]>, usize, Rect) {
        let now = Instant::now();
        let state = State::default();
        overlay.configure(settings);
        overlay
            .arrange(&state, settings, (true, false), true, now)
            .unwrap();
        let (surface, _) = overlay.surface.as_ref().unwrap();
        let later = now + Duration::from_secs(3);
        let (pixels, width) = surface
            .picture(|canvas| overlay.paint(canvas, later))
            .unwrap();
        (pixels, width, overlay.backdrop.target())
    }

    fn overlay() -> Overlay {
        init_mta().unwrap();
        Overlay::new(Panel::new(Box::new(|_, _, _| None)).unwrap()).unwrap()
    }

    #[test]
    fn the_background_is_as_dark_as_chosen() {
        let mut overlay = overlay();
        for (backdrop, alpha) in [(100.0, 255), (0.0, 0)] {
            let settings = Settings {
                overlay: true,
                overlay_backdrop: backdrop,
                ..Settings::default()
            };
            let (pixels, width, area) = picture(&mut overlay, &settings);
            let height = pixels.len() / width;
            // Di tengah tepi bawah, di bawah teksnya.
            let inside = pixels[(height - 3) * width + width / 2];
            assert_eq!(inside[3], alpha, "latar {backdrop}%");
            assert_eq!(pixels[height / 2 * width], [0; 4], "di luar latarnya");
            let words = pixels.iter().filter(|pixel| pixel[0] > 200).count();
            assert!(words > 500, "liriknya tertulis");
            assert!(area.height > 60.0);
        }
    }

    #[test]
    fn it_makes_way_for_the_settings_window_unless_it_is_dragged() {
        let mut overlay = overlay();
        let handler: Handler = Box::new(|_, _, _| None);
        let window = Window::new(w!("Tes"), WS_POPUP, WS_EX_TOPMOST, handler).unwrap();
        let (window, now) = (Some(window.handle), Instant::now());
        overlay.make_way(window, now);
        assert_eq!(overlay.panel.behind(), window);
        overlay.press.begin(Point::ZERO);
        overlay.make_way(window, now);
        assert_eq!(overlay.panel.behind(), None, "sedang diseret");
        overlay.press.end();
        overlay.make_way(window, now);
        assert_eq!(overlay.panel.behind(), window);
        overlay.make_way(None, now);
        assert_eq!(overlay.panel.behind(), None, "ditutup");
    }

    #[test]
    fn a_fullscreen_app_does_not_hide_lyrics_that_are_being_set_up() {
        let mut overlay = overlay();
        let settings = Settings {
            overlay: true,
            fullscreen: Fullscreen::Always,
            ..Settings::default()
        };
        overlay.cover = Cover::over(Front {
            covers: true,
            game: false,
        });
        for (configuring, hidden) in [(false, true), (true, false)] {
            overlay.configuring = configuring;
            let covered = overlay.is_covered(&settings, None, Instant::now());
            assert_eq!(covered, hidden, "pengaturan terbuka: {configuring}");
        }
    }

    /// Selama jendela pengaturan terbuka, liriknya bisa digeser tanpa menahan tombol apa pun.
    #[test]
    fn it_can_be_clicked_unless_it_is_behind_the_settings_window() {
        let mut overlay = overlay();
        overlay.unlocked = true;
        for (yields, reached) in [(false, true), (true, false)] {
            overlay.yields = yields;
            assert_eq!(overlay.is_reachable(&Settings::default()), reached);
        }
    }

    #[test]
    fn it_fades_while_it_would_return_to_the_notch() {
        let mut overlay = overlay();
        let settings = Settings {
            overlay: true,
            ..Settings::default()
        };
        let brightest = |pixels: Vec<[u8; 4]>| pixels.iter().map(|pixel| pixel[0]).max();
        let (before, ..) = picture(&mut overlay, &settings);
        overlay.returning = true;
        let (after, ..) = picture(&mut overlay, &settings);
        assert!(brightest(before) > Some(240));
        assert!(brightest(after) < Some(130));
    }

    /// `cargo test -p notch-tail-windows save_overlay -- --ignored --nocapture`
    #[test]
    #[ignore = "hanya untuk dilihat sendiri"]
    fn save_overlay() {
        let mut overlay = overlay();
        for (name, backdrop, next_lines, outline_width) in [
            ("latar", 70.0, 1, 0.0),
            ("bening", 0.0, 0, 0.0),
            ("garis-tepi", 0.0, 1, 8.0),
        ] {
            let settings = Settings {
                overlay: true,
                overlay_backdrop: backdrop,
                next_lines,
                outline_width,
                ..Settings::default()
            };
            let (mut pixels, width, _) = picture(&mut overlay, &settings);
            for pixel in &mut pixels {
                let back = 200 * u32::from(255 - pixel[3]) / 255;
                *pixel = pixel.map(|value| (u32::from(value) + back).min(255) as u8);
            }
            let path = folder().join(format!("melayang-{name}.bmp"));
            fs::write(path, bmp(&pixels, width)).unwrap();
        }
    }

    #[test]
    fn the_window_is_centred_on_the_lyrics_at_any_scale() {
        for pixels in [1.0, 1.25, 1.5, 2.0] {
            let (area, extent) = window_at(Point::new(-700.4, 300.6), 84.0, pixels);
            assert_eq!((area.left + area.right, area.top), (-1400, 301));
            assert_eq!(area.right - area.left, extent.width as i32);
            assert_eq!(area.bottom - area.top, extent.height as i32);
            assert_eq!(
                (extent.origin.0 * 2, extent.origin.1),
                (extent.width as i32, 0)
            );
            assert!(f64::from(extent.width) >= WIDEST * pixels);
        }
    }
}
