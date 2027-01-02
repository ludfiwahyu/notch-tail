//! Isi notch yang tertutup: lagu, wajah, dan lirik, serta kabar yang tampil sebentar di atasnya.

use super::geometry::{Below, Layout, Meter, Rect, Sides, Size, title_sides};
use crate::settings::{PeekStyle, Settings};

const TITLE_ICON: f64 = 16.0;
const TITLE_ICON_GAP: f64 = 6.0;
const TITLE_LINE: f64 = 16.0;

/// Kabar yang tampil sebentar, dari yang paling penting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// Keterangan, misalnya pengisi daya baru dipasang.
    Notice,
    /// Volume atau kecerahan yang baru diubah.
    Hud,
    /// Judul lagu yang baru diputar.
    Title,
}

impl News {
    /// Yang tampil bila beberapa kabar datang bersamaan.
    pub fn first(notice: bool, hud: bool, title: bool) -> Option<Self> {
        [
            (notice, Self::Notice),
            (hud, Self::Hud),
            (title, Self::Title),
        ]
        .into_iter()
        .find_map(|(active, news)| active.then_some(news))
    }
}

/// Keadaan lagu selama notch tertutup.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Song {
    /// Diputar, atau baru saja dijeda.
    pub active: bool,
    /// Contohnya tampil karena pengaturannya sedang diubah.
    pub sampled: bool,
    /// Ada aplikasi layar penuh, jadi notch-nya tidak menampilkan apa-apa.
    pub hidden: bool,
}

impl Song {
    pub fn is_shown(self) -> bool {
        self.active || self.sampled
    }
}

/// Isi samping notch sebelum ada lirik dan kabar.
pub fn song_sides(settings: &Settings, song: Song) -> Sides {
    if settings.face && !song.active && !song.hidden {
        Sides::Face
    } else if song.is_shown() && settings.shows_closed_song() {
        Sides::Song
    } else {
        Sides::Empty
    }
}

/// Kabarnya menggantikan sebagian isi notch. `song` adalah isi sampingnya tanpa lirik.
pub fn announce(
    news: Option<News>,
    settings: &Settings,
    song: Sides,
    (sides, below): (Sides, Below),
) -> (Sides, Below) {
    match news {
        None => (sides, below),
        Some(News::Notice) => (Sides::Notice, below),
        Some(News::Hud) => match settings.hud_style {
            PeekStyle::Below => (sides, Below::Row),
            PeekStyle::Beside => (Sides::Hud, below),
        },
        Some(News::Title) => match settings.peek_style {
            PeekStyle::Below => (sides, Below::Row),
            PeekStyle::Beside if song == Sides::Song => (Sides::Title, below),
            PeekStyle::Beside => (sides, below),
        },
    }
}

/// Tempat HUD, bila `layout` menampilkannya. `closed` adalah ukuran notch yang tertutup, dan `notch`
/// yang terbuka.
pub fn meter(settings: &Settings, layout: Layout, closed: Size, notch: Size) -> Option<Meter> {
    if layout.open {
        let percentage = settings.hud_open_percentage;
        settings
            .hud_open
            .then(|| Meter::in_header(notch, percentage))
    } else if layout.sides == Sides::Hud {
        Some(Meter::beside(closed, settings.hud_percentage))
    } else if layout.below == Below::Row {
        Some(Meter::below(layout.row(), settings.hud_percentage))
    } else {
        None
    }
}

/// Tempat judul lagu yang tampil sebentar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TitlePlace {
    /// Not musik, lalu judul dan artis dalam satu baris di bawah notch.
    Below { icon: Rect, line: Rect },
    /// Judul di kiri dan artis di kanan notch.
    Beside { title: Rect, artist: Rect },
}

