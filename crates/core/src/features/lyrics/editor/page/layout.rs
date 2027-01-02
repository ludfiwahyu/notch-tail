//! Letak setiap bagian jendela editor lirik.

use super::{Action, Platform, Tab};
use crate::components::button::Face;
use crate::components::painter::{Icon, Ruler};
use crate::components::{scroller, title_bar};
use crate::features::lyrics::editor::{SHIFTS_MS, Shown, Verse};
use crate::notch::geometry::{Point, Rect, Size};
use crate::strings::Strings;
use crate::utils::drawing::{Font, Limit};

/// Jendela yang lebih sempit dari ini menampilkan pencarian dan liriknya bergantian.
const WIDE: f64 = 760.0;
/// Lebar kolom pencarian di samping liriknya: bagian dari lebar jendela, dan batasnya.
const SIDE: (f64, f64, f64) = (0.32, 300.0, 380.0);
/// Jarak isi dari tepi kolom pencarian, dan dari tepi kolom liriknya.
pub const SIDE_MARGIN: f64 = 16.0;
const MARGIN: f64 = 20.0;
pub const SPACING: f64 = 8.0;
/// Jarak tombol yang berdampingan.
const GAP: f64 = 4.0;
/// Jarak kedua kolomnya dari title bar.
const TOP: f64 = 4.0;
const TAB: f64 = 30.0;
const BUTTON: f64 = 28.0;
const ICON_WIDTH: f64 = 32.0;
pub const LABEL: Font = Font::Regular(13.0);

// Kolom pencarian.
const CAPTION: f64 = 19.0;
const FIELD: f64 = 30.0;
pub const RESULT: f64 = 42.0;

// Kolom liriknya.
const SONG: f64 = 22.0;
const OPENED: f64 = 32.0;
const STATUS: f64 = 30.0;
const POSITION: f64 = 56.0;
/// Tombol geser, dan jumlah geserannya.
const SHIFT: f64 = 46.0;
const TOTAL: f64 = 70.0;
/// Jarak isi kelompok tombol dari tepi kotaknya.
const GROUP_INSET: f64 = 4.0;

// Daftar barisnya.
const ROW: f64 = 30.0;
const TALL_ROW: f64 = 46.0;
/// Tempat waktu di depan teksnya.
pub const TIME: f64 = 80.0;
/// Jarak teks dari tepi kotaknya.
pub const TEXT_INSET: f64 = 8.0;
const PINYIN: f64 = 16.0;
const CARD_INSET: f64 = 8.0;

pub struct Button {
    pub action: Action,
    pub area: Rect,
    /// Kosong untuk tombol yang hanya berikon.
    pub title: String,
    pub hint: &'static str,
}

/// Yang tidak ikut tergulir. Bagian yang sedang tidak terlihat tidak ada di sini.
#[derive(Default)]
pub struct Layout {
    /// Lebar kolom pencarian di samping liriknya.
    pub side: Option<f64>,
    /// Lirik dan pencariannya, di jendela yang sempit.
    pub tabs: Option<[Rect; 2]>,
    pub search: Option<Search>,
    pub lyrics: Option<Lyrics>,
    pub buttons: Vec<Button>,
}

pub struct Search {
    /// Judul dan artis.
    pub captions: [Point; 2],
    pub frames: [Rect; 2],
    pub status: Rect,
    pub results: Rect,
}

pub struct Lyrics {
    pub song: Rect,
    /// Lirik mana yang sedang dibuka.
    pub opened: Rect,
    pub position: Rect,
    /// Kotak tombol untuk semua baris, namanya, dan jumlah geserannya.
    pub group: Rect,
    pub name: Rect,
    pub total: Rect,
    pub list: Rect,
    /// Tombol untuk kembali ke baris yang sedang dinyanyikan, selama tampil.
    pub follow: Rect,
    pub status: Rect,
}

/// Kartu baris yang sedang diedit. Letaknya dihitung dari sudut kiri atasnya.
pub struct Card {
    pub height: f64,
    /// Kotak di sekeliling teksnya.
    pub frame: Rect,
    pub pinyin: Option<Rect>,
    pub name: Rect,
    pub buttons: Vec<Button>,
}

/// Tinggi sebuah baris yang tidak sedang diedit.
pub fn height(verse: &Verse) -> f64 {
    if verse.pinyin.is_some() {
        TALL_ROW
    } else {
        ROW
    }
}

/// Geseran dalam detik, dengan tandanya.
pub fn seconds(text: &Strings, shift_ms: i64) -> String {
    let sign = match shift_ms {
        0 => return "0".into(),
        ..0 => '−',
        _ => '+',
    };
    let tenths = shift_ms.abs() / 100;
    format!("{sign}{}{}{}", tenths / 10, text.decimal, tenths % 10)
}

/// Menyusun tombol, yang lebarnya mengikuti tulisannya.
pub struct Builder<'a> {
    pub ruler: &'a dyn Ruler,
    pub text: &'static Strings,
    pub platform: Platform,
    pub buttons: Vec<Button>,
}

