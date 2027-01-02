//! Menggambar notch ke memori, tanpa menampilkannya di layar.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use notch_tail_core::features::lyrics::{Line, lrc};
use notch_tail_core::features::mirror::Failure;
use notch_tail_core::features::music::sync::{self, Lyrics, State};
use notch_tail_core::features::music::{Command, Error, Platform, Playback, Player, Repeat, Track};
use notch_tail_core::notch::closed::{TitlePlace, title_place};
use notch_tail_core::notch::geometry::{self, Size, notice_sides};
use tempfile::TempDir;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, PW_RENDERFULLCONTENT, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{init_mta, w};

use super::*;
use crate::features::battery::Battery;
use crate::features::{music, shelf};
use crate::settings::{
    self, Color, Front, Fullscreen, Lock, LyricPlace, MAX_NEXT_LINES, PeekStyle, PlayerStyle, Roll,
    Source, Weight,
};
use crate::utils::window::{Handler, Window};

const SCREEN: RECT = RECT {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1080,
};
/// Layar itu tanpa taskbar-nya.
const WORK: RECT = RECT {
    bottom: 1032,
    ..SCREEN
};
const LRC: &str = "[00:00.00]今天的天气很好\n[00:20.00]我们一起去海边唱歌\n[00:40.00]繁體字夢想飛翔\n[00:50.00]Selesai";

const GAME: Front = Front {
    covers: false,
    game: true,
};
const FILM: Front = Front {
    covers: true,
    game: false,
};

/// Satu lagu yang selalu berada di posisi yang sama.
struct Song(Option<Playback>);

impl Platform for Song {
    fn player(&self, _source: Source) -> Box<dyn Player> {
        Box::new(Self(self.0.clone()))
    }
}

impl Player for Song {
    fn read(&self, _previous: Option<&Playback>) -> std::result::Result<Option<Playback>, Error> {
        let read_at = Instant::now();
        Ok(self.0.clone().map(|song| Playback { read_at, ..song }))
    }

    fn send(&self, _command: Command) -> std::result::Result<(), Error> {
        Ok(())
    }
}

pub fn song(playing: bool) -> Playback {
    let url = "sampul".to_string();
    Playback {
        app: "tes".into(),
        track: Track {
            id: "song:tes".into(),
            name: "今天的天气".into(),
            artist: "Penyanyi Percobaan".into(),
            album: "Album".into(),
            duration_ms: 60_000,
            artwork_url: url.clone(),
        },
        playing,
        shuffling: true,
        repeat: Repeat::Off,
        can_repeat_one: true,
        unavailable: Vec::new(),
        volume: None,
        favorite: None,
        artwork: Some(Arc::new(Artwork { url, data: cover() })),
        read_ms: 8_000,
        read_at: Instant::now(),
    }
}

/// BMP 32 bit dari piksel biru, hijau, merah, dan alfa. Baris pertama paling atas.
pub fn bmp(pixels: &[[u8; 4]], width: usize) -> Vec<u8> {
    let height = pixels.len() / width;
    let size = 54 + pixels.len() as u32 * 4;
    let mut file = b"BM".to_vec();
    let (width, height) = (width as u32, (height as i32).wrapping_neg() as u32);
    for value in [
        size,
        0,
        54,
        40,
        width,
        height,
        1 | 32 << 16,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        file.extend(value.to_le_bytes());
    }
    file.extend(pixels.as_flattened());
    file
}

/// Isi jendela seperti yang terlihat di layar, termasuk kontrol milik Windows di dalamnya.
pub fn photograph(window: HWND) -> (Vec<[u8; 4]>, usize) {
    let mut area = RECT::default();
    // SAFETY: semua objeknya dilepas di sini, dan `pixels` cukup untuk seluruh gambarnya.
    unsafe {
        GetClientRect(window, &mut area).unwrap();
        let (width, height) = (area.right, area.bottom);
        let screen = GetDC(None);
        let (canvas, picture) = (
            CreateCompatibleDC(Some(screen)),
            CreateCompatibleBitmap(screen, width, height),
        );
        let old = SelectObject(canvas, picture.into());
        // Menunggu gambar terakhirnya sampai ke layar, termasuk jendela di dalamnya.
        for _ in 0..4 {
            DwmFlush().unwrap();
        }
        let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
        assert!(PrintWindow(window, canvas, flags).as_bool());
        SelectObject(canvas, old);
        let mut look = BITMAPINFO::default();
        look.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        look.bmiHeader.biWidth = width;
        look.bmiHeader.biHeight = -height;
        look.bmiHeader.biPlanes = 1;
        look.bmiHeader.biBitCount = 32;
        let mut pixels = vec![[0; 4]; (width * height) as usize];
        let buffer = Some(pixels.as_mut_ptr().cast());
        let lines = height as u32;
        GetDIBits(canvas, picture, 0, lines, buffer, &mut look, DIB_RGB_COLORS);
        let _ = DeleteObject(picture.into());
        let _ = DeleteDC(canvas);
        ReleaseDC(None, screen);
        (pixels, width as usize)
    }
}

/// Sampul oranye ke ungu.
fn cover() -> Vec<u8> {
    let pixels: Vec<[u8; 4]> = (0..64 * 64)
        .map(|index| (index % 64 + index / 64) as u8)
        .map(|step| [40 + step, 110 - step / 2, 250 - step, 255])
        .collect();
    bmp(&pixels, 64)
}

/// Pemutar yang selalu memutar `song`, dengan lirik yang sudah dimuat dari `folder`.
pub fn play(song: Playback, folder: PathBuf) -> (Arc<Mutex<State>>, Sender<Command>) {
    start(Arc::new(Song(Some(song))), folder, true)
}

fn start(
    platform: Arc<dyn Platform>,
    folder: PathBuf,
    waits: bool,
) -> (Arc<Mutex<State>>, Sender<Command>) {
    let (state, commands) = sync::start(platform, folder);
    let deadline = Instant::now() + Duration::from_secs(10);
    while waits && !matches!(state.lock().unwrap().lyrics, Lyrics::Found(_)) {
        assert!(Instant::now() < deadline, "liriknya tidak dimuat");
        thread::sleep(Duration::from_millis(5));
    }
    (state, commands)
}

/// Notch dengan lagu yang liriknya sudah dimuat.
struct Scenery {
    notch: Notch,
    place: Place,
    state: Arc<Mutex<State>>,
    /// Tempat isi raknya disimpan.
    _shelf: TempDir,
}

impl Scenery {
    fn new(song: Option<Playback>, dpi: u32) -> Self {
        let thread = thread::current().id();
        let name = format!("notch-tail-gambar-{}-{thread:?}", process::id());
        let folder = env::temp_dir().join(name);
        lrc::save(&folder, "song:tes", LRC).unwrap();
        let waits = song.is_some();
        let scenery = Self::of(Arc::new(Song(song)), folder.clone(), waits, dpi);
        // Liriknya sudah dimuat.
        fs::remove_dir_all(folder).unwrap();
        scenery
    }

    /// Menunggu liriknya dimuat bila `waits`.
    fn of(platform: Arc<dyn Platform>, folder: PathBuf, waits: bool, dpi: u32) -> Self {
        init_mta().unwrap();
        let kept = tempfile::tempdir().unwrap();
        let shelf = Rc::new(Shelf::load(kept.path().join("shelf.toml")));
        let (state, _commands) = start(platform, folder, waits);
        let panel = Panel::new(Box::new(|_, _, _| None)).unwrap();
        let place = Self::place(&settings::defaults(), dpi);
        let mut notch = Notch::new(panel, shelf).unwrap();
        notch.place = Some(place.clone());
        notch.surface = Some(Surface::new(notch.panel.window, &place.extent()).unwrap());
        Self {
            notch,
            place,
            state,
            _shelf: kept,
        }
    }

    fn place(settings: &Settings, dpi: u32) -> Place {
        Place::new(SCREEN, WORK, dpi, settings, tallest_lyrics())
    }

