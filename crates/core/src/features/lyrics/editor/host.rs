//! Kerja sama `Draft` dan `Page` dengan jendela di platformnya: tiga kotak teks, papan klip, mouse,
//! dan keyboard.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use super::Draft;
use super::page::{Action, Field, Page, Platform, Reply};
use crate::components::Key;
use crate::components::painter::Ruler;
use crate::notch::geometry::Point;

/// Tombol keyboard menurut gunanya. Pintasannya memakai Ctrl di Windows, dan Command di macOS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Key(Key),
    Backspace,
    Stamp,
    Save,
    Undo,
    Redo,
    Copy,
    Paste,
}

/// Isi dan tampilan editornya.
pub struct Parts {
    pub draft: RefCell<Draft>,
    pub page: RefCell<Page>,
    /// Jarak mouse dari awal teks baris yang baru diklik.
    clicked: Cell<Option<f64>>,
}

impl Parts {
    pub fn new(mut draft: Draft, ruler: Rc<dyn Ruler>, platform: Platform) -> Self {
        let shown = draft.shown();
        let page = Page::new(ruler, draft.text, platform, shown, Instant::now());
        Self {
            draft: RefCell::new(draft),
            page: RefCell::new(page),
            clicked: Cell::default(),
        }
    }
}

/// Jendela editor di sebuah platform. Yang wajib hanya urusan dengan sistemnya; kelakuan editornya
/// sudah ada di sini. Sebagian kabar dari sistem datang selama `Parts` sedang diubah, dan kabar itu
/// tidak perlu ditangani lagi.
pub trait Host {
    fn parts(&self) -> &Parts;

    fn text(&self, field: Field) -> String;
    /// Mengganti isi kotaknya. Tidak dianggap ketikan.
    fn load(&self, field: Field, text: &str);
    /// Huruf yang dipilih di kotak itu, dalam satuan UTF-16.
    fn selection(&self, field: Field) -> Range<usize>;
    fn select(&self, field: Field, range: Range<usize>);
    /// Mengganti sebagian isinya, seperti diketik.
    fn replace(&self, field: Field, range: Range<usize>, text: &str);
    /// Huruf yang terdekat dengan `x`, yang dihitung dari awal teksnya.
    fn letter_at(&self, field: Field, x: f64) -> usize;
    /// Memindahkan keyboard ke kotak itu. `None` berarti ke jendelanya sendiri.
    fn focus(&self, field: Option<Field>);
    /// Isi papan klip. Kosong bila bukan teks.
    fn copied(&self) -> String;
    /// `false` bila gagal disalin.
    fn copy(&self, text: &str) -> bool;
    fn redraw(&self);

    // Isinya.

    /// Dipanggil tiap tick. Mengikuti lagu yang sedang diputar, kecuali masih ada perubahan yang
    /// belum disimpan.
    fn follow_song(&self, offset_ms: i64) {
        let opened = self.parts().draft.borrow_mut().follow(offset_ms);
        if let Some(track) = opened {
            self.load(Field::Title, &track.name);
            self.load(Field::Artist, &track.artist);
        }
        self.refresh();
    }

    /// Menampilkan keadaan terakhir, termasuk baris yang dipilih di kotak teksnya.
    fn refresh(&self) {
        let parts = self.parts();
        let latest = parts.draft.try_borrow_mut();
        let latest = latest.map(|mut draft| (draft.line_to_load(), draft.shown()));
        let Ok((line, shown)) = latest else {
            return;
        };
        let clicked = parts.clicked.take();
        if let Some((text, _)) = &line {
            self.load(Field::Line, text);
        }
        if self.change_page(|page| page.show(shown)) == Some(true) {
            self.follow_focus();
            self.redraw();
        }
        // Di macOS kotaknya baru punya kursor setelah menerima keyboard.
        if let Some((_, cursor)) = line {
            let cursor = clicked.map_or(cursor, |x| self.letter_at(Field::Line, x));
            self.select(Field::Line, cursor..cursor);
        }
    }

