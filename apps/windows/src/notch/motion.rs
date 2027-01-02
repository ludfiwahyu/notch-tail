//! Gerakan notch dari satu susunan ke susunan berikutnya.

use std::time::Instant;

use notch_tail_core::notch::geometry::{Layout, Point, Rect, Segment, Sides, Size};
use notch_tail_core::notch::gesture;

use crate::settings::Backdrop;
use crate::utils::animation::{Animated, CLOSING, Curve, OPENING, RESIZING, SMOOTH};

const GLOW_OPACITY: f64 = 0.55;
const SHADOW_OPACITY: f64 = 0.7;
/// Isi notch muncul sambil membesar dari ukuran ini.
const CONTENT_SCALE: f64 = 0.8;

/// Susunan yang sedang tampil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub layout: Layout,
    /// Ukuran notch yang tertutup di layar ini.
    pub closed: Size,
    pub backdrop: Backdrop,
    /// Kepekatan latarnya.
    pub darkness: f64,
    /// Berbayang: terbuka, atau kursor sedang di atasnya.
    pub raised: bool,
    pub glowing: bool,
    /// Ada lirik di notch yang tertutup.
    pub singing: bool,
}

/// Latar di belakang satu objek di notch yang tertutup.
pub struct Pad {
    pub area: Animated<Rect>,
    pub darkness: Animated<f64>,
}

impl Pad {
    fn new(now: Instant) -> Self {
        Self {
            area: Animated::new(Rect::default(), now),
            darkness: Animated::new(0.0, now),
        }
    }

    /// Tanpa objeknya, latarnya memudar di tempat terakhirnya.
    fn go(&mut self, area: Option<Rect>, darkness: f64, spring: Curve, now: Instant) {
        let (shown, visible) = (self.darkness.target() > 0.0, area.is_some());
        if let Some(area) = area {
            // Yang baru muncul tidak bergeser dari tempat objek sebelumnya.
            self.area.go(area, spring.when(shown), now);
        }
        let fade = if shown && visible {
            spring
        } else {
            Curve::fade(visible).when(!matches!(spring, Curve::Jump))
        };
        let darkness = if visible { darkness } else { 0.0 };
        self.darkness.go(darkness, fade, now);
    }
}

/// Letak dan kepekatan setiap bagian, yang semuanya bergerak ke susunan terakhir.
pub struct Motion {
    /// Letak notch-nya di layar. Semua bagian lain dihitung dari sini.
    pub at: Animated<Point>,
    pub outline: Animated<[Segment; 9]>,
    /// Kepekatan latar seluruh notch, dan latar di belakang objek di notch yang terbuka.
    pub ground: Animated<f64>,
    pub home_pads: Animated<f64>,
    /// Latar di belakang objek di kiri, di kanan, dan di bawah notch yang tertutup.
    pub pads: [Pad; 3],
    pub shadow: Animated<f64>,
    pub glow: Animated<f64>,
    pub art: Animated<Rect>,
    pub art_radius: Animated<f64>,
    pub art_opacity: Animated<f64>,
    /// Ikon aplikasi pemutar di sudut sampul.
    pub app_icon: Animated<Rect>,
    pub app_icon_opacity: Animated<f64>,
    /// Visualizer, atau wajah di tempat yang sama.
    pub bars: Animated<Rect>,
    pub bars_opacity: Animated<f64>,
    pub face_opacity: Animated<f64>,
    /// Lirik di notch yang tertutup.
    pub words_opacity: Animated<f64>,
    /// Isi notch yang terbuka.
    pub home_opacity: Animated<f64>,
    pub home_scale: Animated<f64>,
    /// Ukuran seluruh notch dan kepekatan isinya selama pengguna menggulir di atasnya.
    pub swipe_scale: Animated<f64>,
    pub swipe_opacity: Animated<f64>,
}

