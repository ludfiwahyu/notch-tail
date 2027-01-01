//! Letak setiap bagian di dalam notch: header, pemutar, kolom, rak, HUD, dan keterangan.

use super::*;
use crate::settings::{Control, PlayerStyle};

/// Status baterai di kiri dan kanan notch yang tertutup.
pub fn notice_sides(notch: Size) -> [Rect; 2] {
    beside(notch, NOTICE_WIDTH)
}

/// Ikon HUD beserta namanya di kiri notch yang tertutup, dan slidernya di kanan.
pub fn hud_sides(notch: Size) -> [Rect; 2] {
    beside(notch, HUD_WIDTH)
}

/// Judul dan artis di kiri dan kanan notch yang tertutup, di antara sampul dan visualizer.
pub fn title_sides(notch: Size) -> [Rect; 2] {
    beside(notch, TITLE_WIDTH)
}

fn beside(notch: Size, width: f64) -> [Rect; 2] {
    let inner = notch.width / 2.0 + CLOSED_GAP;
    [-inner - width, inner].map(|x| Rect::new(x, 0.0, width, notch.height))
}

/// Susunan HUD: ikon, nama, slider, dan persentasenya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub icon: Rect,
    pub name: Option<Rect>,
    pub bar: Rect,
    pub value: Option<Rect>,
    /// Latar HUD di notch yang terbuka.
    pub capsule: Option<Rect>,
}

impl Meter {
    /// Di bawah notch yang tertutup.
    pub fn below(row: Rect, percentage: bool) -> Self {
        let left = row.x + HUD_ICON + 14.0;
        let value = Rect::new(row.x + row.width - HUD_VALUE, row.y, HUD_VALUE, row.height);
        let edge = if percentage {
            value.x - HUD_GAP
        } else {
            row.x + row.width
        };
        Self {
            icon: Rect::new(row.x, row.y, HUD_ICON, row.height),
            name: None,
            bar: Rect::new(left, row.y, edge - left, row.height),
            value: percentage.then_some(value),
            capsule: None,
        }
    }

    /// Di samping notch yang tertutup.
    pub fn beside(notch: Size, percentage: bool) -> Self {
        let line = |rect: Rect| Rect {
            y: (notch.height - ROW_HEIGHT) / 2.0,
            height: ROW_HEIGHT,
            ..rect
        };
        let [left, right] = hud_sides(notch).map(line);
        let value = Rect {
            x: right.x + right.width - HUD_VALUE,
            width: HUD_VALUE,
            ..right
        };
        let width = if percentage {
            right.width - HUD_VALUE - HUD_GAP
        } else {
            right.width
        };
        Self {
            icon: Rect {
                width: HUD_ICON,
                ..left
            },
            name: Some(Rect {
                x: left.x + HUD_ICON + 5.0,
                width: left.width - HUD_ICON - 5.0,
                ..left
            }),
            bar: Rect { width, ..right },
            value: percentage.then_some(value),
            capsule: None,
        }
    }

    /// Menggantikan tombol-tombol di kanan atas notch yang terbuka.
    pub fn in_header(notch: Size, percentage: bool) -> Self {
        let edge = OPEN_WIDTH / 2.0 - OPEN_PADDING;
        let middle = notch.height / 2.0;
        let bar = if percentage { HUD_BARS.0 } else { HUD_BARS.1 };
        let width = 2.0 * HUD_PADDING + HUD_ICON + HUD_GAP + HUD_BARS.1;
        let left = edge - width;
        let part = |x, width| Rect::new(x, middle - ROW_HEIGHT / 2.0, width, ROW_HEIGHT);
        let icon = part(left + HUD_PADDING, HUD_ICON);
        let bar = part(icon.x + HUD_ICON + HUD_GAP, bar);
        Self {
            icon,
            name: None,
            bar,
            value: percentage.then(|| part(edge - HUD_PADDING - HUD_VALUE, HUD_VALUE)),
            capsule: Some(Rect::new(
                left,
                middle - HUD_HEIGHT / 2.0,
                width,
                HUD_HEIGHT,
            )),
        }
    }
}