    /// Memindahkan notch ke tempat pilihan di pengaturan.
    fn move_to(&mut self, settings: &Settings) {
        let dpi = (self.place.pixels * 96.0) as u32;
        self.place = Self::place(settings, dpi);
        let place = Some(self.place.clone());
        self.notch.move_to(place, settings).unwrap();
    }

    fn layout(&self) -> Layout {
        self.notch.scene.as_ref().unwrap().look.layout
    }

    /// Gambarnya setelah semua animasi selesai.
    fn picture(&mut self, settings: &Settings, open: bool, mouse: Point) -> Picture {
        let now = Instant::now();
        self.notch.hover.open = open;
        let state = self.state.lock().unwrap();
        let tick = Tick {
            state: &state,
            settings,
            place: &self.place,
            preview: self.notch.preview,
            reduce_motion: true,
            now,
        };
        self.notch.show(&tick, mouse).unwrap();
        let later = now + Duration::from_secs(3);
        let surface = self.notch.surface.as_ref().unwrap();
        let drawn = surface.picture(|canvas| self.notch.paint(canvas, later));
        let (pixels, width) = drawn.unwrap();
        let (x, y) = self.place.extent().origin;
        let (scale, at) = (self.place.pixels, self.layout().at);
        Picture {
            pixels,
            width,
            scale,
            origin: (f64::from(x) + at.x * scale, f64::from(y) + at.y * scale),
        }
    }
}

struct Picture {
    pixels: Vec<[u8; 4]>,
    width: usize,
    scale: f64,
    /// Letak tengah tepi atas notch-nya, dalam piksel.
    origin: (f64, f64),
}

impl Picture {
    /// Biru, hijau, merah, dan alfa di titik itu. Titik asalnya di tengah tepi atas notch.
    fn at(&self, x: f64, y: f64) -> [u8; 4] {
        let (column, row) = (
            self.origin.0 + x * self.scale,
            self.origin.1 + y * self.scale,
        );
        self.pixels[row as usize * self.width + column as usize]
    }

    /// Ada piksel yang lebih terang daripada hitam di kotak itu.
    fn has_ink(&self, area: Rect) -> bool {
        let steps = |start: f64, length: f64| (0..length as usize).map(move |i| start + i as f64);
        steps(area.y, area.height)
            .any(|y| steps(area.x, area.width).any(|x| self.at(x, y)[..3].iter().any(|c| *c > 80)))
    }

    /// Di atas latar abu-abu muda, supaya bayangannya terlihat.
    fn save(&self, path: &Path) {
        self.save_over(path, |_, _| [200; 3]);
    }

    /// Di atas latar yang warnanya biru, hijau, dan merah dari `back`.
    fn save_over(&self, path: &Path, back: impl Fn(usize, usize) -> [u8; 3]) {
        let over = |(index, &[b, g, r, a]): (usize, &[u8; 4])| {
            let behind = back(index % self.width, index / self.width);
            let mix = |own: u8, behind: u8| {
                let seen = u32::from(behind) * u32::from(255 - a) / 255;
                (u32::from(own) + seen).min(255) as u8
            };
            [mix(b, behind[0]), mix(g, behind[1]), mix(r, behind[2]), 255]
        };
        let pixels: Vec<_> = self.pixels.iter().enumerate().map(over).collect();
        fs::write(path, bmp(&pixels, self.width)).unwrap();
    }
}

const AWAY: Point = Point::new(5_000.0, 5_000.0);