impl Builder<'_> {
    fn width(&self, title: &str, hint: &str) -> f64 {
        Face::Title(title, hint).width(self.ruler)
    }

    fn name_width(&self, name: &str) -> f64 {
        let size = self.ruler.measure(name, LABEL, Limit::Nothing);
        size.width.ceil()
    }

    fn put(&mut self, action: Action, area: Rect, title: &str, hint: &'static str) {
        self.buttons.push(Button {
            action,
            area,
            title: title.into(),
            hint,
        });
    }

    pub fn layout(mut self, size: Size, tab: Tab, shown: &Shown) -> Layout {
        let Size { width, height } = size;
        let above = if self.platform.title_bar {
            title_bar::HEIGHT
        } else {
            SPACING
        };
        let mut layout = Layout::default();
        if width >= WIDE {
            let (part, least, most) = SIDE;
            let side = (width * part).clamp(least, most).round();
            let top = above + TOP;
            let bottom = height - SIDE_MARGIN;
            layout.side = Some(side);
            let (left, right) = (SIDE_MARGIN, side - SIDE_MARGIN);
            layout.search = Some(self.search(left, right, top, bottom));
            let (left, right) = (side + MARGIN, width - MARGIN);
            layout.lyrics = Some(self.lyrics(left, right, top, bottom, shown));
        } else {
            let (left, right) = (SIDE_MARGIN, width - SIDE_MARGIN);
            let half = (right - left) / 2.0;
            layout.tabs = Some([left, left + half].map(|x| Rect::new(x, above, half, TAB)));
            let (top, bottom) = (above + TAB + SPACING, height - SIDE_MARGIN);
            match tab {
                Tab::Search => layout.search = Some(self.search(left, right, top, bottom)),
                Tab::Lyrics => {
                    layout.lyrics = Some(self.lyrics(left, right, top, bottom, shown));
                }
            }
        }
        layout.buttons = self.buttons;
        layout
    }

    fn search(&mut self, left: f64, right: f64, top: f64, bottom: f64) -> Search {
        let text = self.text;
        let caption = |index: usize| top + index as f64 * (CAPTION + FIELD + SPACING);
        let y = caption(2) + 2.0;
        let width = self.width(text.search, "");
        let button = Rect::new(right - width, y, width, BUTTON);
        self.put(Action::Search, button, text.search, "");
        let results = y + BUTTON + SPACING + 2.0;
        Search {
            captions: [0, 1].map(|index| Point::new(left, caption(index))),
            frames: [0, 1]
                .map(|index| Rect::new(left, caption(index) + CAPTION, right - left, FIELD)),
            status: Rect::new(left, y, button.x - SPACING - left, BUTTON),
            results: Rect::new(left, results, right - left, bottom - results),
        }
    }

    fn lyrics(&mut self, left: f64, right: f64, top: f64, bottom: f64, shown: &Shown) -> Lyrics {
        let text = self.text;
        let song = Rect::new(left, top, right - left, SONG);

        let y = top + SONG + 2.0;
        let mut opened = Rect::new(left, y, right - left, OPENED);
        if shown.is_edited {
            let width = self.width(text.revert, "");
            let y = y + (OPENED - BUTTON) / 2.0;
            let area = Rect::new(right - width, y, width, BUTTON);
            self.put(Action::Revert, area, text.revert, "");
            opened.width -= width + SPACING;
        }

        // Tombol pemutarnya, lalu geseran semua baris di sampingnya bila muat.
        let y = y + OPENED + SPACING + GROUP_INSET;
        let play = Rect::new(left, y, ICON_WIDTH + GAP, BUTTON);
        self.put(Action::PlayPause, play, "", "");
        let position = Rect::new(play.x + play.width + SPACING, y, POSITION, BUTTON);
        let name = self.name_width(text.all_lines);
        let inset = TEXT_INSET + 2.0;
        let width = inset + name + SPACING + 4.0 * SHIFT + 2.0 * GAP + TOTAL + GROUP_INSET;
        let (mut x, mut y) = (right - width, y);
        if x < position.x + position.width + SPACING {
            (x, y) = (left, y + BUTTON + SPACING + GROUP_INSET);
        }
        let group_height = BUTTON + 2.0 * GROUP_INSET;
        let group = Rect::new(x, y - GROUP_INSET, width, group_height);
        let name = Rect::new(x + inset, y, name, BUTTON);
        let mut x = name.x + name.width + SPACING;
        let mut total = Rect::default();
        for (index, shift) in SHIFTS_MS.into_iter().enumerate() {
            if index == SHIFTS_MS.len() / 2 {
                total = Rect::new(x - GAP, y, TOTAL, BUTTON);
                x += TOTAL - GAP;
            }
            let title = seconds(text, shift);
            self.put(
                Action::ShiftAll(shift),
                Rect::new(x, y, SHIFT, BUTTON),
                &title,
                "",
            );
            x += SHIFT + GAP;
        }

        let status_y = bottom - BUTTON - GAP - STATUS;
        let list_y = group.y + group.height + SPACING;
        let list = Rect::new(left, list_y, right - left, status_y - GAP - list_y);
        let middle = |width: f64| left + (right - left - width) / 2.0;
        if shown.verses.is_empty() && shown.has_song {
            let width = self.width(text.write_lyrics, "");
            let y = list.y + list.height / 2.0 + SPACING;
            let area = Rect::new(middle(width), y, width, BUTTON);
            self.put(Action::Add, area, text.write_lyrics, "");
        }
        let follow = self.width(text.current_line, "");
        let follow_y = list.y + list.height - BUTTON - SPACING;
        self.footer(left, right, bottom - BUTTON);
        Lyrics {
            song,
            opened,
            position,
            group,
            name,
            total,
            list,
            follow: Rect::new(middle(follow), follow_y, follow, BUTTON),
            status: Rect::new(left, status_y, right - left, STATUS),
        }
    }

    fn footer(&mut self, left: f64, right: f64, y: f64) {
        let text = self.text;
        let mut x = left;
        for (action, title, gap) in [
            (Action::Undo, "", GAP),
            (Action::Redo, "", SPACING),
            (Action::Paste, text.paste, GAP),
            (Action::Copy, text.copy, SPACING),
        ] {
            let width = match title {
                "" => ICON_WIDTH,
                _ => self.width(title, ""),
            };
            self.put(action, Rect::new(x, y, width, BUTTON), title, "");
            x += width + gap;
        }
        let refetch = self.width(text.fetch_again, "");
        // Pintasannya hanya ditulis bila muat.
        let save = |hint| self.width(text.save, hint);
        let mut hint = self.platform.save;
        if x + refetch + GAP + save(hint) > right {
            hint = "";
        }
        let save = Rect::new(right - save(hint), y, save(hint), BUTTON);
        let refetch = Rect::new(save.x - GAP - refetch, y, refetch, BUTTON);
        self.put(Action::Refetch, refetch, text.fetch_again, "");
        self.put(Action::Save, save, text.save, hint);
    }

    /// Kartu selebar `width` untuk baris ke-`index`.
    pub fn card(mut self, width: f64, index: usize, verse: &Verse) -> Card {
        let text = self.text;
        let right = width - CARD_INSET;
        let frame = Rect::new(TIME, CARD_INSET, right - TIME, FIELD);
        let mut y = frame.y + FIELD;
        let pinyin = verse.pinyin.as_ref().map(|_| {
            let (x, width) = (TIME + TEXT_INSET, right - TIME - TEXT_INSET);
            let area = Rect::new(x, y + 2.0, width, PINYIN);
            y = area.y + PINYIN;
            area
        });
        y += GAP + 2.0;

        let [sooner, later] = [SHIFTS_MS[1], SHIFTS_MS[2]];
        let tools = [
            (Action::PlayFrom(index), text.play_line.to_string()),
            (Action::ShiftLine(sooner), seconds(text, sooner)),
            (Action::ShiftLine(later), seconds(text, later)),
            (Action::Stamp, text.stamp_line.to_string()),
            (Action::Add, String::new()),
            (Action::Delete, String::new()),
        ];
        let name = self.name_width(text.this_line);
        let widths = |hint| {
            tools.each_ref().map(|(action, title)| match action {
                Action::Add | Action::Delete => ICON_WIDTH,
                Action::ShiftLine(_) => SHIFT,
                Action::PlayFrom(_) => Face::Named(Icon::Play, title).width(self.ruler),
                Action::Stamp => self.width(title, hint),
                _ => self.width(title, ""),
            })
        };
        let whole = |hint| {
            let gaps = (tools.len() - 1) as f64 * GAP;
            name + SPACING + widths(hint).iter().sum::<f64>() + gaps
        };
        // Sejajar dengan teksnya dan dengan pintasannya, selama muat di satu baris.
        let choices = [(TIME, self.platform.stamp), (TIME, ""), (CARD_INSET, "")];
        let fits = |(start, hint): &(f64, &'static str)| start + whole(hint) <= right;
        let (start, hint) = choices.into_iter().find(fits).unwrap_or(choices[2]);
        let widths = widths(hint);
        let name = Rect::new(start, y, name, BUTTON);
        let mut x = start + name.width + SPACING;
        for ((action, title), width) in tools.into_iter().zip(widths) {
            if x + width > right {
                (x, y) = (start, y + BUTTON + GAP);
            }
            let hint = if action == Action::Stamp { hint } else { "" };
            self.put(action, Rect::new(x, y, width, BUTTON), &title, hint);
            x += width + GAP;
        }
        Card {
            height: y + BUTTON + CARD_INSET,
            frame,
            pinyin,
            name,
            buttons: self.buttons,
        }
    }
}

/// Lebar baris di dalam daftarnya. Batang gulirnya selalu mendapat tempat.
pub fn line_width(list: Rect) -> f64 {
    (list.width - scroller::WIDTH).max(0.0)
}

/// Kotak yang letaknya dihitung dari `origin`.
pub fn moved(area: Rect, origin: Point) -> Rect {
    Rect::new(
        area.x + origin.x,
        area.y + origin.y,
        area.width,
        area.height,
    )
}
