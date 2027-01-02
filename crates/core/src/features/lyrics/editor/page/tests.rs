use std::time::Duration;

use super::*;
use crate::components::painter::fake::Sketch;
use crate::features::lyrics::editor::{Mark, Row, Verse};
use crate::settings::{Color, Language};
use crate::utils::drawing::Paint;
use crate::utils::palette::{Palette, Theme};

const PLATFORM: Platform = Platform {
    stamp: "Ctrl+Enter",
    save: "Ctrl+S",
    title_bar: true,
};
/// Di macOS judul dan tombol tutupnya milik sistem.
const NATIVE: Platform = Platform {
    stamp: "⌘↩",
    save: "⌘S",
    title_bar: false,
};
const SIZES: [Size; 5] = [
    WINDOW,
    SMALLEST,
    Size::new(760.0, 470.0),
    Size::new(759.0, 600.0),
    Size::new(1_500.0, 1_000.0),
];
const LINES: usize = 40;

/// Empat puluh baris berjarak lima detik. Yang urutannya genap punya pinyin.
fn shown() -> Shown {
    let verse = |index: usize| Verse {
        time: Some(index as i64 * 5_000),
        text: format!("Baris {index}"),
        pinyin: index.is_multiple_of(2).then(|| format!("Pinyin {index}")),
        is_shown: true,
        is_early: false,
    };
    let row = |index| Row {
        title: format!("Lagu {index}"),
        details: "3:00, LRCLIB, Artis".into(),
    };
    Shown {
        song: "Judul — Artis".into(),
        duration: "(3:00)".into(),
        opened: "hasil dari LRCLIB, belum disimpan".into(),
        mark: Mark::Unsaved,
        status: "40 baris".into(),
        search_status: "12 hasil".into(),
        results: (0..30).map(row).collect(),
        verses: (0..LINES).map(verse).collect(),
        position: "0:12.3".into(),
        playing: true,
        has_song: true,
        is_current: true,
        is_edited: true,
        can_undo: true,
        can_redo: true,
        ..Shown::default()
    }
}

/// Halaman yang dipakai seperti di platformnya.
struct Bench {
    page: Page,
    shown: Shown,
    now: Instant,
}

impl Bench {
    fn new(size: Size) -> Self {
        Self::with(size, Language::Indonesian)
    }

    fn with(size: Size, language: Language) -> Self {
        Self::on(PLATFORM, size, language)
    }

    fn on(platform: Platform, size: Size, language: Language) -> Self {
        let (now, shown) = (Instant::now(), shown());
        let ruler = Rc::new(Sketch::default());
        let mut page = Page::new(ruler, language.strings(), platform, shown.clone(), now);
        page.resize(size);
        let mut bench = Self { page, shown, now };
        bench.settle();
        bench
    }

    /// Menunggu semua gerakannya selesai.
    fn settle(&mut self) {
        self.page.advance(self.now);
        self.now += Duration::from_secs(5);
        self.page.advance(self.now);
        assert!(!self.page.advance(self.now), "sudah diam");
    }

    fn change(&mut self, change: impl FnOnce(&mut Shown)) {
        change(&mut self.shown);
        self.page.show(self.shown.clone());
        self.settle();
    }

    fn select(&mut self, index: Option<usize>) {
        self.change(|shown| shown.selected = index);
    }

    fn click(&mut self, point: Point) -> Option<Action> {
        self.page.press(point);
        self.page.release(point)
    }

    fn push(&mut self, action: Action) -> Option<Action> {
        let button = self.page.button(action);
        self.click(middle(button.unwrap_or_else(|| panic!("{action:?}"))))
    }

    /// Menggulir daftar liriknya.
    fn wheel(&mut self, change: f64) {
        let list = middle(self.page.viewport());
        self.page.wheel(list, change);
        self.settle();
    }

    /// Seluruh baris itu terlihat.
    fn is_visible(&self, index: usize) -> bool {
        let (line, list) = (self.page.line(index), self.page.viewport());
        line.y >= list.y - 0.5 && line.y + line.height <= list.y + list.height + 0.5
    }