/// Notch bisa diklik di titik itu. Tombol mouse yang sedang ditekan pengguna mengubah hasilnya, jadi
/// ditunggu sampai dilepas.
fn clickable(notch: &mut Notch, settings: &Settings, mouse: Point) -> bool {
    loop {
        notch.hover = Hover::new(Instant::now());
        notch.follow_mouse(mouse, settings, false, Instant::now());
        if !window::is_pressed() {
            return notch.panel.is_clickable();
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Tempat gambar untuk dilihat sendiri.
pub fn folder() -> PathBuf {
    let folder = env::temp_dir().join("notch-tail-gambar");
    fs::create_dir_all(&folder).unwrap();
    println!("disimpan di {}", folder.display());
    folder
}

#[test]
fn the_closed_notch_covers_only_its_own_shape() {
    for dpi in [96, 144] {
        let mut scenery = Scenery::new(None, dpi);
        let notch = scenery.place.notch;
        let picture = scenery.picture(&Settings::default(), false, AWAY);
        assert_eq!(
            picture.at(0.0, 0.0),
            [0, 0, 0, 255],
            "menempel di tepi atas"
        );
        assert_eq!(picture.at(0.0, notch.height - 2.0), [0, 0, 0, 255]);
        assert_eq!(picture.at(0.0, notch.height + 20.0), [0; 4]);
        assert_eq!(picture.at(notch.width / 2.0 + 60.0, 2.0), [0; 4]);
    }
}

#[test]
fn only_the_objects_are_dark_in_their_theme() {
    for dpi in [96, 144] {
        let mut scenery = Scenery::new(Some(song(true)), dpi);
        let mut settings = Settings {
            backdrop: Backdrop::Objects,
            backdrop_opacity: 60.0,
            closed_lyrics: false,
            ..Settings::default()
        };
        let dark = |[blue, green, red, alpha]: [u8; 4], expected: u8| {
            [blue, green, red] == [0; 3] && alpha.abs_diff(expected) <= 2
        };
        let picture = scenery.picture(&settings, false, AWAY);
        let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
        let middle = layout.strip / 2.0;
        let (left, right) = (-layout.width / 2.0, layout.width / 2.0);
        for x in [-80.0, -40.0, 0.0, 40.0, 80.0, left + 1.0, right - 2.0] {
            assert_eq!(picture.at(x, middle), [0; 4], "kosong di {x}");
        }
        let art = layout.art;
        let cover = picture.at(art.x + art.width / 2.0, middle);
        assert_eq!(cover[3], 255, "sampulnya tetap utuh");
        // Di atas batang visualizer, yang tidak pernah sampai ke sana.
        let bars = layout.bars;
        let above = picture.at(bars.x + bars.width / 2.0, bars.y - 3.0);
        assert!(dark(above, 153), "{above:?}");

        settings.backdrop = Backdrop::Clear;
        let picture = scenery.picture(&settings, false, AWAY);
        for x in [-80.0, 0.0, 80.0] {
            let pixel = picture.at(x, middle);
            assert!(dark(pixel, 153), "{pixel:?}");
        }
        settings.backdrop_opacity = 0.0;
        let picture = scenery.picture(&settings, false, AWAY);
        assert_eq!(
            picture.at(0.0, middle),
            [0; 4],
            "tidak berlatar sama sekali"
        );

        settings.backdrop = Backdrop::Objects;
        settings.backdrop_opacity = 60.0;
        let picture = scenery.picture(&settings, true, AWAY);
        let home = scenery.notch.home.clone().unwrap();
        let pads: Vec<_> = home.pads().collect();
        assert_eq!(pads.len(), 3, "tab, tombol di kanannya, dan pemutar");
        for pad in pads {
            let pixel = picture.at(pad.x + 1.5, pad.y + pad.height / 2.0);
            assert!(pixel[3] >= 151, "{pixel:?}");
        }
        assert_eq!(
            picture.at(0.0, middle),
            [0; 4],
            "di antara tab dan tombolnya"
        );
    }
}

#[test]
fn a_popup_opens_right_below_the_notch() {
    for (dpi, pixels) in [(96, 1.0), (144, 1.5)] {
        let mut scenery = Scenery::new(None, dpi);
        let below = |scenery: &Scenery| match scenery.notch.beside().unwrap() {
            popup::Place::Beside { middle, below, .. } => (middle, below),
            place => panic!("{place:?}"),
        };
        let mut settings = settings::defaults();
        settings.shelf = true;
        scenery.picture(&settings, false, AWAY);
        let closed = below(&scenery);
        assert_eq!(closed.0, (SCREEN.left + SCREEN.right) / 2);
        scenery.picture(&settings, true, AWAY);
        let open = below(&scenery);
        assert_eq!(open.0, closed.0);
        let height = f64::from(open.1 - SCREEN.top) / pixels;
        assert!(open.1 > closed.1 && height < 260.0, "{closed:?} {open:?}");
    }
}

#[test]
fn a_moved_notch_is_drawn_and_reached_where_the_user_wants_it() {
    for dpi in [96, 144] {
        let mut scenery = Scenery::new(Some(song(true)), dpi);
        for (notch_x, notch_y) in [(50.0, 0.0), (0.0, 0.0), (100.0, 100.0), (30.0, 60.0)] {
            let settings = Settings {
                notch_x,
                notch_y,
                // Supaya sudut yang membulat benar-benar kosong.
                shadow: false,
                ..settings::defaults()
            };
            scenery.move_to(&settings);
            for open in [false, true] {
                let case = format!("{dpi} {notch_x} {notch_y} {open}");
                let picture = scenery.picture(&settings, open, AWAY);
                let layout = scenery.layout();
                assert_eq!(layout.floats, notch_y > 0.0, "{case}");
                let Size { width, height } = layout.body();
                let (edge, middle) = (width / 2.0, height / 2.0);
                let radius = if open { 20.0 } else { 7.0 };
                let (left, right) = (radius - edge, edge - radius);
                assert_eq!(picture.at(left, middle)[3], 255, "{case}: tepi kiri");
                assert_eq!(picture.at(right, middle)[3], 255, "{case}: tepi kanan");
                assert_eq!(picture.at(0.0, height - 2.0)[3], 255, "{case}: tepi bawah");
                // Di tepi atas layar bentuknya melebar, dan yang melayang membulat ke dalam.
                let corner = picture.at(6.0 - edge, 0.0)[3];
                assert_eq!(corner == 0, layout.floats, "{case}: {corner}");
                if !open {
                    assert!(picture.has_ink(layout.art), "{case}: sampulnya");
                }

                let (notch, place) = (&scenery.notch, &scenery.place);
                let inside = layout.at + Point::new(0.0, 10.0);
                assert!(notch.accepts_lyrics(place.on_screen(inside)), "{case}");
                // Lebih jauh dari daerah yang menerima seretan ke notch yang tertutup.
                let outside = layout.at + Point::new(edge.max(210.0) + 5.0, 10.0);
                assert!(!notch.accepts_lyrics(place.on_screen(outside)), "{case}");
                let (_, lowest) = notch.lowest().unwrap();
                assert_eq!(lowest == SCREEN.top, layout.floats, "{case}");
            }
        }
    }
}

#[test]
fn a_playing_song_shows_its_cover_and_lyrics() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let picture = scenery.picture(&Settings::default(), false, AWAY);
    let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
    let art = layout.art;
    let [blue, _, red, alpha] = picture.at(art.x + art.width / 2.0, art.y + art.height / 2.0);
    assert!(red > blue && alpha == 255, "sampulnya oranye");
    assert!(picture.has_ink(layout.lyrics), "liriknya tertulis");
}

/// Baris yang sedang tampil ikut berubah selama diedit, tanpa menunggu baris berikutnya.
#[test]
fn a_line_changes_in_the_notch_while_it_is_edited() {
    let mut scenery = Scenery::new(Some(song(false)), 96);
    let settings = Settings::default();
    let mut picture = |edited: Option<&str>| {
        {
            let mut state = scenery.state.lock().unwrap();
            let line = |text: &str| Line {
                text: text.into(),
                pinyin: None,
                meaning: None,
            };
            match edited {
                Some(text) => state.preview("song:tes", vec![(0, line(text))]),
                None => state.end_preview(),
            }
        }
        // Notch yang tertutup kosong selama lagunya dijeda.
        scenery.picture(&settings, true, AWAY).pixels
    };
    let saved = picture(None);
    assert!(picture(None) == saved, "lagunya dijeda");
    let first = picture(Some("Sedang diedit"));
    assert!(first != saved);
    assert!(picture(Some("Sedang diedit lagi")) != first);
    assert!(picture(None) == saved);
}

#[test]
fn the_closed_notch_makes_room_for_every_chosen_line() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    for closed_place in [LyricPlace::Below, LyricPlace::Inside] {
        let mut last = 0.0;
        for lines in 0..=MAX_NEXT_LINES {
            let settings = Settings {
                closed_place,
                closed_next_lines: lines,
                ..Settings::default()
            };
            let picture = scenery.picture(&settings, false, AWAY);
            let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
            let area = layout.lyrics;
            assert!(area.height > last, "{lines} baris berikutnya");
            assert!(area.y + area.height < layout.height);
            // Baris terbawahnya tertulis, bukan hanya disediakan tempatnya.
            let height = (area.height - last) / 2.0;
            let bottom = Rect::new(area.x, area.y + area.height - height, area.width, height);
            assert!(picture.has_ink(bottom), "{lines} baris berikutnya");
            last = area.height;
        }
    }
}

#[test]
fn lyrics_inside_the_closed_notch_are_between_the_cover_and_the_bars() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings {
        closed_place: LyricPlace::Inside,
        ..Settings::default()
    };
    let picture = scenery.picture(&settings, false, AWAY);
    let look = scenery.notch.scene.as_ref().unwrap().look;
    let Layout {
        art, bars, lyrics, ..
    } = look.layout;
    assert!(look.singing && matches!(look.layout.sides, Sides::Inside(_)));
    assert!(art.x + art.width < lyrics.x && lyrics.x + lyrics.width < bars.x);
    for part in [art, lyrics, bars] {
        assert!(picture.has_ink(part), "{part:?}");
    }
    assert_eq!(
        look.layout.height, look.layout.strip,
        "tidak ada yang di bawahnya"
    );
}

#[test]
fn letters_get_a_border_in_its_own_color() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let mut settings = Settings {
        outline_color: Color(255, 0, 0),
        ..Settings::default()
    };
    let mut red = |settings: &Settings, open| {
        let picture = scenery.picture(settings, open, AWAY);
        let area = scenery.notch.scene.as_ref().unwrap().look.layout.lyrics;
        let places = (0..area.height as usize).flat_map(|y| {
            (0..area.width as usize).map(move |x| (area.x + x as f64, area.y + y as f64))
        });
        places
            .filter(|&(x, y)| {
                let [blue, green, red, _] = picture.at(x, y);
                red > 200 && blue < 60 && green < 60
            })
            .count()
    };
    for open in [false, true] {
        settings.outline_width = 0.0;
        assert_eq!(red(&settings, open), 0, "terbuka: {open}");
        settings.outline_width = 10.0;
        assert!(red(&settings, open) > 300, "terbuka: {open}");
    }
}

#[test]
fn a_hidden_player_leaves_only_the_lyrics() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings {
        player: false,
        ..Settings::default()
    };
    for open in [false, true] {
        let picture = scenery.picture(&settings, open, AWAY);
        let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
        assert_eq!(layout.art_opacity, 0.0, "terbuka: {open}");
        assert!(picture.has_ink(layout.lyrics), "terbuka: {open}");
    }
    assert_eq!(scenery.notch.home.as_ref().unwrap().player, None);
}

#[test]
fn settings_can_be_previewed_without_a_song() {
    let mut scenery = Scenery::new(None, 96);
    for (preview, open) in [(Preview::Open, true), (Preview::Closed, false)] {
        scenery.notch.preview = Some(preview);
        let picture = scenery.picture(&Settings::default(), open, AWAY);
        let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
        assert!(picture.has_ink(layout.lyrics), "{preview:?}");
    }
}

