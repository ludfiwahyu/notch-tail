//! Memakai dan menggambar jendela pengaturan tanpa menampilkannya di layar.

use std::fs;
use std::time::Duration;

use super::*;
use crate::components::frame::{EXTRA, STYLE};
use crate::notch::pictures::{bmp, folder};
use crate::settings::page::Section;
use crate::settings::{Color, Language, MAX_NEXT_LINES, PLATFORM, Source, YoutubeTab, defaults};
use crate::utils::drawing::Writer;
use crate::utils::surface::{Extent, Surface};
use crate::utils::theme::Theme;
use crate::utils::window::Window;
use notch_tail_core::notch::geometry::Point;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::IDC_SIZENWSE;
use windows::core::{init_mta, w};

const DARK: Theme = Theme {
    dark: true,
    accent: Color(0, 120, 212),
};

/// Jendela yang pengaturannya langsung mengikuti permintaannya, seperti di `app`.
struct Desk {
    view: View,
    size: Size,
    settings: Settings,
    now: Instant,
}

impl Desk {
    fn new(theme: Theme, size: Size, settings: Settings) -> Self {
        let now = Instant::now();
        let mut view = View::new(theme, size, now).unwrap();
        let facts = Facts {
            displays: vec![("1".into(), "Layar 1 (1920 × 1080)".into())],
            login: true,
            families: Writer::new().unwrap().families().unwrap().into(),
            ..Facts::new(&PLATFORM)
        };
        view.know(facts);
        view.refresh(&settings, None, now).unwrap();
        Self {
            view,
            size,
            settings,
            now,
        }
    }

    /// Tab YouTube yang sedang terbuka, dengan ID yang sama dengan judulnya.
    fn open_tabs(&mut self, titles: &[&str]) {
        let facts = Facts {
            tabs: titles
                .iter()
                .map(|title| Tab::new(*title, *title))
                .collect(),
            ..Facts::new(&PLATFORM)
        };
        let refreshed = self.view.refresh(&self.settings, Some(facts), self.now);
        refreshed.unwrap();
    }