    fn draw(&self) -> Vec<(String, Rect, Paint)> {
        let sketch = Sketch::default();
        let theme = Theme {
            dark: true,
            accent: Color(0, 120, 212),
        };
        self.page.draw(&sketch, &Palette::new(theme));
        sketch.texts.into_inner()
    }

    fn draws(&self, text: &str) -> bool {
        self.draw().iter().any(|(drawn, ..)| drawn == text)
    }
}

fn middle(area: Rect) -> Point {
    Point::new(area.x + area.width / 2.0, area.y + area.height / 2.0)
}

fn assert_apart(areas: &[Rect], inside: Rect) {
    for (index, area) in areas.iter().enumerate() {
        let (right, bottom) = (area.x + area.width, area.y + area.height);
        let fits = area.x >= inside.x
            && area.y >= inside.y
            && right <= inside.x + inside.width + 0.01
            && bottom <= inside.y + inside.height + 0.01;
        assert!(fits, "{area:?} di {inside:?}");
        for other in &areas[index + 1..] {
            let apart = right <= other.x
                || other.x + other.width <= area.x
                || bottom <= other.y
                || other.y + other.height <= area.y;
            assert!(apart, "{area:?} {other:?}");
        }
    }
}

#[test]
fn nothing_overlaps_at_any_size() {
    let platforms = [PLATFORM, NATIVE].into_iter();
    let languages = platforms.flat_map(|one| Language::ALL.map(|language| (one, language)));
    for (platform, language) in languages {
        for size in SIZES {
            for tab in [Tab::Lyrics, Tab::Search] {
                let mut bench = Bench::on(platform, size, language);
                bench.page.open(tab);
                let window = Rect::new(0.0, 0.0, size.width, size.height);
                assert_apart(&bench.page.areas(), window);
                if tab == Tab::Search && size.width < 760.0 {
                    continue;
                }
                let list = bench.page.viewport();
                assert!(list.height > 150.0, "{size:?} {list:?}");
                for index in [0, 1, LINES - 1] {
                    bench.select(Some(index));
                    assert_apart(&bench.page.areas(), window);
                    let line = bench.page.line(index);
                    assert_apart(&[line], list);
                    assert_apart(&bench.page.card_areas(), line);
                    assert_apart(&[bench.page.field(Field::Line).unwrap()], line);
                }
            }
        }
    }
}

#[test]
fn a_native_title_bar_is_not_drawn_again() {
    for size in [WINDOW, SMALLEST] {
        let ours = Bench::new(size);
        let mut native = Bench::on(NATIVE, size, Language::Indonesian);
        let title = Language::Indonesian.strings().editor_title;
        assert!(ours.draws(title) && !native.draws(title));
        for x in [200.0, size.width - 20.0] {
            let point = Point::new(x, 4.0);
            assert_eq!(native.click(point), None);
            assert!(!native.page.is_title_bar(point));
        }
        // Tempatnya dipakai liriknya.
        let taller = native.page.viewport().height - ours.page.viewport().height;
        assert!(taller > 20.0, "{taller}");
    }
}

/// Misalnya sebentar saat jendelanya baru dibuat.
#[test]
fn a_window_without_room_is_harmless() {
    for size in [
        Size::ZERO,
        Size::new(100.0, 90.0),
        Size::new(800.0, 60.0),
        Size::new(10.0, 900.0),
    ] {
        let mut bench = Bench::new(size);
        bench.select(Some(30));
        bench.wheel(50.0);
        bench.draw();
        bench.page.resize(WINDOW);
        assert!(bench.is_visible(30), "{size:?}");
    }
}