#[test]
fn every_enabled_button_is_visible_and_clickable() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let mut settings = Settings::default();
    for player_style in PlayerStyle::ALL {
        settings.player_style = player_style;
        let picture = scenery.picture(&settings, true, AWAY);
        let home = scenery.notch.home.clone().unwrap();
        let enabled: Vec<_> = home
            .buttons()
            .filter(|button| button.is_enabled())
            .collect();
        assert_eq!(
            enabled.len(),
            9,
            "dua tab, lima tombol pemutar, ambil ulang, dan pengaturan"
        );
        for button in enabled {
            let Rect {
                x,
                y,
                width,
                height,
            } = button.rect;
            assert!(
                picture.has_ink(button.rect),
                "{player_style:?}: {:?}",
                button.action
            );
            let middle = Point::new(x + width / 2.0, y + height / 2.0);
            assert_eq!(scenery.notch.button_at(middle), Some(button.action));
        }
        // Yang tidak tampil di tema ini tidak bisa diklik di tengah atas layar.
        assert_eq!(scenery.notch.button_at(Point::ZERO), None);
    }
    let home = scenery.notch.home.clone().unwrap();
    // Notch yang tertutup tidak punya tombol, walaupun isinya masih memudar.
    scenery.picture(&settings, false, AWAY);
    let middle = home.header[0].rect;
    assert_eq!(
        scenery.notch.button_at(Point::new(middle.x, middle.y)),
        None
    );
}

#[test]
fn clicks_pass_through_the_notch_over_a_fullscreen_app() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let mut settings = settings::defaults();
    scenery.picture(&settings, false, AWAY);
    let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
    let lyrics = layout.lyrics;
    let places = [
        Point::new(0.0, 5.0),
        Point::new(lyrics.x + lyrics.width / 2.0, lyrics.y + 5.0),
    ];
    let notch = &mut scenery.notch;
    for mouse in places {
        assert!(clickable(notch, &settings, mouse), "tanpa layar penuh");
    }
    notch.cover = Cover::over(FILM);
    for mouse in places {
        assert!(!clickable(notch, &settings, mouse));
        assert!(!notch.hover.inside, "tidak membuka notch");
    }
    notch.unlocked = true;
    for mouse in places {
        assert!(clickable(notch, &settings, mouse), "tombolnya ditahan");
    }
    notch.unlocked = false;
    settings.lock = Lock::Never;
    for mouse in places {
        assert!(clickable(notch, &settings, mouse), "diizinkan pengguna");
    }
}

#[test]
fn a_notch_opened_by_its_shortcut_can_be_used_in_a_game() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = settings::defaults();
    scenery.picture(&settings, false, AWAY);
    let notch = &mut scenery.notch;
    notch.cover = Cover::over(GAME);
    let (inside, started) = (Point::new(0.0, 5.0), Instant::now());
    let follow = |notch: &mut Notch, mouse, seconds| {
        let now = started + Duration::from_secs(seconds);
        for _ in 0..2 {
            notch.follow_mouse(mouse, &settings, false, now);
        }
        (notch.hover.open, notch.panel.is_clickable())
    };
    notch.toggle_open(started);
    assert_eq!(follow(notch, inside, 1), (true, true));
    assert_eq!(
        follow(notch, inside, 9),
        (true, true),
        "kursornya di atasnya"
    );
    follow(notch, AWAY, 10);
    assert_eq!(follow(notch, AWAY, 11), (false, false));
    assert_eq!(follow(notch, inside, 20), (false, false), "terkunci lagi");
}

#[test]
fn a_floating_notch_makes_way_for_the_settings_window() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let middle = Settings {
        notch_x: 50.0,
        notch_y: 50.0,
        ..settings::defaults()
    };
    let handler: Handler = Box::new(|_, _, _| None);
    let window = Window::new(w!("Tes"), WS_POPUP, WS_EX_TOPMOST, handler).unwrap();
    let window = Some(window.handle);
    let (now, later) = (Instant::now(), Instant::now() + Duration::from_secs(5));
    let behind = |scenery: &mut Scenery, window, now| {
        scenery.notch.make_way(window, now);
        scenery.notch.panel.behind()
    };
    assert_eq!(behind(&mut scenery, window, now), None, "di tempat biasa");
    scenery.move_to(&middle);
    assert_eq!(behind(&mut scenery, window, now), window);
    scenery.notch.show_change(now);
    assert_eq!(behind(&mut scenery, window, now), None, "baru diatur");
    assert_eq!(behind(&mut scenery, window, later), window);
    assert_eq!(behind(&mut scenery, None, later), None, "ditutup");
}

/// Kebalikannya, notch di tempat biasanya selalu ada di depan jendela pengaturan.
#[test]
fn a_notch_at_its_usual_place_stays_in_front_of_the_settings_window() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let handler: Handler = Box::new(|_, _, _| None);
    let settings = Window::new(w!("Tes"), WS_POPUP, WS_EX_TOPMOST, handler).unwrap();
    let notch = &mut scenery.notch;
    // Jendela yang dibuat belakangan ada di depan, sama seperti jendela yang baru diklik.
    assert!(!notch.panel.is_in_front_of(settings.handle));
    notch.make_way(Some(settings.handle), Instant::now());
    assert!(notch.panel.is_in_front_of(settings.handle));
    assert!(!notch.yields);
}

#[test]
fn a_fullscreen_app_does_not_hide_a_notch_that_is_being_set_up() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings {
        fullscreen: Fullscreen::Always,
        ..settings::defaults()
    };
    let state = Arc::clone(&scenery.state);
    let notch = &mut scenery.notch;
    notch.cover = Cover::over(FILM);
    for (configuring, hidden) in [(false, true), (true, false), (false, true)] {
        notch.configuring = configuring;
        let state = state.lock().unwrap();
        notch.update(&state, &settings, Instant::now()).unwrap();
        assert_eq!(
            notch.is_hidden(),
            hidden,
            "pengaturan terbuka: {configuring}"
        );
    }
}

#[test]
fn a_notch_does_not_take_the_mouse_from_the_window_it_makes_way_for() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = settings::defaults();
    scenery.picture(&settings, false, AWAY);
    let notch = &mut scenery.notch;
    let inside = Point::new(0.0, 5.0);
    for (yields, expected) in [(true, false), (false, true)] {
        notch.yields = yields;
        assert_eq!(clickable(notch, &settings, inside), expected);
        assert_eq!(notch.hover.inside, expected);
    }
}

/// Kursor bisa sedang berada di atas notch saat permainannya dibuka.
#[test]
fn an_open_notch_closes_when_a_game_starts() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = settings::defaults();
    scenery.picture(&settings, true, AWAY);
    let notch = &mut scenery.notch;
    assert!(notch.hover.open);
    notch.cover = Cover::over(GAME);
    // Notch menutup setelah jeda sebentar, sama seperti saat kursornya pergi.
    let later = Instant::now() + Duration::from_secs(1);
    notch.follow_mouse(Point::new(0.0, 5.0), &settings, false, later);
    assert!(!notch.panel.is_clickable());
    assert!(!notch.hover.open);
}

/// Jendela pengaturan selalu di atas, jadi yang sedang diatur juga terlihat selama main game.
#[test]
fn the_settings_window_opens_the_notch_over_a_game() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = settings::defaults();
    scenery.picture(&settings, false, AWAY);
    let notch = &mut scenery.notch;
    notch.cover = Cover::over(GAME);
    notch.preview = Some(Preview::Open);
    for _ in 0..3 {
        notch.follow_mouse(AWAY, &settings, false, Instant::now());
    }
    assert!(notch.hover.open);
}

#[test]
fn lyrics_can_be_dragged_out_of_the_notch() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    for open in [true, false] {
        let mut settings = Settings::default();
        scenery.picture(&settings, open, AWAY);
        let notch = &scenery.notch;
        let area = notch.scene.as_ref().unwrap().look.layout.lyrics;
        let middle = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
        assert!(notch.has_draggable_lyrics_at(middle), "terbuka: {open}");
        assert!(!notch.has_draggable_lyrics_at(AWAY));
        assert!(notch.accepts_lyrics(scenery.place.on_screen(Point::new(0.0, 10.0))));
        assert!(!notch.accepts_lyrics(scenery.place.on_screen(AWAY)));

        settings.overlay = true;
        scenery.picture(&settings, open, AWAY);
        let notch = &scenery.notch;
        assert!(!notch.has_draggable_lyrics_at(middle), "sudah melayang");
        let area = notch.scene.as_ref().unwrap().look.layout.lyrics;
        assert_eq!(area.height, 0.0, "tempatnya ikut hilang");
    }
}