/// Baris di samping notch asli saat notch terbuka, dan tempat isi di bawahnya.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    /// Pemutar dan rak file.
    pub tabs: [Rect; 2],
    pub battery: Rect,
    pub gear: Rect,
    pub mirror: Rect,
    /// Tombol yang mengambil ulang lirik.
    pub refetch: Rect,
    pub body: Rect,
}

impl Header {
    pub fn new(notch: Size) -> Self {
        let edge = OPEN_WIDTH / 2.0 - OPEN_PADDING;
        let middle = notch.height / 2.0;
        let top = notch.height + HEADER_GAP;
        let row = |x, width, height| Rect::new(x, middle - height / 2.0, width, height);
        let battery = row(edge - BATTERY_WIDTH, BATTERY_WIDTH, HEADER_BUTTON);
        let button = |index| {
            let x = battery.x - index * (HEADER_BUTTON_GAP + HEADER_BUTTON);
            row(x, HEADER_BUTTON, HEADER_BUTTON)
        };
        Self {
            tabs: [0.0, 1.0].map(|index| row(-edge + index * TAB.width, TAB.width, TAB.height)),
            battery,
            gear: button(1.0),
            mirror: button(2.0),
            refetch: button(3.0),
            body: Rect::new(-edge, top, 2.0 * edge, BODY_HEIGHT),
        }
    }

    /// Tanpa baterai, tombol pengaturan, atau tombol cermin, tombol di kirinya bergeser ke tepi.
    pub fn with(mut self, battery: bool, gear: bool, mirror: bool) -> Self {
        if !battery {
            let shift = self.battery.x + self.battery.width - self.gear.width - self.gear.x;
            self.gear.x += shift;
            self.mirror.x += shift;
            self.refetch.x += shift;
        }
        if !gear {
            self.refetch.x = self.mirror.x;
            self.mirror.x = self.gear.x;
        }
        if !mirror {
            self.refetch.x = self.mirror.x;
        }
        self
    }
}

/// Tampilan pemutar di notch yang terbuka, serta ukuran sampul dan pemutarnya yang dipilih
/// sendiri-sendiri.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// `None` bila pemutarnya disembunyikan.
    pub style: Option<PlayerStyle>,
    /// Sisi sampulnya.
    pub cover: f64,
    /// Lebar pemutar bersama sampulnya, dan tinggi judul sampai tombolnya.
    pub player: Size,
    /// Tinggi terkecilnya, karena ada kalender atau cermin di sampingnya.
    least: f64,
}

impl Sizes {
    pub const LARGEST: Self = Self {
        style: Some(PlayerStyle::Full),
        cover: COVER_SIZES.1,
        player: Size::new(PLAYER_WIDTHS.1, PLAYER_HEIGHTS.1),
        least: 0.0,
    };

    /// Pemutar yang lengkap. Pemutarnya melebar seperlunya, supaya judul dan tombolnya muat di samping
    /// sampul.
    pub fn new(cover: f64, player: Size) -> Self {
        let width = player.width.max(beside_cover(cover) + MIN_CONTROLS);
        Self {
            cover,
            player: Size { width, ..player },
            ..Self::LARGEST
        }
    }

    /// Ukuran yang sama di tampilan lain.
    pub fn with_style(self, style: Option<PlayerStyle>) -> Self {
        Self { style, ..self }
    }

    /// Tinggi yang muat untuk semua isinya.
    pub fn height(self) -> f64 {
        let cover = self.cover + 2.0 * ART_INSET;
        let height = match self.style {
            Some(PlayerStyle::Full) => self.player.height.max(cover),
            Some(PlayerStyle::Buttons) => PLAY_BUTTON.height,
            Some(PlayerStyle::Around) => STACKED_BUTTONS.height.max(cover),
            None => 0.0,
        };
        height.max(self.least)
    }
}