#[test]
fn every_button_answers_to_a_click() {
    for size in [WINDOW, SMALLEST] {
        let mut bench = Bench::new(size);
        bench.select(Some(1));
        let fixed = [
            Action::Revert,
            Action::PlayPause,
            Action::ShiftAll(-500),
            Action::ShiftAll(-100),
            Action::ShiftAll(100),
            Action::ShiftAll(500),
            Action::Undo,
            Action::Redo,
            Action::Paste,
            Action::Copy,
            Action::Refetch,
            Action::Save,
        ];
        let of_line = [
            Action::PlayFrom(1),
            Action::ShiftLine(-100),
            Action::ShiftLine(100),
            Action::Stamp,
            Action::Add,
            Action::Delete,
        ];
        for action in fixed.into_iter().chain(of_line) {
            assert_eq!(bench.push(action), Some(action));
        }
        bench.page.open(Tab::Search);
        assert_eq!(bench.push(Action::Search), Some(Action::Search));
        let close = middle(bench.page.close_button().unwrap());
        assert_eq!(bench.click(close), Some(Action::Close));
        assert!(!bench.page.is_title_bar(close));
        assert!(bench.page.is_title_bar(Point::new(200.0, 10.0)));
    }
}

#[test]
fn useless_buttons_do_nothing() {
    let mut bench = Bench::new(WINDOW);
    bench.change(|shown| {
        *shown = Shown {
            verses: Rc::clone(&shown.verses),
            has_song: true,
            ..Shown::default()
        };
    });
    for action in [
        Action::PlayPause,
        Action::Undo,
        Action::Redo,
        Action::Refetch,
        Action::Save,
    ] {
        assert_eq!(bench.push(action), None, "{action:?}");
        assert!(!bench.page.is_enabled(action));
    }
    assert_eq!(bench.page.button(Action::Revert), None, "belum diubah");
    for action in [Action::ShiftAll(100), Action::Paste, Action::Copy] {
        assert_eq!(bench.push(action), Some(action));
    }
    bench.change(|shown| shown.verses = Rc::default());
    for action in [Action::ShiftAll(100), Action::Copy] {
        assert_eq!(bench.push(action), None, "{action:?}");
    }
}

#[test]
fn a_press_that_ends_elsewhere_does_nothing() {
    let mut bench = Bench::new(WINDOW);
    let [save, paste] = [Action::Save, Action::Paste].map(|action| bench.page.button(action));
    bench.page.press(middle(save.unwrap()));
    assert_eq!(bench.page.release(middle(paste.unwrap())), None);
}

/// Yang dikeluhkan pengguna: tidak jelas mana yang digeser.
#[test]
fn what_a_shift_changes_is_written_next_to_it() {
    let mut bench = Bench::new(WINDOW);
    assert!(bench.draws("Semua baris") && !bench.draws("Baris ini"));
    bench.select(Some(2));
    bench.change(|shown| shown.shifted = -1_300);
    for text in ["Semua baris", "−1,3 dtk", "Baris ini"] {
        assert!(bench.draws(text), "{text}");
    }
    bench.change(|shown| shown.shifted = 0);
    assert!(bench.draws("0 dtk"));
}

#[test]
fn lines_show_their_time_pinyin_and_pauses() {
    let mut bench = Bench::new(WINDOW);
    bench.change(|shown| {
        let mut verses = shown.verses.to_vec();
        verses[1].time = Some(83_450);
        verses[2].time = None;
        verses[3].text.clear();
        shown.verses = verses.into();
    });
    for text in ["Baris 0", "Pinyin 0", "1:23.4", "--:--", "(jeda)"] {
        assert!(bench.draws(text), "{text}");
    }
    assert!(!bench.draws("Baris 39"), "di luar daftarnya");
}

#[test]
fn lines_are_selected_and_played_where_they_are_drawn() {
    let mut bench = Bench::new(WINDOW);
    let check = |bench: &mut Bench, index: usize| {
        let line = bench.page.line(index);
        let text = middle(line);
        assert_eq!(bench.click(text), Some(Action::Select(Some(index))));
        let time = Point::new(line.x + 30.0, text.y);
        assert_eq!(bench.click(time), Some(Action::PlayFrom(index)));
    };
    check(&mut bench, 0);
    check(&mut bench, 3);
    bench.wheel(600.0);
    assert!(!bench.is_visible(3));
    let visible = (0..LINES).find(|index| bench.is_visible(*index)).unwrap();
    check(&mut bench, visible + 2);

    let bar = bench.page.lines_bar().unwrap();
    bench.page.press(middle(bar));
    bench.page.moved(Point::new(0.0, 9_999.0));
    assert_eq!(bench.page.release(Point::new(0.0, 9_999.0)), None);
    bench.settle();
    check(&mut bench, LINES - 1);
}