#[test]
fn an_idle_notch_can_show_a_face() {
    let mut scenery = Scenery::new(None, 96);
    for face in [false, true] {
        let settings = Settings {
            face,
            ..Settings::default()
        };
        let picture = scenery.picture(&settings, false, AWAY);
        let look = scenery.notch.scene.as_ref().unwrap().look;
        assert_eq!(look.layout.sides == Sides::Face, face);
        assert_eq!(picture.has_ink(look.layout.bars), face);
    }
}

#[test]
fn a_title_is_shown_for_a_while_below_or_beside_the_notch() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    for peek_style in [PeekStyle::Below, PeekStyle::Beside] {
        let settings = Settings {
            peek_style,
            closed_lyrics: false,
            ..Settings::default()
        };
        scenery.notch.show_title(Instant::now());
        let picture = scenery.picture(&settings, false, AWAY);
        let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
        let areas = match title_place(layout, scenery.place.closed).unwrap() {
            TitlePlace::Below { icon, line } => [icon, line],
            TitlePlace::Beside { title, artist } => [title, artist],
        };
        for area in areas {
            assert!(picture.has_ink(area), "{peek_style:?}");
        }
        scenery.notch.peek.stop();
        scenery.picture(&settings, false, AWAY);
        let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
        assert_eq!(title_place(layout, scenery.place.closed), None);
    }
}

#[test]
fn the_volume_slider_opens_beside_its_button() {
    let loud = Playback {
        volume: Some(40),
        ..song(true)
    };
    let mut scenery = Scenery::new(Some(loud), 96);
    let mut settings = Settings::default();
    settings.controls[4] = Control::Volume;
    let volume = |scenery: &Scenery| scenery.notch.slider(|slider, _| slider == Slider::Volume);
    scenery.picture(&settings, true, AWAY);
    assert_eq!(volume(&scenery), None);
    scenery.notch.volume_open = true;
    let picture = scenery.picture(&settings, true, AWAY);
    let (_, area, max) = volume(&scenery).unwrap();
    assert_eq!(max, 100);
    assert!(picture.has_ink(area));
    let home = scenery.notch.home.as_ref().unwrap();
    let covered = home.buttons().find(|button| {
        let Rect { x, width, .. } = button.rect;
        button.rect.y < area.y + area.height
            && area.y < button.rect.y + button.rect.height
            && x < area.x + area.width
            && area.x < x + width
    });
    assert_eq!(covered.map(|button| button.action), None);
}

const CHARGING: Battery = Battery {
    level: 70,
    charging: true,
    plugged_in: true,
    low_power: false,
    minutes_to_full: None,
};

#[test]
fn the_battery_is_shown_and_can_be_clicked_in_the_open_notch() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings::default();
    scenery.notch.battery = battery::Watch::new(None);
    scenery.picture(&settings, true, AWAY);
    let alone = scenery.notch.home.as_ref().unwrap();
    assert_eq!(alone.battery, None);
    let edge = alone.header.last().unwrap().rect;

    scenery.notch.battery = battery::Watch::new(Some(CHARGING));
    let picture = scenery.picture(&settings, true, AWAY);
    let home = scenery.notch.home.as_ref().unwrap();
    let (area, _) = home.battery.unwrap();
    assert!(picture.has_ink(area));
    let middle = Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
    assert_eq!(scenery.notch.button_at(middle), Some(Action::Battery));
    let gear = home.header.last().unwrap().rect;
    assert!(gear.x < edge.x, "tombol pengaturan bergeser memberi tempat");
    // Rinciannya terbuka tepat di bawahnya, atau di atasnya.
    scenery.notch.place = Some(scenery.place.clone());
    let (x, above) = scenery.place.on_screen(Point::new(middle.x, area.y));
    let (_, below) = scenery
        .place
        .on_screen(Point::new(middle.x, area.y + area.height));
    let place = popup::Place::Beside {
        middle: x,
        above,
        below,
    };
    assert_eq!(scenery.notch.beside_battery(), Some(place));
}

/// Menjalankan cermin dengan kamera palsu, sampai kameranya menjawab.
fn open_mirror(
    scenery: &mut Scenery,
    settings: &Settings,
    answer: std::result::Result<[u8; 4], Failure>,
) {
    let side = 480;
    // Kiri gelap, supaya arahnya terlihat.
    let shade = |index: u32, value: u8| (u32::from(value) * (index % side) / side) as u8;
    let pixels = |[blue, green, red, alpha]: [u8; 4]| {
        (0..side * side)
            .flat_map(|i| [shade(i, blue), shade(i, green), shade(i, red), alpha])
            .collect()
    };
    let answer = answer.map(|color| mirror::Frame {
        pixels: pixels(color),
        side,
    });
    *mirror::pretend::PRETEND.lock().unwrap() = Some(answer);
    scenery.notch.toggle_mirror();
    let deadline = Instant::now() + Duration::from_secs(10);
    while scenery.notch.mirror.camera().is_none() && !scenery.notch.mirror.is_denied() {
        assert!(Instant::now() < deadline, "kameranya tidak menjawab");
        thread::sleep(Duration::from_millis(1));
        scenery.picture(settings, true, AWAY);
    }
    scenery.notch.reflect();
}

#[test]
fn the_mirror_opens_beside_the_player() {
    let settings = Settings {
        mirror: true,
        ..Settings::default()
    };
    let mut scenery = Scenery::new(Some(song(true)), 96);
    scenery.picture(&settings, true, AWAY);
    let home = scenery.notch.home.as_ref().unwrap();
    assert_eq!(home.mirror, None, "baru ada tombolnya");
    let button = home.header.iter().find(|b| b.action == Action::Mirror);
    let rect = button.expect("tombol cermin").rect;
    let middle = |rect: Rect| Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    assert_eq!(scenery.notch.button_at(middle(rect)), Some(Action::Mirror));

    open_mirror(&mut scenery, &settings, Ok([40, 200, 40, 255]));
    let picture = scenery.picture(&settings, true, AWAY);
    let home = scenery.notch.home.as_ref().unwrap();
    let area = home.mirror.expect("cerminnya tampil").area;
    let center = middle(area);
    let [blue, green, _, _] = picture.at(center.x, center.y);
    assert!(green > 80 && green > 2 * blue, "gambar dari kamera");
    assert_eq!(scenery.notch.button_at(center), Some(Action::TapMirror));
    let crossing = home.buttons().find(|button| {
        let Rect {
            x,
            y,
            width,
            height,
        } = button.rect;
        x + width > area.x && y + height > area.y
    });
    assert_eq!(crossing.map(|button| button.action), None);

    // Diklik: kameranya mati, dan kotaknya berisi keterangan.
    assert!(!scenery.notch.tap_mirror());
    let picture = scenery.picture(&settings, true, AWAY);
    assert!(scenery.notch.reflection.is_none());
    assert!(picture.has_ink(area));
    scenery.notch.toggle_mirror();
    scenery.picture(&settings, true, AWAY);
    assert_eq!(scenery.notch.home.as_ref().unwrap().mirror, None);

    open_mirror(&mut scenery, &settings, Err(Failure::Denied));
    assert!(scenery.notch.tap_mirror(), "izinnya harus diubah dulu");
    *mirror::pretend::PRETEND.lock().unwrap() = None;
}