/// Jarak judul dari tepi kiri pemutar.
fn beside_cover(cover: f64) -> f64 {
    cover + 2.0 * ART_INSET + COLUMN_GAP
}

/// Isi notch yang terbuka, dari kiri ke kanan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub player: Rect,
    pub calendar: Option<Rect>,
    pub mirror: Option<Rect>,
    /// Ukuran isi kolom pemutarnya.
    pub sizes: Sizes,
}

impl Columns {
    /// `sizes` dipilih pengguna. Di samping kalender atau cermin, pemutarnya setinggi keduanya.
    pub fn new(notch: Size, sizes: Sizes, calendar: bool, mirror: bool) -> Self {
        let sizes = if calendar || mirror {
            let style = sizes.style.map(|style| match style {
                // Di kolom yang sempit tidak ada tempat untuk lirik yang diapit.
                PlayerStyle::Around => PlayerStyle::Full,
                style => style,
            });
            Sizes {
                style,
                least: BODY_HEIGHT,
                ..Sizes::LARGEST
            }
        } else {
            sizes
        };
        let mut player = Header::new(notch).body;
        player.height = sizes.height();
        let (gap, calendar_width, side) = COLUMNS[usize::from(calendar && mirror)];
        let mut take = |shown: bool, width: f64, height: f64| {
            shown.then(|| {
                player.width -= width;
                let y = player.y + (player.height - height) / 2.0;
                let column = Rect::new(player.x + player.width, y, width, height);
                player.width -= gap;
                column
            })
        };
        let mirror = take(mirror, side, side);
        let calendar = take(calendar, calendar_width, BODY_HEIGHT);
        Self {
            player,
            calendar,
            mirror,
            sizes,
        }
    }

    /// Isi pemutarnya.
    pub fn parts(self) -> Player {
        Player::new(self.player, self.sizes)
    }

    /// Kalender atau cermin tampil di samping pemutarnya.
    fn is_shared(self) -> bool {
        self.calendar.is_some() || self.mirror.is_some()
    }

    /// Tempat lirik di samping isi yang lain, tanpa tingginya. `None` bila liriknya di bawah
    /// semuanya.
    pub(super) fn lyrics(self) -> Option<Rect> {
        match self.sizes.style {
            Some(PlayerStyle::Around) => Some(self.parts().between),
            // Menggantikan pemutarnya.
            None if self.is_shared() => Some(self.player),
            _ => None,
        }
    }

    /// Lebar tempat liriknya.
    pub fn lyrics_width(self) -> f64 {
        self.lyrics().map_or(OPEN_LYRICS_WIDTH, |area| area.width)
    }

    /// Tempat pesan pengganti pemutar.
    pub fn message(self) -> Rect {
        let height = if self.is_shared() {
            BODY_HEIGHT
        } else {
            MESSAGE_HEIGHT
        };
        Rect {
            y: self.player.y + (height - MESSAGE_HEIGHT) / 2.0,
            height: MESSAGE_HEIGHT,
            ..self.player
        }
    }
}

/// Kotak AirDrop dan rak file di kanannya.
pub fn shelf(notch: Size) -> [Rect; 2] {
    let body = Header::new(notch).body;
    let left = body.height + SHELF_GAP;
    [
        Rect::new(body.x, body.y, body.height, body.height),
        Rect::new(body.x + left, body.y, body.width - left, body.height),
    ]
}