    fn grant(&mut self, request: Option<Request>) -> bool {
        match request {
            Some(Request::Change(change)) => {
                change(&mut self.settings);
                self.view.refresh(&self.settings, None, self.now).unwrap();
                true
            }
            Some(_) => true,
            None => false,
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        let request = self.view.key(key, false, self.now).unwrap();
        self.now += Duration::from_secs(1);
        self.grant(request)
    }

    fn press(&mut self, point: Point) -> bool {
        let request = self.view.press(point, self.now).unwrap();
        self.grant(request)
    }

    fn release(&mut self, point: Point) -> bool {
        let request = self.view.release(point, self.now);
        self.now += Duration::from_secs(1);
        self.grant(request)
    }

    fn click(&mut self, point: Point) -> bool {
        self.press(point);
        self.release(point)
    }

    fn show(&mut self, section: Section) {
        let row = self.view.section_row(section, self.now);
        self.click(row);
        self.view.left();
        assert_eq!(self.view.section(), section);
    }

    /// Tengah kontrol di baris berjudul `title`, yang pertama bila ada beberapa.
    fn control(&self, title: &str) -> Point {
        self.view.control(title, self.now).expect("barisnya ada")
    }

    fn save(&self, name: &str, pixels: f64) {
        let window = Window::new(w!("x"), STYLE, EXTRA, Box::new(|_, _, _| None)).unwrap();
        let extent = Extent {
            width: (self.size.width * pixels) as u32,
            height: (self.size.height * pixels) as u32,
            origin: (0, 0),
            pixels,
        };
        let surface = Surface::new(window.handle, &extent).unwrap();
        let icon = app_icon(256).ok().map(|icon| {
            let canvas = &surface.canvas;
            canvas
                .bitmap(&icon.pixels, icon.width, icon.height)
                .unwrap()
        });
        let drawn = surface.picture(|canvas| self.view.draw(canvas, icon.as_ref(), self.now));
        let (pixels, width) = drawn.unwrap();
        fs::write(folder().join(format!("{name}.bmp")), bmp(&pixels, width)).unwrap();
    }
}

#[test]
fn the_window_is_always_on_top() {
    let preferences = Preferences::new(Box::new(|_, _, _| None)).unwrap();
    // SAFETY: fungsinya hanya membaca gaya jendelanya.
    let style = unsafe { GetWindowLongPtrW(preferences.handle(), GWL_EXSTYLE) };
    assert_ne!(style & WS_EX_TOPMOST.0 as isize, 0);
}

#[test]
fn rows_never_run_into_their_controls() {
    for language in Language::ALL {
        for size in [SMALLEST, WINDOW] {
            let settings = Settings {
                accent: Some(Color(1, 2, 3)),
                language,
                ..defaults()
            };
            let mut desk = Desk::new(DARK, size, settings);
            for section in PLATFORM.sections() {
                desk.show(section);
                desk.view.check_layout();
            }
        }
    }
}

/// Jendela yang pendek tidak memuat semua bagian sekaligus.
#[test]
fn every_section_can_be_reached_in_a_short_window() {
    let mut desk = Desk::new(DARK, SMALLEST, defaults());
    for section in PLATFORM.sections() {
        assert_eq!(desk.view.section(), section);
        desk.view.check_section(desk.now);
        desk.key(VK_DOWN);
    }
    // Dengan mouse, sidebarnya digulir dulu.
    let over_sidebar = Point::new(40.0, 200.0);
    desk.view.moved(over_sidebar, desk.now);
    desk.view.wheel(-1_000.0, desk.now);
    desk.now += Duration::from_secs(1);
    desk.click(Point::new(40.0, 50.0));
    assert_eq!(desk.view.section(), Section::General);
    desk.view.wheel(1_000.0, desk.now);
    desk.now += Duration::from_secs(1);
    desk.click(Point::new(40.0, SMALLEST.height - 20.0));
    assert_eq!(desk.view.section(), Section::About);

    // Jendela yang memuat semuanya tidak menggulir sidebarnya.
    let mut desk = Desk::new(DARK, WINDOW, defaults());
    desk.show(Section::Lyrics);
    let (row, control) = (
        desk.view.section_row(Section::General, desk.now),
        desk.control("Ukuran font"),
    );
    desk.view.moved(over_sidebar, desk.now);
    desk.view.wheel(200.0, desk.now);
    desk.now += Duration::from_secs(1);
    assert_eq!(desk.view.section_row(Section::General, desk.now), row);
    assert!(desk.control("Ukuran font").y < control.y);
}

#[test]
fn a_switch_changes_only_when_released_over_it() {
    let mut desk = Desk::new(DARK, WINDOW, defaults());
    desk.show(Section::Appearance);
    let text = Language::Indonesian.strings();
    let shadow = desk.control(text.toggles[30]);
    assert!(!desk.press(shadow));
    assert!(!desk.release(Point::new(300.0, 10.0)));
    assert!(desk.settings.shadow);
    assert!(desk.click(shadow));
    assert!(!desk.settings.shadow);
    assert_eq!(desk.view.preview(), Some(Preview::Open));
}

#[test]
fn a_slider_follows_the_mouse_to_both_ends() {
    let mut desk = Desk::new(DARK, WINDOW, defaults());
    desk.show(Section::Lyrics);
    let slider = desk.control("Ukuran font");
    desk.press(slider);
    for (x, size) in [(-900.0, 12.0), (900.0, 24.0)] {
        let request = desk.view.moved(Point::new(x, slider.y), desk.now);
        assert!(desk.grant(request));
        assert_eq!(desk.settings.closed_font_size, size);
        let request = desk.view.moved(Point::new(2.0 * x, slider.y), desk.now);
        assert!(!desk.grant(request), "nilainya tidak berubah lagi");
    }
    desk.release(Point::new(900.0, slider.y));
    let request = desk.view.moved(slider, desk.now);
    assert!(!desk.grant(request), "sudah dilepas");
    assert_eq!(desk.view.preview(), Some(Preview::Closed));
}

#[test]
fn the_cover_and_the_player_are_resized_by_their_corners() {
    let mut desk = Desk::new(DARK, WINDOW, defaults());
    desk.show(Section::Player);
    let text = Language::Indonesian.strings();
    desk.view.wheel(200.0, desk.now);
    desk.now += Duration::from_secs(1);
    let board = desk.control(text.sizes);
    // Sudut kanan bawah sampul dan pemutarnya, dari tengah kisinya. Satu poin di notch selebar 0,8
    // poin di sini.
    let cover = Point::new(board.x - 175.2, board.y - 17.2);
    let player = Point::new(board.x + 230.4, board.y - 13.2);
    assert_eq!(desk.view.cursor(desk.now), None);

    assert!(!desk.press(cover), "belum bergeser");
    assert_eq!(desk.view.cursor(desk.now), Some(IDC_SIZENWSE));
    let request = desk
        .view
        .moved(Point::new(cover.x + 16.0, cover.y + 16.0), desk.now);
    assert!(desk.grant(request));
    assert_eq!(desk.settings.cover_size, 86.0);
    // Ukurannya mengikuti kursor, juga setelah kisinya disusun ulang.
    let request = desk
        .view
        .moved(Point::new(cover.x - 8.0, cover.y - 8.0), desk.now);
    assert!(desk.grant(request));
    assert!((55.0..=58.0).contains(&desk.settings.cover_size));
    assert!(!desk.release(cover));
    let request = desk
        .view
        .moved(Point::new(cover.x + 50.0, cover.y), desk.now);
    assert!(!desk.grant(request), "sudah dilepas");
    assert_eq!(desk.settings.player_height, 76.0);
    assert_eq!(desk.settings.player_width, 578.0);
    assert_eq!(desk.view.preview(), Some(Preview::Open));

    desk.settings = defaults();
    desk.view.refresh(&desk.settings, None, desk.now).unwrap();
    desk.press(player);
    let request = desk
        .view
        .moved(Point::new(player.x - 20.0, player.y + 20.0), desk.now);
    assert!(desk.grant(request));
    assert!((527.0..=529.0).contains(&desk.settings.player_width));
    assert_eq!(desk.settings.player_height, 101.0);
    assert_eq!(desk.settings.cover_size, 66.0);
}

#[test]
fn a_popup_can_be_used_with_the_mouse() {
    let mut desk = Desk::new(DARK, WINDOW, defaults());
    desk.show(Section::Lyrics);
    let popup = desk.control("Baris berikutnya");
    assert!(!desk.click(popup), "daftarnya baru terbuka");
    // Daftarnya terbuka dengan pilihan sekarang tepat di atas kontrolnya.
    assert!(desk.click(Point::new(popup.x, popup.y + 26.0)));
    assert_eq!(desk.settings.closed_next_lines, 2);
    desk.click(popup);
    assert!(
        !desk.click(Point::new(300.0, 500.0)),
        "klik di luar menutupnya"
    );
    assert_eq!(desk.settings.closed_next_lines, 2);
}

/// Tab di browser bisa berganti selama daftarnya terbuka.
#[test]
fn a_tab_is_never_mistaken_for_another_one() {
    let settings = Settings {
        source: Source::Youtube,
        ..defaults()
    };
    let mut desk = Desk::new(DARK, WINDOW, settings);
    desk.open_tabs(&["Satu", "Dua"]);
    desk.show(Section::Player);
    let two = [Tab::new("Satu", "Satu"), Tab::new("Dua", "Dua")];
    assert!(!desk.view.has_old_tabs(&two));
    assert!(desk.view.has_old_tabs(&two[..1]));

    // Dua pilihan otomatis, judul kelompoknya, lalu tab pertama dan kedua.
    let popup = desk.control(Language::Indonesian.strings().youtube_tab);
    let second = Point::new(popup.x, popup.y + 3.0 * 26.0 + 24.0);
    desk.click(popup);
    assert!(
        !desk.view.has_old_tabs(&two[..1]),
        "menunggu sampai daftarnya ditutup"
    );
    assert!(desk.click(second));
    assert_eq!(desk.settings.youtube_tab, YoutubeTab::One("Dua".into()));

    desk.settings.youtube_tab = YoutubeTab::Playing;
    desk.open_tabs(&["Satu", "Dua"]);
    desk.click(popup);
    desk.open_tabs(&["Satu", "Tiga"]);
    assert!(!desk.click(second), "daftar yang lama sudah ditutup");
    assert_eq!(desk.settings.youtube_tab, YoutubeTab::Playing);
}

#[test]
fn a_color_changes_while_it_is_being_picked() {
    let mut desk = Desk::new(DARK, SMALLEST, defaults());
    desk.show(Section::Lyrics);
    let text = Language::Indonesian.strings();
    desk.view.wheel(1_000.0, desk.now);
    desk.now += Duration::from_secs(1);
    let first = desk.settings.pinyin_color;
    let swatch = desk.control(text.pinyin_color);
    assert!(!desk.click(swatch), "pemilihnya baru terbuka");
    let area = desk.view.colors_area().expect("pemilihnya terbuka");
    assert!(area.y >= 0.0 && area.y + area.height <= SMALLEST.height);

    assert!(desk.press(Point::new(area.x + 30.0, area.y + 30.0)));
    let request = desk
        .view
        .moved(Point::new(area.x + 90.0, area.y + 60.0), desk.now);
    assert!(desk.grant(request), "ikut berubah selama digeser");
    desk.release(Point::new(area.x + 90.0, area.y + 60.0));
    assert_ne!(desk.settings.pinyin_color, first);

    let request = desk.view.write("#123ABC");
    assert!(desk.grant(request));
    assert_eq!(desk.settings.pinyin_color, Color(0x12, 0x3a, 0xbc));
    desk.key(VK_ESCAPE);
    assert_eq!(desk.settings.pinyin_color, first, "dibatalkan");
    assert!(desk.view.colors_area().is_none());

    desk.click(swatch);
    assert!(
        !desk.click(Point::new(300.0, 10.0)),
        "klik di luar menutupnya"
    );
    assert!(desk.view.colors_area().is_none());
}

#[test]
fn everything_can_be_reached_with_the_keyboard() {
    let mut desk = Desk::new(DARK, SMALLEST, defaults());
    while desk.view.section() != Section::Lyrics {
        assert_ne!(desk.view.section(), Section::About);
        desk.key(VK_DOWN);
    }
    // Lirik tertutup, letaknya, lalu banyaknya baris.
    for _ in 0..3 {
        desk.key(VK_TAB);
    }
    for _ in 0..=MAX_NEXT_LINES {
        desk.key(VK_SPACE);
        desk.key(VK_DOWN);
        desk.key(VK_RETURN);
    }
    assert_eq!(desk.settings.closed_next_lines, MAX_NEXT_LINES);
    desk.key(VK_TAB);
    desk.key(VK_RIGHT);
    assert_eq!(desk.settings.closed_font_size, 17.0);
    for _ in 0..40 {
        desk.view.check_focus(desk.now);
        desk.key(VK_TAB);
    }
    desk.key(VK_SPACE);
    desk.key(VK_ESCAPE);
    let request = desk.view.key(VK_ESCAPE, false, desk.now).unwrap();
    assert!(matches!(request, Some(Request::Close)));
}

/// Cek manual: melihat hasil gambarnya.
/// `cargo test -p notch-tail-windows save_window -- --ignored --nocapture`
#[test]
#[ignore = "hanya menyimpan gambar untuk dilihat"]
fn save_window() {
    init_mta().unwrap();
    let light = Theme {
        dark: false,
        ..DARK
    };
    for (name, theme, pixels) in [("gelap", DARK, 1.0), ("terang", light, 1.5)] {
        for section in PLATFORM.sections() {
            let mut desk = Desk::new(theme, WINDOW, defaults());
            desk.show(section);
            desk.save(&format!("pengaturan-{section:?}-{name}"), pixels);
            if section == Section::Player {
                desk.view.wheel(200.0, desk.now);
                desk.now += Duration::from_secs(1);
                let board = desk.control(Language::Indonesian.strings().sizes);
                desk.press(Point::new(board.x - 175.0, board.y - 17.0));
                desk.save(&format!("pengaturan-kisi-{name}"), pixels);
            }
            if section == Section::Lyrics {
                desk.view.wheel(1_000.0, desk.now);
                desk.now += Duration::from_secs(1);
                desk.save(&format!("pengaturan-bawah-{name}"), pixels);
                let color = desk.control(Language::Indonesian.strings().pinyin_color);
                desk.click(color);
                desk.save(&format!("pengaturan-warna-{name}"), pixels);
                desk.key(VK_ESCAPE);
                let font = desk.control("Jenis font");
                desk.click(font);
                desk.save(&format!("pengaturan-font-{name}"), pixels);
            }
        }
        let settings = Settings {
            source: Source::Youtube,
            ..defaults()
        };
        let mut desk = Desk::new(theme, WINDOW, settings);
        desk.open_tabs(&[
            "Hindia - Secukupnya (Official Music Video)",
            "周杰倫 Jay Chou【晴天 Sunny Day】-Official Music Video",
            "",
        ]);
        desk.show(Section::Player);
        desk.save(&format!("pengaturan-youtube-{name}"), pixels);
        desk.click(desk.control(Language::Indonesian.strings().youtube_tab));
        desk.save(&format!("pengaturan-tab-{name}"), pixels);
    }
}