#[test]
fn power_news_replaces_the_sides_of_the_closed_notch() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings::default();
    let picture = battery::Picture {
        battery: CHARGING,
        percentage: true,
        icons: true,
    };
    let text = settings.language.strings().charging;
    scenery.notch.notice.show(text, picture, Instant::now());
    let picture = scenery.picture(&settings, false, AWAY);
    let layout = scenery.notch.scene.as_ref().unwrap().look.layout;
    assert_eq!(layout.sides, Sides::Notice);
    for side in notice_sides(scenery.place.closed) {
        assert!(picture.has_ink(side));
    }
}

#[test]
fn the_level_can_be_dragged_wherever_it_is_shown() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    for (hud_style, open) in [
        (PeekStyle::Below, false),
        (PeekStyle::Beside, false),
        (PeekStyle::Below, true),
    ] {
        let settings = Settings {
            hud_style,
            hud_gradient: true,
            hud_glow: true,
            hud_percentage: true,
            ..Settings::default()
        };
        scenery.notch.show_level(Kind::Volume, 0.6, Instant::now());
        let picture = scenery.picture(&settings, open, AWAY);
        let level = |notch: &Notch| notch.slider(|slider, _| slider == Slider::Level);
        let (_, area, max) = level(&scenery.notch).expect("slidernya tampil");
        assert_eq!(max, 100);
        assert!(picture.has_ink(area), "{hud_style:?}, terbuka: {open}");
        let action = scenery.notch.live(Slider::Level, 30);
        assert_eq!(action, Some(Action::Level(Kind::Volume, 30)));
        if open {
            let home = scenery.notch.home.as_ref().unwrap();
            assert!(home.header.is_empty(), "HUD menggantikan tombolnya");
        }
        scenery.notch.hud = Hud::new(Instant::now());
        scenery.picture(&settings, open, AWAY);
        assert_eq!(level(&scenery.notch), None);
    }
}

#[test]
fn turning_the_wheel_opens_and_closes_the_notch() {
    let settings = Settings {
        gestures: true,
        close_gesture: true,
        ..Settings::default()
    };
    let mut scenery = Scenery::new(None, 96);
    for (notches, open) in [(-1.0, false), (1.0, true)] {
        scenery.picture(&settings, open, AWAY);
        let notch = &mut scenery.notch;
        let mut turned = None;
        for _ in 0..10 {
            let now = Instant::now();
            notch.scroll(notches, now);
            turned = turned.or(notch.follow_swipe(&settings, false, now));
        }
        assert_eq!(turned, Some(!open));
    }
}

/// Cek manual: melihat hasil gambarnya.
/// `cargo test -p notch-tail-windows save_pictures -- --ignored --nocapture`
#[test]
#[ignore = "hanya menyimpan gambar untuk dilihat"]
fn save_pictures() {
    let folder = folder();
    let below = Settings::default();
    let mut beside = below.clone();
    beside.closed_place = LyricPlace::Beside;
    let save = |scenery: &mut Scenery, name: &str, settings: &Settings, open, mouse| {
        let picture = scenery.picture(settings, open, mouse);
        picture.save(&folder.join(format!("{name}.bmp")));
    };
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut playing = Scenery::new(Some(song(true)), dpi);
        save(
            &mut playing,
            &format!("lagu-tertutup-{scale}"),
            &below,
            false,
            AWAY,
        );
        save(
            &mut playing,
            &format!("lagu-samping-{scale}"),
            &beside,
            false,
            AWAY,
        );
        save(
            &mut playing,
            &format!("lagu-terbuka-{scale}"),
            &below,
            true,
            AWAY,
        );
    }
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut playing = Scenery::new(Some(song(true)), dpi);
        for (roll, direction) in [(Roll::Up, "naik"), (Roll::Left, "kiri")] {
            let mut settings = below.clone();
            settings.roll = roll;
            settings.closed_next_lines = 2;
            settings.next_lines = 3;
            for (open, place) in [(false, "tertutup"), (true, "terbuka")] {
                let name = format!("baris-{direction}-{place}-{scale}");
                save(&mut playing, &name, &settings, open, AWAY);
            }
        }
        for weight in Weight::ALL {
            let settings = Settings {
                weight,
                ..below.clone()
            };
            let name = format!("tebal-{weight:?}-{scale}");
            save(&mut playing, &name, &settings, false, AWAY);
        }
    }
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut playing = Scenery::new(Some(song(true)), dpi);
        for (cover_size, player_height, player_width) in [
            (66.0, 76.0, 578.0),
            (32.0, 54.0, 578.0),
            (32.0, 54.0, 430.0),
            (40.0, 90.0, 500.0),
            (128.0, 54.0, 578.0),
            (128.0, 76.0, 430.0),
            (81.0, 112.0, 560.0),
            (128.0, 138.0, 578.0),
        ] {
            let settings = Settings {
                cover_size,
                player_height,
                player_width,
                ..below.clone()
            };
            let name = format!("ukuran-{cover_size:03}-{player_height:03}x{player_width}-{scale}");
            save(&mut playing, &name, &settings, true, AWAY);
        }
    }
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut playing = Scenery::new(Some(song(true)), dpi);
        let mut settings = below.clone();
        for player_style in PlayerStyle::ALL {
            settings.player_style = player_style;
            for next_lines in [1, 3] {
                settings.next_lines = next_lines;
                let name = format!("pemutar-{player_style:?}-{next_lines}-{scale}");
                save(&mut playing, &name, &settings, true, AWAY);
            }
        }
        settings.closed_place = LyricPlace::Inside;
        for (closed_font_size, lines) in [(13.0, 0), (13.0, 1), (23.0, 1), (23.0, 3)] {
            settings.closed_font_size = closed_font_size;
            settings.closed_next_lines = lines;
            let name = format!("lagu-dalam-{closed_font_size}-{lines}-{scale}");
            save(&mut playing, &name, &settings, false, AWAY);
        }
        settings.player = false;
        save(
            &mut playing,
            &format!("pemutar-tersembunyi-{scale}"),
            &settings,
            true,
            AWAY,
        );
        let name = format!("lagu-dalam-tanpa-pemutar-{scale}");
        save(&mut playing, &name, &settings, false, AWAY);
    }
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut playing = Scenery::new(Some(song(true)), dpi);
        for (outline_width, outline_color) in [
            (5.0, below.outline_color),
            (10.0, below.outline_color),
            (15.0, Color(200, 30, 90)),
        ] {
            let mut settings = Settings {
                outline_width,
                outline_color,
                ..below.clone()
            };
            let name = format!("garis-tepi-{outline_width:02}-{scale}");
            save(&mut playing, &name, &settings, false, AWAY);
            settings.backdrop = Backdrop::Objects;
            settings.backdrop_opacity = 15.0;
            settings.next_lines = 2;
            let name = format!("garis-tepi-{outline_width:02}-objek-{scale}");
            save(&mut playing, &name, &settings, true, AWAY);
        }
    }
    let mut paused = Scenery::new(Some(song(false)), 96);
    save(&mut paused, "jeda-terbuka", &below, true, AWAY);
    let button = paused.notch.home.as_ref().unwrap().header[0].rect;
    let over = Point::new(button.x + 5.0, button.y + 5.0);
    save(&mut paused, "jeda-kursor-di-tombol", &below, true, over);
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut settings = below.clone();
        settings.controls = [
            Control::Shuffle,
            Control::Previous,
            Control::PlayPause,
            Control::Next,
            Control::Volume,
        ];
        let loud = Playback {
            volume: Some(40),
            app: "Microsoft.Windows.Explorer".into(),
            ..song(true)
        };
        let mut scenery = Scenery::new(Some(loud), dpi);
        save(
            &mut scenery,
            &format!("volume-tertutup-{scale}"),
            &settings,
            true,
            AWAY,
        );
        scenery.notch.volume_open = true;
        // Ikon aplikasinya dibaca di thread lain.
        thread::sleep(Duration::from_millis(500));
        save(
            &mut scenery,
            &format!("volume-terbuka-{scale}"),
            &settings,
            true,
            AWAY,
        );
        settings.closed_lyrics = false;
        for peek_style in [PeekStyle::Below, PeekStyle::Beside] {
            settings.peek_style = peek_style;
            scenery.notch.show_title(Instant::now());
            let name = format!("judul-{peek_style:?}-{scale}");
            save(&mut scenery, &name, &settings, false, AWAY);
        }
        let mut idle = Scenery::new(None, dpi);
        settings.face = true;
        save(&mut idle, &format!("wajah-{scale}"), &settings, false, AWAY);
    }
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut scenery = Scenery::new(Some(song(true)), dpi);
        let mut settings = below.clone();
        settings.hud_percentage = true;
        for (name, battery) in [
            ("isi", CHARGING),
            (
                "colok",
                Battery {
                    level: 100,
                    charging: false,
                    ..CHARGING
                },
            ),
            (
                "lemah",
                Battery {
                    level: 12,
                    charging: false,
                    plugged_in: false,
                    ..CHARGING
                },
            ),
        ] {
            scenery.notch.battery = battery::Watch::new(Some(battery));
            let name = format!("baterai-{name}-{scale}");
            save(&mut scenery, &name, &settings, true, AWAY);
        }
        let picture = battery::Picture {
            battery: CHARGING,
            percentage: true,
            icons: true,
        };
        let text = settings.language.strings().charging;
        scenery.notch.notice.show(text, picture, Instant::now());
        save(
            &mut scenery,
            &format!("kabar-{scale}"),
            &settings,
            false,
            AWAY,
        );
        scenery.notch.notice = Notice::new(Instant::now());
        for (hud_style, fancy, open) in [
            (PeekStyle::Below, false, false),
            (PeekStyle::Beside, true, false),
            (PeekStyle::Below, true, true),
        ] {
            settings.hud_style = hud_style;
            (
                settings.hud_gradient,
                settings.hud_glow,
                settings.hud_accent,
            ) = (fancy, fancy, fancy);
            let notch = &mut scenery.notch;
            notch.show_level(Kind::Volume, 0.6, Instant::now());
            let name = format!("hud-{hud_style:?}-{open}-{scale}");
            save(&mut scenery, &name, &settings, open, AWAY);
        }
    }
    save_themes(&folder);
    let mut silent = Scenery::new(None, 96);
    save(&mut silent, "kosong-tertutup", &below, false, AWAY);
    save(&mut silent, "kosong-terbuka", &below, true, AWAY);
}