#[test]
fn a_clicked_line_stays_under_the_mouse() {
    let mut bench = Bench::new(WINDOW);
    bench.select(Some(2));
    bench.wheel(260.0);
    // Yang paling atas pun tidak digeser menjauhi tepinya.
    let index = (0..LINES).find(|index| bench.is_visible(*index)).unwrap();
    let before = bench.page.line(index);
    bench.click(middle(before));
    bench.shown.selected = Some(index);
    bench.page.show(bench.shown.clone());
    assert_eq!(
        bench.page.line(index).y,
        before.y,
        "langsung, tanpa bergerak"
    );
    bench.settle();
    assert_eq!(bench.page.line(index).y, before.y);

    // Yang terpotong di bawah digulir sampai seluruh kartunya terlihat.
    let last = (0..LINES).rfind(|index| bench.is_visible(*index)).unwrap();
    bench.click(middle(bench.page.line(last)));
    bench.select(Some(last));
    assert!(bench.is_visible(last));
    assert!(bench.page.field(Field::Line).is_some());
}

#[test]
fn new_lines_do_not_move_the_ones_above() {
    let mut bench = Bench::new(WINDOW);
    bench.select(Some(5));
    let before = bench.page.line(4).y;
    bench.change(|shown| {
        let mut verses = shown.verses.to_vec();
        verses.insert(6, Verse::default());
        (shown.verses, shown.selected) = (verses.into(), Some(6));
    });
    assert_eq!(bench.page.line(4).y, before);
    assert!(bench.is_visible(6));
}

#[test]
fn the_list_follows_the_song_until_it_is_scrolled() {
    let mut bench = Bench::new(WINDOW);
    let sing = |bench: &mut Bench, index| bench.change(|shown| shown.current = Some(index));
    sing(&mut bench, 20);
    assert!(bench.is_visible(20) && bench.page.follow_button().is_none());
    bench.wheel(-9_999.0);
    sing(&mut bench, 21);
    assert!(!bench.is_visible(21));
    let button = bench.page.follow_button().unwrap();
    assert_eq!(bench.click(middle(button)), None);
    bench.settle();
    assert!(bench.is_visible(21));

    // Selama sebuah baris diedit, daftarnya diam.
    bench.select(Some(22));
    sing(&mut bench, 39);
    assert!(bench.is_visible(22) && !bench.is_visible(39));
    let button = bench.page.follow_button().unwrap();
    let action = bench.click(middle(button));
    assert_eq!(action, Some(Action::Select(None)));
    bench.select(None);
    assert!(bench.is_visible(39));
    bench.select(Some(38));
    sing(&mut bench, 0);
    bench.select(None);
    assert!(bench.is_visible(0), "selesai mengedit");
}

#[test]
fn other_lyrics_start_at_their_own_place() {
    let mut bench = Bench::new(WINDOW);
    bench.wheel(700.0);
    bench.change(|shown| shown.edition += 1);
    assert!(bench.is_visible(0));
    bench.change(|shown| shown.current = Some(30));
    bench.wheel(-9_999.0);
    bench.shown.edition += 1;
    bench.page.show(bench.shown.clone());
    bench.page.advance(bench.now);
    assert!(bench.is_visible(30), "langsung di baris yang dinyanyikan");
    let alpha = |bench: &Bench| {
        let drawn = bench.draw();
        let line = drawn.iter().find(|(text, ..)| text == "Baris 30");
        line.unwrap().2.alpha
    };
    assert!(alpha(&bench) < 0.1, "muncul perlahan");
    bench.settle();
    let usual = alpha(&bench);
    bench.change(|shown| shown.is_fetching = true);
    assert!(alpha(&bench) < 0.6 * usual, "yang lama meredup");
}