/// Isi pemutar. Letaknya hanya bergantung pada kolom dan ukurannya. Di pemutar yang pendek, tombolnya
/// berada di samping judul, dan waktunya di samping slider posisi. Yang tidak tampil tempatnya kosong.
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    pub art: Rect,
    /// Tempat judul sampai tombolnya, di samping sampul.
    pub beside: Rect,
    pub title: Rect,
    pub artist: Rect,
    pub scrubber: Rect,
    pub elapsed: Rect,
    pub total: Rect,
    /// Tempat lirik yang diapit sampul dan tombolnya.
    between: Rect,
    /// Tempat deretan tombol.
    buttons: Rect,
    arrangement: Arrangement,
}

/// Susunan tombol pemutar di tempatnya.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Arrangement {
    /// Satu deret di tengah.
    #[default]
    Centered,
    /// Satu deret di tepi kanan, di samping judul.
    Right,
    /// Tiga tombol di tengah, lalu dua tombol paling pinggir di bawahnya.
    Stacked,
}

/// Selalu di batas poin, supaya tepi sampulnya tajam.
fn centered(room: f64, size: f64) -> f64 {
    ((room - size) / 2.0).floor()
}

impl Player {
    pub fn new(column: Rect, sizes: Sizes) -> Self {
        match sizes.style {
            Some(PlayerStyle::Full) => Self::full(column, sizes),
            Some(PlayerStyle::Buttons) => Self::only_buttons(column),
            Some(PlayerStyle::Around) => Self::around(column, sizes),
            None => Self::default(),
        }
    }

    /// Sederet tombol di tengah kolomnya.
    fn only_buttons(column: Rect) -> Self {
        let (width, height) = (COMPACT_BUTTONS.min(column.width), PLAY_BUTTON.height);
        let row = Rect::new(
            column.x + centered(column.width, width),
            column.y + centered(column.height, height),
            width,
            height,
        );
        Self {
            beside: row,
            buttons: row,
            ..Self::default()
        }
    }

    /// Sampul di tepi kiri dan tombol di tepi kanan, dengan tempat untuk lirik di antaranya.
    fn around(column: Rect, Sizes { cover, .. }: Sizes) -> Self {
        let Size { width, height } = STACKED_BUTTONS;
        let (left, edge) = (column.x + beside_cover(cover), column.x + column.width);
        let beside = Rect::new(
            edge - width,
            column.y + centered(column.height, height),
            width,
            height,
        );
        Self {
            art: Rect::new(
                column.x + ART_INSET,
                column.y + centered(column.height, cover),
                cover,
                cover,
            ),
            beside,
            between: Rect::new(left, column.y, beside.x - COLUMN_GAP - left, 0.0),
            buttons: beside,
            arrangement: Arrangement::Stacked,
            ..Self::default()
        }
    }