/// Setiap tema latar di atas gambar yang ramai dan terang, seperti di dalam game.
fn save_themes(folder: &Path) {
    let game = |x: usize, y: usize| {
        let light = (x / 24 + y / 24) % 2 == 0;
        let shade = (x % 200) as u8 / 4;
        if light {
            [120 + shade, 205, 235]
        } else {
            [60, 130 + shade, 90]
        }
    };
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        for theme in Backdrop::ALL {
            let mut scenery = Scenery::new(Some(song(true)), dpi);
            let mut save = |name: &str, settings: &Settings, open| {
                let name = format!("tema-{theme:?}-{name}-{scale}.bmp");
                let picture = scenery.picture(settings, open, AWAY);
                picture.save_over(&folder.join(name), game);
            };
            let mut settings = Settings {
                backdrop: theme,
                ..Settings::default()
            };
            save("lirik", &settings, false);
            save("terbuka", &settings, true);
            settings.closed_lyrics = false;
            save("tertutup", &settings, false);
            settings.closed_lyrics = true;
            settings.closed_place = LyricPlace::Beside;
            save("samping", &settings, false);
            settings.closed_place = LyricPlace::Inside;
            save("dalam", &settings, false);
            for player_style in [PlayerStyle::Buttons, PlayerStyle::Around] {
                settings.player_style = player_style;
                save(&format!("pemutar-{player_style:?}"), &settings, true);
            }
            settings.player = false;
            save("tanpa-pemutar", &settings, true);
            save("lirik-saja", &settings, false);
            settings.player = true;
            settings.closed_lyrics = false;
            for hud_style in PeekStyle::ALL {
                settings.hud_style = hud_style;
                let notch = &mut scenery.notch;
                notch.show_level(Kind::Volume, 0.6, Instant::now());
                let picture = scenery.picture(&settings, false, AWAY);
                let name = format!("tema-{theme:?}-hud-{hud_style:?}-{scale}.bmp");
                picture.save_over(&folder.join(name), game);
            }
            scenery.notch.tab = Tab::Shelf;
            let picture = scenery.picture(&settings, true, AWAY);
            let name = format!("tema-{theme:?}-rak-{scale}.bmp");
            picture.save_over(&folder.join(name), game);
        }
    }
}

/// Rak berisi file gambar, file teks, folder, tautan, dan teks.
fn fill_shelf(scenery: &Scenery, dir: &Path) -> Rc<Shelf> {
    let photo = dir.join("Foto liburan di pantai Parangtritis 2026.bmp");
    fs::write(&photo, cover()).unwrap();
    let note = dir.join("今天的天气.txt");
    fs::write(&note, "isi").unwrap();
    let folder = dir.join("Folder");
    fs::create_dir(&folder).unwrap();
    let shelf = Rc::clone(scenery.notch.shelf.shared());
    let files = [photo, note, folder].map(shelf::data::file);
    let mut store = shelf.store.borrow_mut();
    store.add(files);
    store.add([
        Item::Link {
            url: "https://example.com/halaman".into(),
        },
        Item::Text {
            text: "Catatan singkat".into(),
        },
    ]);
    drop(store);
    shelf
}

/// Menunggu gambar isi semua filenya.
fn wait_for_pictures(scenery: &mut Scenery, settings: &Settings) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while scenery.notch.shelf.is_loading() || scenery.notch.home.is_none() {
        assert!(Instant::now() < deadline, "gambarnya tidak pernah jadi");
        scenery.picture(settings, true, AWAY);
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_shelf_shows_what_was_dropped() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let settings = Settings::default();
    scenery.notch.tab = Tab::Shelf;
    let picture = scenery.picture(&settings, true, AWAY);
    let [tile, panel] = geometry::shelf(scenery.place.notch);
    assert!(picture.has_ink(tile), "kotak berbagi");
    let middle = |area: Rect| Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0);
    assert_eq!(
        scenery.notch.button_at(middle(tile)),
        Some(Action::ShareFiles)
    );
    assert!(
        scenery
            .notch
            .shelf
            .at(middle(panel), Instant::now())
            .is_none()
    );

    let dir = tempfile::tempdir().unwrap();
    let shelf = fill_shelf(&scenery, dir.path());
    wait_for_pictures(&mut scenery, &settings);
    let picture = scenery.picture(&settings, true, AWAY);
    let now = Instant::now() + Duration::from_secs(3);
    let first = Point::new(panel.x + 60.0, panel.y + 50.0);
    let id = scenery.notch.shelf.at(first, now).expect("fotonya");
    let [blue, _, red, _] = picture.at(first.x, first.y);
    assert!(red > blue, "gambar isinya");

    // Terpilih, lalu dibawa bersama item lain.
    assert!(!scenery.notch.shelf.press(id, first, false, now));
    assert!(!scenery.notch.shelf.drag(Point::new(first.x + 2.0, first.y)));
    assert!(scenery.notch.shelf.drag(Point::new(first.x + 9.0, first.y)));
    assert!(!scenery.notch.shelf.drag(first), "hanya sekali");
    let ids: Vec<_> = shelf
        .store
        .borrow()
        .items()
        .iter()
        .map(|(id, _)| *id)
        .collect();
    for id in &ids[1..] {
        scenery.notch.shelf.press(*id, first, true, now);
    }
    assert_eq!(scenery.notch.selected_items().len(), 5);
    let stamp = scenery.notch.stamp().unwrap();
    assert_eq!(stamp.pixels.len(), stamp.width * stamp.width);
    assert!(stamp.pixels.iter().any(|pixel| pixel[3] == 255));
    assert_eq!(stamp.pixels[stamp.width - 1], [0; 4], "sudutnya kosong");

    // Lima item tidak muat, jadi roda mouse menggesernya.
    assert!(scenery.notch.shelf.scroll(first, 1.0, true, now));
    assert_eq!(scenery.notch.shelf.at(first, now), Some(ids[1]));
    assert!(!scenery.notch.shelf.scroll(middle(tile), 1.0, true, now));
}