    /// Menjalankan yang diminta pengguna. Yang dikembalikan diurus pemanggilnya.
    fn perform(&self, action: Action) -> Option<Action> {
        let draft = &self.parts().draft;
        let rest = draft.borrow_mut().perform(action);
        let rest = match rest {
            Some(Action::Search) => {
                let [name, artist] = [Field::Title, Field::Artist].map(|field| self.text(field));
                draft.borrow_mut().search(&name, &artist);
                None
            }
            Some(Action::Paste) => {
                let text = self.copied();
                draft.borrow_mut().paste(&text);
                None
            }
            Some(Action::Copy) => {
                let text = draft.borrow().lrc();
                if self.copy(&text) {
                    draft.borrow_mut().did_copy();
                }
                None
            }
            rest => rest,
        };
        self.refresh();
        rest
    }

    /// Isinya tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    fn discard(&self) {
        self.parts().draft.borrow_mut().discard();
        self.refresh();
    }

    fn save(&self) {
        self.parts().draft.borrow_mut().save();
        self.refresh();
    }

    fn change_page<T>(&self, change: impl FnOnce(&mut Page) -> T) -> Option<T> {
        let page = self.parts().page.try_borrow_mut();
        page.ok().map(|mut page| change(&mut page))
    }

    // Mouse.

    fn mouse_down(&self, point: Point) {
        self.change_page(|page| page.press(point));
        self.follow_focus();
        self.redraw();
    }

    fn mouse_moved(&self, point: Point) {
        if self.change_page(|page| page.moved(point)) == Some(true) {
            self.redraw();
        }
    }

    fn mouse_up(&self, point: Point) -> Option<Action> {
        let (chosen, left) = self.change_page(|page| (page.release(point), page.text_left()))?;
        if let Some(Action::Select(Some(_))) = chosen {
            self.parts().clicked.set(Some(point.x - left));
        }
        let rest = chosen.and_then(|action| self.perform(action));
        self.follow_focus();
        self.redraw();
        rest
    }

    fn mouse_left(&self) {
        self.change_page(Page::left);
        self.redraw();
    }

    /// Menggulir daftar di bawah mouse. `change` positif menggulirnya ke bawah.
    fn wheel(&self, point: Point, change: f64) {
        self.change_page(|page| page.wheel(point, change));
        self.redraw();
    }

    // Keyboard.

    /// Pengguna baru saja mengetik di kotak itu.
    fn typed(&self, field: Field) {
        if field != Field::Line {
            return;
        }
        let text = self.text(field);
        if let Ok(mut draft) = self.parts().draft.try_borrow_mut() {
            draft.type_text(&text);
        }
        self.refresh();
    }

    /// Kotak itu dipilih pengguna lewat sistemnya, bukan lewat `mouse_down`.
    fn focused(&self, field: Field) {
        let is_new = self.change_page(|page| {
            let before = page.typed_in();
            page.type_in(field);
            before != page.typed_in()
        });
        if is_new == Some(true) {
            self.redraw();
        }
    }

    /// `false` berarti tombolnya untuk kotak teks yang sedang dipakai.
    fn press(&self, press: Press) -> (bool, Option<Action>) {
        match self.reply(press) {
            Reply::Ignored => (false, None),
            Reply::Handled => (true, None),
            Reply::Does(action) => {
                let is_enabled = self.parts().page.borrow().is_enabled(action);
                let action = is_enabled.then(|| self.perform(action));
                (true, action.flatten())
            }
        }
    }

    fn reply(&self, press: Press) -> Reply {
        let field = self.parts().page.borrow().typed_in();
        let is_searching = matches!(field, Some(Field::Title | Field::Artist));
        match press {
            Press::Stamp => Reply::Does(Action::Stamp),
            Press::Save => Reply::Does(Action::Save),
            Press::Key(Key::Enter) if field == Some(Field::Line) => {
                let chosen = self.selection(Field::Line);
                // Yang sedang dipilih digantikan oleh ganti barisnya.
                if !chosen.is_empty() {
                    self.replace(Field::Line, chosen.clone(), "");
                }
                Reply::Does(Action::Break(chosen.start))
            }
            Press::Key(key) => self.move_with(key),
            Press::Backspace if field == Some(Field::Line) => match self.selection(Field::Line) {
                Range { start: 0, end: 0 } => Reply::Does(Action::Join),
                _ => Reply::Ignored,
            },
            // Kotak pencarian punya riwayat dan salinannya sendiri.
            Press::Backspace => Reply::Ignored,
            _ if is_searching => Reply::Ignored,
            Press::Undo => Reply::Does(Action::Undo),
            Press::Redo => Reply::Does(Action::Redo),
            Press::Copy if field.is_some() => Reply::Ignored,
            Press::Copy => Reply::Does(Action::Copy),
            Press::Paste if field.is_some() => {
                self.paste_lines(&self.copied());
                Reply::Handled
            }
            Press::Paste => Reply::Does(Action::Paste),
        }
    }

    /// Beberapa baris sekaligus menjadi baris-baris baru di bawah yang sedang diedit.
    fn paste_lines(&self, text: &str) {
        let mut lines = text.lines().filter(|line| !line.trim().is_empty());
        match (lines.next(), lines.next()) {
            (Some(only), None) => self.replace(Field::Line, self.selection(Field::Line), only),
            (Some(_), Some(_)) => {
                self.parts().draft.borrow_mut().insert(text);
                self.refresh();
            }
            _ => {}
        }
    }

    /// Tab berpindah ke bagian lain, dan panah ke baris atau hasil lain.
    fn move_with(&self, key: Key) -> Reply {
        let moved = self.change_page(|page| {
            let before = page.typed_in();
            (page.key(key), before, page.typed_in())
        });
        let Some((reply, before, after)) = moved else {
            return Reply::Handled;
        };
        if before != after {
            self.follow_focus();
            // Kotak pencarian yang dicapai dengan Tab langsung bisa diketik ulang.
            if let Some(field) = after.filter(|field| *field != Field::Line) {
                let length = self.text(field).encode_utf16().count();
                self.select(field, 0..length);
            }
        }
        self.redraw();
        reply
    }

    /// Keyboard mengikuti bagian yang dipilih: salah satu kotak teks, atau jendelanya sendiri.
    fn follow_focus(&self) {
        let page = self.parts().page.try_borrow();
        if let Ok(field) = page.map(|page| page.typed_in()) {
            self.focus(field);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::painter::fake::Sketch;
    use crate::features::lyrics::editor::tests::{Desk, song};
    use crate::features::lyrics::lrc;
    use std::time::Duration;

    const LRC: &str = "[00:01.00]satu\ndua tiga\n[00:40.00]Selesai";
    const PLATFORM: Platform = Platform {
        stamp: "",
        save: "",
        title_bar: true,
    };
    /// Lebar satu huruf di baris lirik menurut `Sketch`.
    const LETTER: f64 = 15.0 * 0.55;

    /// Kotak teks dan papan klip tiruan.
    struct Window {
        desk: Desk,
        parts: Parts,
        texts: [RefCell<String>; 3],
        chosen: [RefCell<Range<usize>>; 3],
        focused: Cell<Option<Field>>,
        /// `None` berarti papan klipnya dipegang aplikasi lain.
        clipboard: RefCell<Option<String>>,
        redraws: Cell<usize>,
        now: Cell<Instant>,
    }

    fn index(field: Field) -> usize {
        field as usize
    }

    impl Host for Window {
        fn parts(&self) -> &Parts {
            &self.parts
        }

        fn text(&self, field: Field) -> String {
            self.texts[index(field)].borrow().clone()
        }

        fn load(&self, field: Field, text: &str) {
            self.texts[index(field)].replace(text.into());
            self.chosen[index(field)].replace(0..0);
        }

        fn selection(&self, field: Field) -> Range<usize> {
            self.chosen[index(field)].borrow().clone()
        }

        fn select(&self, field: Field, range: Range<usize>) {
            self.chosen[index(field)].replace(range);
        }

        fn replace(&self, field: Field, range: Range<usize>, text: &str) {
            let end = range.start + text.len();
            self.texts[index(field)]
                .borrow_mut()
                .replace_range(range, text);
            self.select(field, end..end);
            self.typed(field);
        }

        fn letter_at(&self, field: Field, x: f64) -> usize {
            let letter = (x / LETTER).round().max(0.0) as usize;
            letter.min(self.text(field).len())
        }

        fn focus(&self, field: Option<Field>) {
            self.focused.set(field);
        }

        fn copied(&self) -> String {
            self.clipboard.borrow().clone().unwrap_or_default()
        }

        fn copy(&self, text: &str) -> bool {
            let mut clipboard = self.clipboard.borrow_mut();
            clipboard.as_mut().map(|old| *old = text.into()).is_some()
        }

        fn redraw(&self) {
            self.redraws.set(self.redraws.get() + 1);
        }
    }

    impl Window {
        fn new() -> Self {
            Self::with(LRC)
        }

        /// Lagunya baru saja diputar, dan liriknya sudah tersimpan.
        fn with(lrc: &str) -> Self {
            let mut desk = Desk::new();
            lrc::save(&desk.folder, "a", lrc).unwrap();
            desk.sync.lock().unwrap().play(song("a"));
            let window = Self {
                parts: Parts::new(desk.take(), Rc::new(Sketch::default()), PLATFORM),
                desk,
                texts: Default::default(),
                chosen: [0..0, 0..0, 0..0].map(RefCell::new),
                focused: Cell::new(None),
                clipboard: RefCell::new(Some(String::new())),
                redraws: Cell::default(),
                now: Cell::new(Instant::now()),
            };
            window.follow_song(0);
            window
        }

        fn texts(&self) -> Vec<String> {
            let shown = self.parts.draft.borrow_mut().shown();
            let verses = shown.verses.iter();
            verses.map(|verse| verse.text.clone()).collect()
        }

        fn selected(&self) -> Option<usize> {
            self.parts.draft.borrow_mut().shown().selected
        }

        fn is_edited(&self) -> bool {
            self.parts.draft.borrow().is_edited()
        }

        fn click(&self, point: Point) -> Option<Action> {
            self.mouse_down(point);
            self.mouse_up(point)
        }

        /// Menggambar sampai daftarnya diam.
        fn settle(&self) {
            for _ in 0..3 {
                self.change_page(|page| page.advance(self.now.get()));
                self.now.set(self.now.get() + Duration::from_secs(5));
            }
        }

        /// Mengklik teks baris itu, sejauh `x` dari awal teksnya.
        fn choose(&self, index: usize, x: f64) {
            self.settle();
            let at = {
                let page = self.parts.page.borrow();
                Point::new(page.text_left() + x, page.line(index).y + 12.0)
            };
            assert_eq!(self.click(at), None);
        }

        fn push(&self, action: Action) -> Option<Action> {
            let button = self.parts.page.borrow().button(action).unwrap();
            self.click(Point::new(button.x + 4.0, button.y + 4.0))
        }

        fn caret(&self) -> Range<usize> {
            self.selection(Field::Line)
        }
    }

    const HANDLED: (bool, Option<Action>) = (true, None);
    const IGNORED: (bool, Option<Action>) = (false, None);

    #[test]
    fn the_song_fills_the_boxes() {
        let window = Window::new();
        assert_eq!(window.text(Field::Title), "Judul");
        assert_eq!(window.text(Field::Artist), "Artis");
        assert_eq!(window.texts(), ["satu", "dua tiga", "Selesai"]);
        assert_eq!(window.focused.get(), None, "belum ada baris yang dipilih");
        let before = window.redraws.get();
        window.follow_song(0);
        assert_eq!(window.redraws.get(), before, "tidak ada yang berubah");
    }

    #[test]
    fn a_chosen_line_can_be_typed_at_the_clicked_letter() {
        let window = Window::new();
        for (x, letter) in [(1.0, 0), (2.2 * LETTER, 2), (30.0 * LETTER, 7)] {
            window.choose(2, x);
            assert_eq!(window.text(Field::Line), "Selesai");
            assert_eq!(window.caret(), letter..letter);
            assert_eq!(window.focused.get(), Some(Field::Line));
            window.choose(0, 0.0);
        }
        let before = window.redraws.get();
        window.replace(Field::Line, 4..4, "x");
        assert!(window.redraws.get() > before);
        assert_eq!(window.texts()[0], "satux");
        window.follow_song(0);
        assert_eq!(window.caret(), 5..5, "kursornya tidak pindah");

        window.discard();
        assert_eq!(window.texts()[0], "satu");
        assert!(!window.is_edited());
    }

    #[test]
    fn enter_and_backspace_work_like_in_a_text_editor() {
        let window = Window::new();
        window.choose(2, 3.0 * LETTER);
        assert_eq!(window.press(Press::Backspace), IGNORED, "menghapus huruf");
        assert_eq!(window.press(Press::Key(Key::Enter)), HANDLED);
        assert_eq!(window.texts()[2..], ["Sel", "esai"]);
        assert_eq!(window.text(Field::Line), "esai");
        assert_eq!(window.caret(), 0..0);
        assert_eq!(window.press(Press::Backspace), HANDLED);
        assert_eq!(window.texts()[2..], ["Selesai"]);
        assert_eq!(window.caret(), 3..3);

        window.select(Field::Line, 1..4);
        window.press(Press::Key(Key::Enter));
        assert_eq!(window.texts()[2..], ["S", "sai"], "yang dipilih diganti");
        for _ in 0..4 {
            assert_eq!(window.press(Press::Undo), HANDLED);
        }
        assert_eq!(window.text(Field::Line), "Selesai");
        assert!(!window.is_edited());
        window.press(Press::Redo);
        assert_eq!(window.texts()[2..], ["Sel", "esai"]);
    }

    #[test]
    fn arrows_and_escape_walk_through_the_lines() {
        let window = Window::new();
        window.choose(0, 0.0);
        assert_eq!(window.press(Press::Key(Key::Down)), HANDLED);
        assert_eq!(window.text(Field::Line), "dua tiga");
        assert_eq!(window.caret(), 8..8, "di akhir barisnya");
        assert_eq!(window.press(Press::Key(Key::Left)), IGNORED);
        assert_eq!(window.press(Press::Key(Key::Escape)), HANDLED);
        assert_eq!((window.selected(), window.focused.get()), (None, None));
    }

    #[test]
    fn lines_are_stamped_one_after_another_and_saved() {
        let window = Window::new();
        window.choose(1, 0.0);
        assert_eq!(window.press(Press::Stamp), HANDLED);
        assert_eq!(window.selected(), Some(2));
        assert_eq!(window.text(Field::Line), "Selesai");
        assert_eq!(window.focused.get(), Some(Field::Line));
        assert_eq!(window.press(Press::Save), HANDLED);
        assert!(!window.is_edited());
        assert_eq!(window.press(Press::Save), HANDLED, "sudah tersimpan");
        let saved = lrc::saved(&window.desk.folder, "a").unwrap();
        assert!(lrc::rows(&saved).iter().all(|(time, _)| time.is_some()));

        window.replace(Field::Line, 0..0, "x");
        window.save();
        assert!(!window.is_edited());
    }

    #[test]
    fn pasting_into_a_line_keeps_what_surrounds_it() {
        let window = Window::new();
        let paste = |text: &str| {
            window.clipboard.replace(Some(text.into()));
            assert_eq!(window.press(Press::Paste), HANDLED);
        };
        window.choose(2, 0.0);
        window.select(Field::Line, 3..7);
        paste("x y\r\n");
        assert_eq!(window.texts()[2..], ["Selx y"]);
        paste("satu\r\n\r\n[00:50.00]dua\r\n");
        assert_eq!(window.texts()[2..], ["Selx y", "satu", "dua"]);
        assert_eq!(window.text(Field::Line), "dua");
        paste(" \n");
        assert_eq!(window.texts().len(), 5);
        assert_eq!(window.press(Press::Copy), IGNORED, "milik kotaknya");
    }

    #[test]
    fn without_a_line_everything_is_copied_and_pasted() {
        let window = Window::new();
        let status = || window.parts.draft.borrow_mut().shown().status;
        window.clipboard.replace(None);
        let before = status();
        assert_eq!(window.press(Press::Copy), HANDLED);
        assert_eq!(status(), before, "papan klipnya tidak bisa dipakai");
        window.clipboard.replace(Some(String::new()));
        window.press(Press::Copy);
        assert_ne!(status(), before);
        assert!(window.copied().contains("dua tiga"));

        window.clipboard.replace(Some("[00:01.00]baru".into()));
        assert_eq!(window.press(Press::Paste), HANDLED);
        assert_eq!(window.texts(), ["baru"]);
    }

    #[test]
    fn the_search_boxes_keep_their_own_keys() {
        let window = Window::new();
        window.change_page(|page| page.type_in(Field::Title));
        window.select(Field::Title, 2..2);
        for press in [
            Press::Undo,
            Press::Redo,
            Press::Copy,
            Press::Paste,
            Press::Backspace,
            Press::Key(Key::Left),
        ] {
            assert_eq!(window.press(press), IGNORED, "{press:?}");
        }
        assert_eq!(window.press(Press::Key(Key::Next)), HANDLED);
        assert_eq!(window.focused.get(), Some(Field::Artist));
        assert_eq!(window.selection(Field::Artist), 0..5, "siap diganti");
        window.press(Press::Key(Key::Next));
        assert_eq!(window.focused.get(), None, "tombol Cari");
        window.press(Press::Key(Key::Previous));
        assert_eq!(window.focused.get(), Some(Field::Artist));
    }

    #[test]
    fn buttons_keep_the_keyboard_in_the_line() {
        let window = Window::new();
        window.choose(0, 2.0 * LETTER);
        assert_eq!(window.push(Action::ShiftAll(500)), None);
        assert_eq!(window.push(Action::ShiftLine(-100)), None);
        let times = window.parts.draft.borrow_mut().shown().verses;
        assert_eq!(times[0].time, Some(1_400));
        assert_eq!(times[2].time, Some(40_500));
        assert_eq!(window.focused.get(), Some(Field::Line));
        assert_eq!(window.caret(), 2..2);
        // Yang tidak bisa diurus editornya sendiri.
        assert_eq!(window.push(Action::Refetch), Some(Action::Refetch));
    }

    /// macOS mengabarkannya di setiap tick.
    #[test]
    fn a_box_chosen_by_the_system_is_redrawn_once() {
        let window = Window::new();
        let before = window.redraws.get();
        window.focused(Field::Title);
        assert!(window.redraws.get() > before);
        let typed_in = window.parts.page.borrow().typed_in();
        assert_eq!(typed_in, Some(Field::Title));
        let before = window.redraws.get();
        window.focused(Field::Title);
        assert_eq!(window.redraws.get(), before);
    }

    #[test]
    fn hovering_redraws_only_what_changes() {
        let window = Window::new();
        let button = window.parts.page.borrow().button(Action::Save).unwrap();
        window.mouse_moved(Point::new(button.x + 4.0, button.y + 4.0));
        let before = window.redraws.get();
        window.mouse_moved(Point::new(button.x + 6.0, button.y + 4.0));
        assert_eq!(window.redraws.get(), before);
        window.mouse_moved(Point::new(button.x + 6.0, button.y - 400.0));
        assert!(window.redraws.get() > before);
    }
}