    /// Di tengah kolomnya, dan sampulnya sejajar dengan tengah pemutarnya.
    fn full(column: Rect, sizes: Sizes) -> Self {
        let Sizes { cover, player, .. } = sizes;
        let whole = player.width.min(column.width);
        let x = column.x + centered(column.width, whole);
        let edge = x + whole;
        let left = x + beside_cover(cover);
        let (width, height) = (edge - left, player.height);
        let art_y = column.y + centered(column.height, cover);
        let art = Rect::new(x + ART_INSET, art_y, cover, cover);
        let top = column.y + centered(column.height, height);
        let beside = Rect::new(left, top, width, height);
        let buttons = PLAY_BUTTON.height;
        if height < FULL_PLAYER {
            // Jarak yang sama di atas, di antara, dan di bawah kedua barisnya.
            let gap = (height - buttons - SCRUBBER_HEIGHT) / 3.0;
            let row = top + gap;
            let title = row + buttons / 2.0 - TITLE_HEIGHT;
            let low = row + buttons + gap;
            let words = width - COMPACT_BUTTONS - COLUMN_GAP;
            let line = |x, width| Rect::new(x, low, width, SCRUBBER_HEIGHT);
            return Self {
                art,
                beside,
                title: Rect::new(left, title, words, TITLE_HEIGHT),
                artist: Rect::new(left, title + TITLE_HEIGHT, words, TITLE_HEIGHT),
                scrubber: line(left + TIME_WIDTH, width - 2.0 * TIME_WIDTH),
                elapsed: line(left, TIME_WIDTH),
                total: line(edge - TIME_WIDTH, TIME_WIDTH),
                buttons: Rect::new(edge - COMPACT_BUTTONS, row, COMPACT_BUTTONS, buttons),
                arrangement: Arrangement::Right,
                ..Self::default()
            };
        }
        // Yang menyusut hanya jarak di antara isinya.
        let loose = (height - PACKED_PLAYER) / (BODY_HEIGHT - PACKED_PLAYER);
        let title = top + 10.0 * loose;
        let scrubber = title + 2.0 * TITLE_HEIGHT + 9.0 * loose;
        let times = scrubber + SCRUBBER_HEIGHT + 2.0;
        let low = top + height - 4.0 * loose - buttons;
        Self {
            art,
            beside,
            title: Rect::new(left, title, width, TITLE_HEIGHT),
            artist: Rect::new(left, title + TITLE_HEIGHT, width, TITLE_HEIGHT),
            scrubber: Rect::new(left, scrubber, width, SCRUBBER_HEIGHT),
            elapsed: Rect::new(left, times, 60.0, SCRUBBER_HEIGHT),
            total: Rect::new(edge - 60.0, times, 60.0, SCRUBBER_HEIGHT),
            buttons: Rect::new(left, low, width, buttons),
            ..Self::default()
        }
    }

    /// Ada judul, artis, dan slider posisinya.
    pub fn has_titles(self) -> bool {
        self.title.width > 0.0
    }

    /// Latar di belakang judul sampai tombolnya, atau hanya di belakang tombolnya bila tidak ada
    /// judul, untuk tema yang hanya gelap di belakang objeknya. `controls` adalah hasil `controls`.
    pub fn pad(self, (controls, places): ([Control; 5], [Rect; 5])) -> Rect {
        let buttons = controls.into_iter().zip(places);
        let buttons = buttons.filter(|(control, _)| *control != Control::Empty);
        let buttons = buttons.map(|(_, place)| place).reduce(Rect::union);
        let area = buttons.filter(|_| !self.has_titles());
        area.unwrap_or(self.beside).grown(PAD_MARGIN)
    }

    /// Apakah deretan tombol dengan ukuran itu muat di tempatnya.
    pub fn fits(self, sizes: &[Size]) -> bool {
        let widths: f64 = sizes.iter().map(|size| size.width + SLOT_GAP).sum();
        widths - SLOT_GAP <= self.buttons.width
    }

    /// Deretan tombol dengan ukuran masing-masing: di tengah kolomnya, atau di tepi kanan pemutar
    /// yang ringkas.
    pub fn slots<const N: usize>(self, sizes: [Size; N]) -> [Rect; N] {
        let widths: f64 = sizes.iter().map(|size| size.width).sum();
        let total = widths + SLOT_GAP * (N as f64 - 1.0);
        let rest = self.buttons.width - total;
        let is_right = self.arrangement == Arrangement::Right;
        let mut x = self.buttons.x + if is_right { rest } else { rest / 2.0 };
        let middle = self.buttons.y + self.buttons.height / 2.0;
        sizes.map(|Size { width, height }| {
            let rect = Rect::new(x, middle - height / 2.0, width, height);
            x += width + SLOT_GAP;
            rect
        })
    }
}

impl Player {
    /// Tombol pilihan pengguna beserta letaknya. Di kolom yang sempit, tombol paling pinggir menjadi
    /// kosong.
    pub fn controls(
        self,
        mut controls: [Control; 5],
        volume_open: bool,
    ) -> ([Control; 5], [Rect; 5]) {
        let size = |control| match control {
            Control::PlayPause => PLAY_BUTTON,
            Control::Volume if volume_open => OPEN_VOLUME,
            _ => BUTTON,
        };
        if self.arrangement == Arrangement::Stacked {
            return self.stacked(controls, size);
        }
        if !self.fits(&controls.map(size)) {
            for edge in [0, 4] {
                if controls[edge] != Control::Volume {
                    controls[edge] = Control::Empty;
                }
            }
        }
        (controls, self.slots(controls.map(size)))
    }