/// Tempat judulnya, bila `layout` menampilkannya dan bukan HUD.
pub fn title_place(layout: Layout, closed: Size) -> Option<TitlePlace> {
    if layout.open {
        return None;
    }
    if layout.sides == Sides::Title {
        let [title, artist] = title_sides(closed).map(|side| Rect {
            y: side.y + (side.height - TITLE_LINE) / 2.0,
            height: TITLE_LINE,
            ..side
        });
        return Some(TitlePlace::Beside { title, artist });
    }
    (layout.below == Below::Row).then(|| {
        let row = layout.row();
        let left = TITLE_ICON + TITLE_ICON_GAP;
        TitlePlace::Below {
            icon: Rect {
                width: TITLE_ICON,
                ..row
            },
            line: Rect {
                x: row.x + left,
                width: row.width - left,
                ..row
            },
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTCH: Size = Size::new(185.0, 32.0);

    fn playing() -> Song {
        Song {
            active: true,
            ..Song::default()
        }
    }

    #[test]
    fn the_face_waits_until_there_is_no_song() {
        let mut settings = Settings::default();
        assert_eq!(song_sides(&settings, playing()), Sides::Song);
        assert_eq!(song_sides(&settings, Song::default()), Sides::Empty);
        settings.face = true;
        assert_eq!(song_sides(&settings, playing()), Sides::Song);
        assert_eq!(song_sides(&settings, Song::default()), Sides::Face);
        let covered = Song {
            hidden: true,
            ..Song::default()
        };
        assert_eq!(song_sides(&settings, covered), Sides::Empty);
        settings.closed_song = false;
        assert_eq!(song_sides(&settings, playing()), Sides::Empty);
    }

    #[test]
    fn the_most_important_news_is_shown_where_the_user_wants_it() {
        assert_eq!(News::first(true, true, true), Some(News::Notice));
        assert_eq!(News::first(false, true, true), Some(News::Hud));
        assert_eq!(News::first(false, false, false), None);
        let mut settings = Settings::default();
        let usual = (Sides::Song, Below::Nothing);
        let shown = |news, settings: &Settings, song| announce(Some(news), settings, song, usual);
        let below = (Sides::Song, Below::Row);
        assert_eq!(shown(News::Title, &settings, Sides::Song), below);
        assert_eq!(shown(News::Hud, &settings, Sides::Song), below);
        settings.peek_style = PeekStyle::Beside;
        settings.hud_style = PeekStyle::Beside;
        let beside = (Sides::Title, Below::Nothing);
        assert_eq!(shown(News::Title, &settings, Sides::Song), beside);
        // Tanpa sampul tidak ada tempat untuk judulnya.
        assert_eq!(shown(News::Title, &settings, Sides::Empty), usual);
        let hud = (Sides::Hud, Below::Nothing);
        assert_eq!(shown(News::Hud, &settings, Sides::Song), hud);
    }

    #[test]
    fn news_stays_inside_the_notch() {
        let settings = Settings::default();
        let row = Layout::closed(NOTCH, Sides::Song, Below::Row);
        let Some(TitlePlace::Below { icon, line }) = title_place(row, NOTCH) else {
            panic!("judulnya di bawah notch");
        };
        assert!(icon.x + icon.width < line.x);
        assert!(line.x + line.width <= row.width / 2.0);
        assert!(line.y > NOTCH.height && line.y + line.height < row.height);
        let meter = meter(&settings, row, NOTCH, NOTCH).expect("ada HUD");
        assert_eq!(meter.icon.y, row.row().y);
        let beside = Layout::closed(NOTCH, Sides::Title, Below::Nothing);
        let Some(TitlePlace::Beside { title, artist }) = title_place(beside, NOTCH) else {
            panic!("judulnya di samping notch");
        };
        assert!(title.x > beside.art.x + beside.art.width);
        assert!(artist.x + artist.width < beside.bars.x);
        let quiet = Layout::closed(NOTCH, Sides::Song, Below::Nothing);
        assert_eq!(title_place(quiet, NOTCH), None);
    }
}