#[test]
fn the_text_box_hides_while_it_moves_or_is_out_of_sight() {
    let mut bench = Bench::new(WINDOW);
    assert_eq!(bench.page.field(Field::Line), None);
    bench.select(Some(3));
    let before = bench.page.field(Field::Line).unwrap();
    bench.page.wheel(middle(bench.page.viewport()), 40.0);
    assert_eq!(bench.page.field(Field::Line), None, "sedang bergerak");
    bench.settle();
    let after = bench.page.field(Field::Line).unwrap();
    assert_eq!(after.y, before.y - 40.0);
    bench.wheel(2_000.0);
    assert_eq!(bench.page.field(Field::Line), None);
    assert_eq!(bench.page.typed_in(), Some(Field::Line), "tetap diketik");
}

/// Platformnya menaruh kursor teks di huruf yang diklik.
#[test]
fn a_text_stays_in_place_when_its_line_is_chosen() {
    for size in SIZES {
        let mut bench = Bench::new(size);
        let left = bench.page.text_left();
        let drawn = bench.draw();
        let drawn = drawn.iter().find(|(text, ..)| text == "Baris 1");
        assert_eq!(drawn.unwrap().1.x, left);
        bench.select(Some(1));
        assert_eq!(bench.page.field(Field::Line).unwrap().x, left);
    }
}

#[test]
fn results_are_chosen_where_they_are_drawn() {
    let mut bench = Bench::new(WINDOW);
    let list = bench.page.results();
    let at = |y| Point::new(list.x + 20.0, list.y + y);
    assert_eq!(bench.click(at(50.0)), Some(Action::Choose(1)));
    bench.page.wheel(at(50.0), 84.0);
    assert_eq!(bench.click(at(50.0)), Some(Action::Choose(3)));
    let bar = bench.page.results_bar().unwrap();
    bench.page.press(middle(bar));
    bench.page.moved(Point::new(0.0, 9_999.0));
    assert_eq!(bench.page.release(Point::new(0.0, 9_999.0)), None);
    let bottom = at(list.height - 5.0);
    assert_eq!(bench.click(bottom), Some(Action::Choose(29)));
    bench.change(|shown| shown.results = shown.results[..2].into());
    assert_eq!(bench.click(at(50.0)), Some(Action::Choose(1)));
    assert_eq!(bench.click(at(100.0)), None, "di bawah daftarnya");
}

#[test]
fn a_narrow_window_shows_one_part_at_a_time() {
    let mut bench = Bench::new(SMALLEST);
    bench.select(Some(1));
    assert_eq!(bench.page.field(Field::Title), None);
    assert!(bench.page.field(Field::Line).is_some());
    let [lyrics, search] = bench.page.tabs().unwrap();
    assert_eq!(bench.click(middle(search)), None);
    assert!(bench.page.field(Field::Title).is_some());
    assert_eq!(bench.page.field(Field::Line), None);
    assert_eq!(bench.page.button(Action::ShiftAll(100)), None);
    assert_eq!(bench.page.typed_in(), Some(Field::Title));

    let list = bench.page.results();
    let first = Point::new(list.x + 20.0, list.y + 20.0);
    assert_eq!(bench.click(first), Some(Action::Choose(0)));
    assert!(
        bench.page.button(Action::ShiftAll(100)).is_some(),
        "kembali"
    );
    bench.click(middle(search));
    bench.click(middle(lyrics));
    assert!(bench.page.field(Field::Line).is_some());

    bench.page.resize(WINDOW);
    assert_eq!(bench.page.tabs(), None);
    assert!(bench.page.field(Field::Title).is_some());
    assert!(bench.page.button(Action::ShiftAll(100)).is_some());
}