    /// Tiga tombol di tengah, lalu dua tombol paling pinggir di bawahnya. Selama slider volumenya
    /// terbuka, tombol yang tidak muat di sampingnya menjadi kosong.
    fn stacked(
        self,
        mut controls: [Control; 5],
        size: impl Fn(Control) -> Size,
    ) -> ([Control; 5], [Rect; 5]) {
        let Rect { x, y, width, .. } = self.buttons;
        let (high, low) = (PLAY_BUTTON.height, BUTTON.height);
        let sizes = controls.map(size);
        let total = |slots: &[usize]| {
            let widths = slots.iter().map(|slot| sizes[*slot].width + SLOT_GAP);
            widths.sum::<f64>() - SLOT_GAP
        };
        let mut rects = [Rect::default(); 5];
        for (mut slots, top, height) in [
            (vec![1, 2, 3], y, high),
            (vec![0, 4], y + high + SLOT_GAP, low),
        ] {
            while total(&slots) > width && slots.len() > 1 {
                // Yang paling jauh dari tombol volumenya.
                let is_first = controls[slots[0]] == Control::Volume;
                let extra = if is_first { slots.len() - 1 } else { 0 };
                controls[slots.remove(extra)] = Control::Empty;
            }
            let mut left = x + (width - total(&slots)) / 2.0;
            for slot in slots {
                let Size { width, height: own } = sizes[slot];
                rects[slot] = Rect::new(left, top + (height - own) / 2.0, width, own);
                left += width + SLOT_GAP;
            }
        }
        (controls, rects)
    }
}

/// Latar di belakang sederet tombol, untuk tema yang hanya gelap di belakang objeknya. `None` bila
/// tidak ada tombolnya.
pub fn pad(buttons: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    let whole = buttons.into_iter().reduce(Rect::union)?;
    // Ikonnya jauh lebih kecil daripada tombolnya, jadi atas dan bawahnya tidak butuh jarak lagi.
    let height = whole.height.max(HEADER_BUTTON);
    Some(Rect {
        x: whole.x - PAD_MARGIN,
        y: whole.y - (height - whole.height) / 2.0,
        width: whole.width + 2.0 * PAD_MARGIN,
        height,
    })
}

/// Ukuran tombol pemutar yang slider volumenya sedang terbuka.
pub const OPEN_VOLUME: Size = Size::new(HEADER_BUTTON + VOLUME_WIDTH + SLOT_GAP, HEADER_BUTTON);

/// Lebar lima tombol di samping judul, termasuk slider volume yang terbuka.
const COMPACT_BUTTONS: f64 =
    3.0 * BUTTON.width + PLAY_BUTTON.width + OPEN_VOLUME.width + 4.0 * SLOT_GAP;

/// Tempat lima tombol dalam dua deret. Slider volume yang terbuka muat di samping tombol putar.
const STACKED_BUTTONS: Size = Size::new(
    OPEN_VOLUME.width + SLOT_GAP + PLAY_BUTTON.width,
    PLAY_BUTTON.height + SLOT_GAP + BUTTON.height,
);

/// Membagi tempat tombol volume menjadi tombolnya dan slider di kanannya.
pub fn split_volume(slot: Rect) -> (Rect, Rect) {
    let button = Rect::new(slot.x, slot.y, slot.height, slot.height);
    let middle = slot.y + slot.height / 2.0;
    let slider = Rect::new(
        slot.x + slot.width - VOLUME_WIDTH,
        middle - 7.0,
        VOLUME_WIDTH,
        14.0,
    );
    (button, slider)
}