#[test]
fn a_second_click_opens_the_item() {
    let mut scenery = Scenery::new(None, 96);
    let shelf = Rc::clone(scenery.notch.shelf.shared());
    let link = |url: &str| Item::Link { url: url.into() };
    shelf
        .store
        .borrow_mut()
        .add([link("https://a.id"), link("https://b.id")]);
    let view = &mut scenery.notch.shelf;
    let (now, at) = (Instant::now(), Point::ZERO);
    let later = now + Duration::from_millis(50);
    assert!(!view.press(0, at, false, now));
    assert!(view.press(0, at, false, later));
    assert!(
        !view.press(0, at, false, later),
        "klik ketiga bukan klik ganda"
    );
    assert!(!view.press(1, at, false, later), "item lain");
    assert!(!view.press(1, at, false, later + Duration::from_secs(10)));
}

#[test]
fn tabs_appear_only_when_they_are_useful() {
    let mut scenery = Scenery::new(Some(song(true)), 96);
    let quiet = Settings {
        always_tabs: false,
        ..Settings::default()
    };
    let off = Settings {
        shelf: false,
        ..Settings::default()
    };
    for (settings, count) in [(&Settings::default(), 2), (&quiet, 0), (&off, 0)] {
        scenery.picture(settings, true, AWAY);
        assert_eq!(scenery.notch.home.as_ref().unwrap().tabs.len(), count);
    }
    let shelf = Rc::clone(scenery.notch.shelf.shared());
    shelf
        .store
        .borrow_mut()
        .add([Item::Text { text: "isi".into() }]);
    scenery.picture(&quiet, true, AWAY);
    assert_eq!(scenery.notch.home.as_ref().unwrap().tabs.len(), 2);
}

/// Cek manual: rak kosong, berisi, dan selagi ada yang dibawa ke sana.
/// `cargo test -p notch-tail-windows save_shelf -- --ignored --nocapture`
#[test]
#[ignore = "hanya menyimpan gambar untuk dilihat"]
fn save_shelf() {
    let folder = folder();
    let settings = Settings::default();
    for (dpi, scale) in [(96, "100"), (144, "150")] {
        let mut scenery = Scenery::new(Some(song(true)), dpi);
        let save = |scenery: &mut Scenery, name: &str| {
            let picture = scenery.picture(&settings, true, AWAY);
            picture.save(&folder.join(format!("rak-{name}-{scale}.bmp")));
        };
        scenery.notch.tab = Tab::Shelf;
        save(&mut scenery, "kosong");
        let dir = tempfile::tempdir().unwrap();
        fill_shelf(&scenery, dir.path());
        wait_for_pictures(&mut scenery, &settings);
        save(&mut scenery, "berisi");
        for id in [0, 1, 3] {
            scenery.notch.shelf.selection.select(id, true);
        }
        save(&mut scenery, "terpilih");
        let stamp = scenery.notch.stamp().unwrap();
        let stamp = Picture {
            pixels: stamp.pixels,
            width: stamp.width,
            scale: scenery.place.pixels,
            origin: (0.0, 0.0),
        };
        stamp.save(&folder.join(format!("rak-dibawa-{scale}.bmp")));
        scenery.notch.tab = Tab::Player;
        save(&mut scenery, "tab-pemutar");
    }
}

/// Cek manual: notch di beberapa tempat di satu layar, di atas taskbar yang lebih gelap.
/// `cargo test -p notch-tail-windows save_spots -- --ignored --nocapture`
#[test]
#[ignore = "hanya menyimpan gambar untuk dilihat"]
fn save_spots() {
    let folder = folder();
    let size = (SCREEN.right as usize, SCREEN.bottom as usize);
    let corners = [(0.0, 0.0), (100.0, 0.0), (0.0, 100.0), (100.0, 100.0)];
    let middles = [(50.0, 0.0), (50.0, 50.0), (50.0, 100.0), (20.0, 50.0)];
    let mut scenery = Scenery::new(Some(song(true)), 96);
    for (name, spots, open, backdrop) in [
        ("tertutup-pojok", corners, false, Backdrop::Black),
        ("tertutup-tengah", middles, false, Backdrop::Black),
        ("tertutup-objek", middles, false, Backdrop::Objects),
        ("terbuka-pojok", corners, true, Backdrop::Black),
        ("terbuka-objek", corners, true, Backdrop::Objects),
    ] {
        let mut screen = vec![[210, 190, 170, 255]; size.0 * size.1];
        screen[WORK.bottom as usize * size.0..].fill([120, 110, 100, 255]);
        for (notch_x, notch_y) in spots {
            let settings = Settings {
                notch_x,
                notch_y,
                backdrop,
                ..settings::defaults()
            };
            scenery.move_to(&settings);
            let picture = scenery.picture(&settings, open, AWAY);
            let RECT { left, top, .. } = scenery.place.window;
            let start = top as usize * size.0 + left as usize;
            for (row, line) in picture.pixels.chunks(picture.width).enumerate() {
                let behind = &mut screen[start + row * size.0..][..picture.width];
                for (pixel, own) in behind.iter_mut().zip(line) {
                    let rest = u32::from(255 - own[3]);
                    *pixel = [0, 1, 2, 3].map(|index| {
                        let seen = u32::from(pixel[index]) * rest / 255;
                        (u32::from(own[index]) + seen).min(255) as u8
                    });
                }
            }
        }
        fs::write(
            folder.join(format!("letak-{name}.bmp")),
            bmp(&screen, size.0),
        )
        .unwrap();
    }
}

/// Cek manual: cermin dengan kamera palsu.
/// `cargo test -p notch-tail-windows save_mirror -- --ignored --nocapture`
#[test]
#[ignore = "hanya menyimpan gambar untuk dilihat"]
fn save_mirror() {
    let folder = folder();
    let color = [210, 170, 90, 255];
    for (name, song, round_mirror, answer) in [
        ("kamera", Some(song(true)), false, Ok(color)),
        ("bundar", Some(song(true)), true, Ok(color)),
        ("tanpa-lagu", None, false, Ok(color)),
        ("ditolak", Some(song(true)), false, Err(Failure::Denied)),
        ("mati", Some(song(true)), true, Ok(color)),
    ] {
        let settings = Settings {
            mirror: true,
            round_mirror,
            ..Settings::default()
        };
        let mut scenery = Scenery::new(song, 144);
        open_mirror(&mut scenery, &settings, answer);
        if name == "mati" {
            scenery.notch.tap_mirror();
        }
        let picture = scenery.picture(&settings, true, AWAY);
        picture.save(&folder.join(format!("cermin-{name}.bmp")));
    }
    *mirror::pretend::PRETEND.lock().unwrap() = None;
}

/// Cek manual: lagu yang sedang diputar, dari pemutar sampai gambarnya.
/// `cargo test -p notch-tail-windows save_current_song -- --ignored --nocapture`
#[test]
#[ignore = "tergantung lagu yang sedang diputar dan internet"]
fn save_current_song() {
    let folder = folder();
    let platform = Arc::new(music::Windows);
    let mut scenery = Scenery::of(platform, settings::folders().cache, true, 96);
    let text = Settings::default().language.strings();
    println!("{:?}", scenery.state.lock().unwrap().status(text));
    for (name, open) in [("sekarang-tertutup", false), ("sekarang-terbuka", true)] {
        let picture = scenery.picture(&Settings::default(), open, AWAY);
        picture.save(&folder.join(format!("{name}.bmp")));
    }
}