#[test]
fn an_empty_editor_offers_to_write() {
    for size in [WINDOW, SMALLEST] {
        let mut bench = Bench::new(size);
        bench.change(|shown| shown.verses = Rc::default());
        assert!(bench.draws("Tulis Sendiri"));
        assert_eq!(bench.push(Action::Add), Some(Action::Add));
        bench.change(|shown| {
            (shown.verses, shown.selected) = ([Verse::default()].into(), Some(0));
        });
        assert_eq!(bench.page.typed_in(), Some(Field::Line), "langsung diketik");
        bench.change(|shown| {
            (shown.verses, shown.selected) = (Rc::default(), None);
            shown.has_song = false;
        });
        assert_eq!(bench.page.button(Action::Add), None, "tidak ada lagunya");
    }
}

#[test]
fn tab_visits_everything_usable_and_returns() {
    for (size, count) in [(WINDOW, 23), (SMALLEST, 21)] {
        let mut bench = Bench::new(size);
        bench.select(Some(1));
        let start = bench.page.focus;
        let mut visited = Vec::new();
        loop {
            visited.push(bench.page.focus);
            assert_eq!(bench.page.key(Key::Next), Reply::Handled);
            if bench.page.focus == start {
                break;
            }
            assert!(visited.len() < 50, "{visited:?}");
        }
        assert_eq!(visited.len(), count, "{visited:?}");
        bench.page.key(Key::Previous);
        assert_eq!(bench.page.focus, *visited.last().unwrap());
    }
}

#[test]
fn keys_press_the_chosen_button() {
    let mut bench = Bench::new(WINDOW);
    bench.select(Some(1));
    bench.page.focus = Stop::Button(Action::Stamp);
    assert_eq!(bench.page.key(Key::Enter), Reply::Does(Action::Stamp));
    bench.select(Some(2));
    assert_eq!(
        bench.page.key(Key::Space),
        Reply::Does(Action::Stamp),
        "berkali-kali"
    );
    bench.page.focus = Stop::Button(Action::PlayFrom(2));
    bench.select(Some(3));
    assert_eq!(
        bench.page.typed_in(),
        Some(Field::Line),
        "tombolnya sudah tidak ada"
    );

    bench.page.focus = Stop::Button(Action::Save);
    bench.change(|shown| shown.is_edited = false);
    assert_eq!(
        bench.page.key(Key::Enter),
        Reply::Handled,
        "sudah tersimpan"
    );
}

#[test]
fn typing_goes_to_the_text_boxes() {
    let mut bench = Bench::new(WINDOW);
    assert_eq!(bench.page.typed_in(), None);
    bench.select(Some(1));
    assert_eq!(bench.page.typed_in(), Some(Field::Line));
    for key in [Key::Enter, Key::Space, Key::Left, Key::Home] {
        assert_eq!(bench.page.key(key), Reply::Ignored);
    }
    bench.page.type_in(Field::Title);
    for key in [Key::Left, Key::Up, Key::Space] {
        assert_eq!(bench.page.key(key), Reply::Ignored);
    }
    assert_eq!(bench.page.key(Key::Enter), Reply::Does(Action::Search));
    bench.select(Some(2));
    assert_eq!(
        bench.page.typed_in(),
        Some(Field::Title),
        "masih mengetik judul"
    );
    bench.click(middle(bench.page.line(4)));
    bench.select(Some(4));
    assert_eq!(bench.page.typed_in(), Some(Field::Line));
    bench.select(None);
    assert_eq!(bench.page.typed_in(), None);
}

#[test]
fn arrows_walk_through_the_lines() {
    let mut bench = Bench::new(WINDOW);
    let select = |index| Reply::Does(Action::Select(index));
    bench.change(|shown| shown.current = Some(7));
    assert_eq!(
        bench.page.key(Key::Down),
        select(Some(7)),
        "yang dinyanyikan"
    );
    assert_eq!(bench.page.key(Key::End), select(Some(39)));
    assert_eq!(bench.page.key(Key::Space), Reply::Does(Action::PlayPause));
    bench.select(Some(38));
    assert_eq!(bench.page.key(Key::Down), select(Some(39)));
    bench.select(Some(39));
    assert!(bench.is_visible(39));
    assert_eq!(
        bench.page.key(Key::Down),
        Reply::Handled,
        "sudah yang terakhir"
    );
    assert_eq!(bench.page.key(Key::Up), select(Some(38)));
    assert_eq!(bench.page.key(Key::Escape), select(None));
    bench.select(None);
    assert_eq!(bench.page.key(Key::Escape), Reply::Handled);
    bench.change(|shown| (shown.verses, shown.current) = (Rc::default(), None));
    assert_eq!(bench.page.key(Key::Down), Reply::Handled);
}