impl Motion {
    pub fn new(look: Look, now: Instant) -> Self {
        let layout = look.layout;
        let mut motion = Self {
            at: Animated::new(layout.at, now),
            outline: Animated::new(layout.outline(), now),
            ground: Animated::new(0.0, now),
            home_pads: Animated::new(0.0, now),
            pads: [(); 3].map(|()| Pad::new(now)),
            shadow: Animated::new(0.0, now),
            glow: Animated::new(0.0, now),
            art: Animated::new(layout.art, now),
            art_radius: Animated::new(0.0, now),
            art_opacity: Animated::new(0.0, now),
            app_icon: Animated::new(layout.app_icon, now),
            app_icon_opacity: Animated::new(0.0, now),
            bars: Animated::new(layout.bars, now),
            bars_opacity: Animated::new(0.0, now),
            face_opacity: Animated::new(0.0, now),
            words_opacity: Animated::new(0.0, now),
            home_opacity: Animated::new(0.0, now),
            home_scale: Animated::new(CONTENT_SCALE, now),
            swipe_scale: Animated::new(1.0, now),
            swipe_opacity: Animated::new(1.0, now),
        };
        motion.go(look, look.layout.open, false, now);
        motion
    }

    /// `was_open` menentukan pegas yang dipakai.
    pub fn go(&mut self, look: Look, was_open: bool, animated: bool, now: Instant) {
        let Look { layout, .. } = look;
        let spring = match (was_open, layout.open) {
            (false, true) => OPENING,
            (true, false) => CLOSING,
            _ => RESIZING,
        };
        let spring = Curve::Spring(spring).when(animated);
        let on = |visible: bool| if visible { 1.0 } else { 0.0 };
        self.at.go(layout.at, spring, now);
        self.outline.go(layout.outline(), spring, now);
        let objects = look.backdrop == Backdrop::Objects;
        let (ground, home_pads, pads) = if objects {
            (0.0, look.darkness, layout.pads(look.closed))
        } else {
            (look.darkness, 0.0, [None; 3])
        };
        let smooth = Curve::Spring(SMOOTH).when(animated);
        self.ground.go(ground, smooth, now);
        self.home_pads.go(home_pads, smooth, now);
        for (pad, area) in self.pads.iter_mut().zip(pads) {
            pad.go(area, look.darkness, spring, now);
        }
        self.shadow
            .go(on(look.raised) * SHADOW_OPACITY, spring, now);
        self.glow.go(on(look.glowing) * GLOW_OPACITY, spring, now);
        self.art.go(layout.art, spring, now);
        self.art_radius.go(layout.art_radius(), spring, now);
        self.art_opacity
            .go(f64::from(layout.art_opacity), spring, now);
        self.app_icon.go(layout.app_icon, spring, now);
        let icon = on(layout.open && layout.art_opacity > 0.0);
        self.app_icon_opacity.go(icon, spring, now);
        self.bars.go(layout.bars, spring, now);
        for (opacity, visible) in [
            (
                &mut self.bars_opacity,
                layout.art_opacity > 0.0 && !layout.open,
            ),
            (&mut self.face_opacity, layout.sides == Sides::Face),
            (&mut self.words_opacity, look.singing),
            (&mut self.home_opacity, layout.open),
        ] {
            opacity.go(on(visible), Curve::fade(visible).when(animated), now);
        }
        let scale = if layout.open { 1.0 } else { CONTENT_SCALE };
        self.home_scale
            .go(scale, Curve::Spring(SMOOTH).when(animated), now);
    }