#[test]
fn arrows_choose_results_and_keep_them_visible() {
    let mut bench = Bench::new(SMALLEST);
    bench.page.open(Tab::Search);
    let list = bench.page.results();
    bench.page.press(Point::new(list.x + 20.0, list.y + 20.0));
    for index in [0, 1, 2] {
        let choice = Reply::Does(Action::Choose(index));
        assert_eq!(bench.page.key(Key::Down), choice);
        bench.change(|shown| shown.chosen = Some(index));
    }
    assert_eq!(bench.page.key(Key::Up), Reply::Does(Action::Choose(1)));
    assert_eq!(bench.page.key(Key::End), Reply::Does(Action::Choose(29)));
    let bottom = Point::new(list.x + 20.0, list.y + list.height - 10.0);
    assert_eq!(bench.page.result_at(bottom), Some(29));
    assert_eq!(bench.page.key(Key::Home), Reply::Does(Action::Choose(0)));
    assert!(bench.page.button(Action::Search).is_some(), "masih di sini");
    // Dipilih lagi, misalnya setelah gagal diambil.
    for key in [Key::Enter, Key::Space] {
        bench.page.open(Tab::Search);
        bench.page.focus = Stop::Results;
        assert_eq!(bench.page.key(key), Reply::Does(Action::Choose(2)));
        assert!(bench.page.button(Action::Save).is_some(), "ke liriknya");
    }
}

#[test]
fn long_texts_stay_in_their_places() {
    for size in [WINDOW, SMALLEST] {
        for tab in [Tab::Lyrics, Tab::Search] {
            let mut bench = Bench::new(size);
            bench.page.open(tab);
            bench.change(|shown| {
                let long = "Tulisan yang sangat panjang ".repeat(8);
                shown.song.clone_from(&long);
                shown.status.clone_from(&long);
                shown.search_status.clone_from(&long);
                shown.opened.clone_from(&long);
                let mut verses = shown.verses.to_vec();
                (verses[0].text, verses[0].pinyin) = (long.clone(), Some(long.clone()));
                shown.verses = verses.into();
                shown.results = [Row {
                    title: long.clone(),
                    details: long,
                }]
                .into();
                shown.open = Some(0);
            });
            for (text, area, _) in bench.draw() {
                let right = area.x + area.width;
                assert!(right <= size.width - 10.0, "{text}: {area:?} di {size:?}");
            }
        }
    }
}

impl Page {
    /// Semua bagian yang bisa dipakai atau dibaca, selain yang di dalam daftar liriknya.
    fn areas(&self) -> Vec<Rect> {
        let Layout {
            tabs,
            search,
            lyrics,
            buttons,
            ..
        } = &self.layout;
        let mut areas: Vec<Rect> = buttons.iter().map(|button| button.area).collect();
        areas.extend(self.close_button());
        areas.extend(tabs.iter().flatten());
        if let Some(search) = search {
            areas.extend(search.frames);
            areas.extend([search.status, search.results]);
        }
        if let Some(lyrics) = lyrics {
            areas.extend([lyrics.song, lyrics.opened, lyrics.position]);
            areas.extend([lyrics.name, lyrics.total, lyrics.list, lyrics.status]);
        }
        areas
    }

    /// Bagian kartu baris yang sedang diedit, di tempatnya di jendela.
    fn card_areas(&self) -> Vec<Rect> {
        let card = self.card.as_ref().unwrap();
        let line = self.line(self.shown.selected.unwrap());
        let buttons = card.buttons.iter().map(|button| button.area);
        let areas = buttons.chain([card.frame, card.name]).chain(card.pinyin);
        let at = Point::new(line.x, line.y);
        areas.map(|area| layout::moved(area, at)).collect()
    }
}