    /// Notch sedikit mengikuti gerakan membuka atau menutup yang belum selesai.
    pub fn swipe(&mut self, progress: f64, open: bool, animated: bool, now: Instant) {
        let spring = Curve::Spring(RESIZING).when(animated);
        self.swipe_scale.go(gesture::scale(progress), spring, now);
        if open {
            self.swipe_opacity
                .go(gesture::opacity(progress), spring, now);
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.at.is_moving(now)
            || self.outline.is_moving(now)
            || self
                .pads
                .iter()
                .any(|pad| pad.area.is_moving(now) || pad.darkness.is_moving(now))
            || self.art.is_moving(now)
            || self.app_icon.is_moving(now)
            || self.bars.is_moving(now)
            || [
                &self.ground,
                &self.home_pads,
                &self.shadow,
                &self.glow,
                &self.art_radius,
                &self.art_opacity,
                &self.app_icon_opacity,
                &self.bars_opacity,
                &self.face_opacity,
                &self.words_opacity,
                &self.home_opacity,
                &self.home_scale,
                &self.swipe_scale,
                &self.swipe_opacity,
            ]
            .into_iter()
            .any(|value| value.is_moving(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notch_tail_core::notch::geometry::{Below, Body, Columns, Size, Sizes};
    use std::time::Duration;

    const NOTCH: Size = Size::new(185.0, 32.0);

    fn columns() -> Columns {
        Columns::new(NOTCH, Sizes::LARGEST, false, false)
    }

    fn look(layout: Layout) -> Look {
        Look {
            layout,
            closed: NOTCH,
            backdrop: Backdrop::Black,
            darkness: 1.0,
            raised: layout.open,
            glowing: layout.open,
            singing: false,
        }
    }

    #[test]
    fn opening_ends_at_the_open_layout() {
        let start = Instant::now();
        let closed = look(Layout::closed(NOTCH, Sides::Song, Below::Nothing));
        let open = look(Layout::open(
            NOTCH,
            Body::Player { playing: true },
            columns(),
            60.0,
        ));
        let mut motion = Motion::new(closed, start);
        assert!(!motion.is_moving(start), "susunan pertama langsung tampil");
        assert_eq!(motion.home_opacity.at(start), 0.0);

        motion.go(open, false, true, start);
        assert!(motion.is_moving(start));
        let end = start + Duration::from_secs(2);
        assert!(!motion.is_moving(end));
        assert_eq!(motion.outline.at(end), open.layout.outline());
        assert_eq!(motion.art.at(end), open.layout.art);
        assert_eq!(motion.home_opacity.at(end), 1.0);
        assert_eq!(motion.home_scale.at(end), 1.0);
        assert_eq!(motion.bars_opacity.at(end), 0.0);
    }

    #[test]
    fn a_pad_appears_at_its_object_and_fades_where_it_was() {
        let start = Instant::now();
        let objects = |sides| Look {
            backdrop: Backdrop::Objects,
            darkness: 0.5,
            ..look(Layout::closed(NOTCH, sides, Below::Nothing))
        };
        let mut motion = Motion::new(objects(Sides::Empty), start);
        assert_eq!(
            motion.ground.at(start),
            0.0,
            "notch-nya sendiri tidak berlatar"
        );
        let shown = objects(Sides::Song);
        let [Some(cover), ..] = shown.layout.pads(NOTCH) else {
            panic!("sampulnya berlatar");
        };
        motion.go(shown, false, true, start);
        assert_eq!(motion.pads[0].area.at(start), cover);
        assert_eq!(motion.pads[0].darkness.at(start), 0.0);
        let middle = start + Duration::from_secs(2);
        assert_eq!(motion.pads[0].darkness.at(middle), 0.5);

        motion.go(objects(Sides::Empty), false, true, middle);
        let end = middle + Duration::from_secs(2);
        assert_eq!(motion.pads[0].area.at(end), cover);
        assert_eq!(motion.pads[0].darkness.at(end), 0.0);
        assert!(!motion.is_moving(end));
    }

    #[test]
    fn nothing_moves_without_animation() {
        let start = Instant::now();
        let closed = look(Layout::closed(NOTCH, Sides::Empty, Below::Nothing));
        let open = look(Layout::open(NOTCH, Body::Message, columns(), 0.0));
        let mut motion = Motion::new(closed, start);
        motion.go(open, false, false, start);
        assert!(!motion.is_moving(start));
        assert_eq!(motion.outline.at(start), open.layout.outline());
    }
}
