//! Jendela editor lirik: mencari lirik lagu yang sedang diputar di semua layanan, lalu memilih salah
//! satu hasilnya atau mengeditnya sendiri.
//!
//! Cara kerjanya ada di `Draft`, dan yang digambar di `Page`, keduanya di `core`. File ini memasang
//! ketiga kotak teksnya, dan meneruskan mouse serta keyboard ke sana.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use notch_tail_core::features::lyrics::editor::page::{
    Action, Field, Hints, Page, Reply, SMALLEST, WINDOW,
};
use notch_tail_core::features::lyrics::editor::{Draft, next_line};
use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::music::sync::{self, Lyrics};
use notch_tail_core::notch::geometry::{Rect, Size};
use notch_tail_core::strings::Strings;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ValidateRect};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::components;
use crate::components::brush::Brush;
use crate::components::frame::{Frame, Kind};
use crate::components::text_box::TextBox;
use crate::features::music::{Command, Playback};
use crate::utils::drawing::Writer;
use crate::utils::palette::Palette;
use crate::utils::theme;
use crate::utils::window::{self, Handler, WHEEL_STEP, is_down};

const HINTS: Hints = Hints {
    stamp: "Ctrl+Enter",
    save: "Ctrl+S",
};
/// Ukuran huruf di kotak teksnya, dalam poin.
const TEXT_SIZE: f64 = 13.0;
const LYRICS_SIZE: f64 = 14.0;
/// Jarak pertanyaannya dari tepi atas jendela, dalam poin.
const QUESTION_TOP: f64 = 60.0;

pub struct Editor {
    frame: Frame,
    /// Judul, artis, dan liriknya, dengan urutan yang sama dengan `Field::ALL`.
    boxes: [TextBox; 3],
    writer: Writer,
    page: RefCell<Page>,
    draft: RefCell<Draft>,
    palette: Cell<Palette>,
    /// Ukuran jendela saat isinya terakhir disusun.
    arranged: Cell<Option<(Size, f64)>>,
    /// Ada huruf baru, yang mungkin butuh font lain.
    has_typed: Cell<bool>,
}

impl Editor {
    /// Jendelanya belum tampil.
    pub fn new(
        text: &'static Strings,
        sync: Arc<Mutex<sync::State>>,
        commands: Sender<Command>,
        cache_dir: PathBuf,
        handler: Handler,
    ) -> Result<Self> {
        let kind = Kind {
            usual: WINDOW,
            smallest: SMALLEST,
            has_children: true,
            on_top: false,
        };
        let frame = Frame::new(kind, handler)?;
        frame.set_title(text.editor_title);
        let theme = theme::read();
        frame.color(theme);
        let parent = frame.handle();
        let writer = Writer::new()?;
        let draft = Draft::new(text, sync, commands, cache_dir);
        let page = Page::new(&writer, text, HINTS, draft.shown("", None));
        let editor = Self {
            boxes: [
                TextBox::new(parent, false)?,
                TextBox::new(parent, false)?,
                TextBox::new(parent, true)?,
            ],
            frame,
            writer,
            page: RefCell::new(page),
            draft: RefCell::new(draft),
            palette: Cell::new(Palette::new(theme)),
            arranged: Cell::default(),
            has_typed: Cell::default(),
        };
        editor.dress();
        Ok(editor)
    }

    pub fn is_open(&self) -> bool {
        self.frame.is_open()
    }

    /// Jendelanya, selama dipakai.
    pub fn in_use(&self) -> Option<HWND> {
        self.frame.in_use()
    }

    /// `notch` berisi layar notch dan batas bawahnya, supaya jendelanya tidak tertutup notch.
    pub fn open(&self, notch: Option<(RECT, i32)>) {
        if !self.is_open() {
            self.frame.place(notch);
        }
        self.draw();
        self.frame.show();
        self.boxes.iter().for_each(TextBox::appear);
        self.follow_focus();
    }

    pub fn close(&self) {
        self.frame.hide();
        self.page.borrow_mut().release_all();
    }

    /// Tempat pertanyaan tentang isi jendelanya, dalam piksel layar.
    pub fn question_place(&self) -> (i32, i32) {
        let (size, pixels) = self.frame.inside().unwrap_or((WINDOW, 1.0));
        let mut point = POINT {
            x: (size.width * pixels / 2.0) as i32,
            y: (QUESTION_TOP * pixels) as i32,
        };
        // SAFETY: jendelanya milik struct ini, dan `point` hidup selama ditulis.
        let _ = unsafe { ClientToScreen(self.frame.handle(), &mut point) };
        (point.x, point.y)
    }

    fn text_box(&self, field: Field) -> &TextBox {
        let index = Field::ALL.iter().position(|other| *other == field);
        &self.boxes[index.expect("semua kolom ada di Field::ALL")]
    }

    fn lyrics(&self) -> &TextBox {
        self.text_box(Field::Lyrics)
    }

    // Isinya.

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.draft.borrow().is_editing(track_id)
    }

    pub fn has_changes(&self) -> bool {
        self.is_open() && self.draft.borrow().is_edited(&self.lyrics().text())
    }

    /// Isinya tidak dibutuhkan lagi, jadi boleh diganti dengan yang tersimpan.
    pub fn discard(&self) {
        self.draft.borrow_mut().discard(&self.lyrics().text());
    }

    pub fn save(&self) {
        self.draft.borrow_mut().save(&self.lyrics().text());
    }

    /// Dipanggil tiap tick. Mengikuti lagu yang sedang diputar, kecuali masih ada perubahan yang
    /// belum disimpan.
    pub fn follow(&self, playback: Option<&Playback>, lyrics: Lyrics, offset_ms: i64) {
        let current = self.lyrics().text();
        let changes = {
            let mut draft = self.draft.borrow_mut();
            draft.follow(&current, playback, lyrics, offset_ms)
        };
        if let Some(track) = changes.track {
            self.text_box(Field::Title).load(&track.name);
            self.text_box(Field::Artist).load(&track.artist);
        }
        if let Some(text) = changes.loaded {
            self.lyrics().load(&text);
            self.lyrics().select(0..0);
        }
        if let Some(text) = changes.picked {
            self.lyrics().replace_all(&text);
            self.lyrics().select(0..0);
        }
        if self.has_typed.take() && self.boxes.iter().any(TextBox::needs_dress) {
            self.dress();
        }
        let shown = {
            let draft = self.draft.borrow();
            draft.shown(&self.lyrics().text(), playback)
        };
        if self.page.borrow_mut().show(shown) {
            self.frame.redraw();
        }
    }

    /// Menjalankan yang diminta pengguna. Yang dikembalikan diurus pemanggilnya.
    fn perform(&self, action: Action) -> Option<Action> {
        let text = self.lyrics();
        match action {
            Action::Close | Action::PlayPause | Action::Refetch => return Some(action),
            Action::Search => {
                let [name, artist] =
                    [Field::Title, Field::Artist].map(|field| self.text_box(field).text());
                self.draft.borrow_mut().search(&name, &artist);
            }
            Action::Choose(index) => self.draft.borrow_mut().choose(index),
            Action::PlayLine => {
                let cursor = text.selection().start;
                self.draft.borrow_mut().play_from(&text.text(), cursor);
            }
            Action::Stamp => {
                let cursor = text.selection().start;
                let stamped = self.draft.borrow().stamped(&text.text(), cursor);
                if let Some((range, line)) = stamped {
                    let start = range.start;
                    text.replace(range, &line);
                    let next = next_line(&text.text(), start);
                    text.select(next..next);
                }
            }
            Action::Shift(change_ms) => {
                let selection = text.selection();
                text.replace_all(&lrc::shift(&text.text(), change_ms));
                text.select(selection);
            }
            Action::Save => self.save(),
        }
        None
    }

    // Pesannya.

    /// Menangani pesan jendelanya. Tanpa hasil berarti pesannya diteruskan ke Windows.
    pub fn receive(
        &self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<Action>) {
        let shaped = self.frame.receive(message, wparam, lparam, |point| {
            let page = self.page.try_borrow().ok()?;
            Some(page.is_title_bar(point))
        });
        if shaped.is_some() {
            return (shaped, None);
        }
        let mut action = None;
        match message {
            WM_SIZE | WM_PAINT => {
                // SAFETY: jendelanya milik struct ini.
                let _ = unsafe { ValidateRect(Some(self.frame.handle()), None) };
                self.draw();
            }
            WM_CLOSE => action = Some(Action::Close),
            WM_LBUTTONDOWN => {
                // SAFETY: jendelanya milik struct ini. Dilepas lagi di WM_LBUTTONUP.
                unsafe { SetCapture(self.frame.handle()) };
                let point = self.frame.point(lparam);
                self.change_page(|page| page.press(point));
                self.follow_focus();
            }
            WM_MOUSEMOVE => {
                self.frame.notify_leave();
                let point = self.frame.point(lparam);
                let changed = self.page.try_borrow_mut().map(|mut page| page.moved(point));
                if changed.unwrap_or(false) {
                    self.frame.redraw();
                }
            }
            WM_LBUTTONUP => {
                // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
                let _ = unsafe { ReleaseCapture() };
                let point = self.frame.point(lparam);
                let chosen = self.change_page(|page| page.release(point));
                action = chosen.flatten().and_then(|action| self.perform(action));
            }
            WM_MOUSELEAVE => {
                self.frame.did_leave();
                self.change_page(Page::left);
            }
            WM_MOUSEWHEEL => {
                let change = -window::notches(wparam) * WHEEL_STEP;
                self.change_page(|page| page.wheel(change));
            }
            // Jendelanya dipilih lagi, jadi ketikan kembali ke kotak teks yang terakhir dipakai.
            WM_SETFOCUS => self.follow_focus(),
            WM_COMMAND => self.notice((wparam.0 >> 16) as u32, HWND(lparam.0 as *mut _)),
            WM_SETTINGCHANGE => {
                let theme = theme::read();
                let palette = Palette::new(theme);
                self.frame.color(theme);
                if self.palette.replace(palette) != palette {
                    self.dress();
                    self.frame.redraw();
                }
                return (None, None);
            }
            _ => return (None, None),
        }
        (Some(LRESULT(0)), action)
    }

    /// Kabar dari salah satu kotak teks.
    fn notice(&self, code: u32, from: HWND) {
        let index = self.boxes.iter().position(|text| text.handle == from);
        let Some(index) = index else {
            return;
        };
        match code {
            EN_CHANGE => self.has_typed.set(true),
            EN_SETFOCUS => {
                self.change_page(|page| page.type_in(Field::ALL[index]));
            }
            _ => {}
        }
    }

    /// Tombol yang ditekan di jendela ini atau di kotak teksnya. `false` bila tombolnya harus
    /// diteruskan ke sana.
    pub fn key(&self, window: HWND, key: VIRTUAL_KEY) -> (bool, Option<Action>) {
        self.key_with(window, key, [VK_CONTROL, VK_MENU, VK_SHIFT].map(is_down))
    }

    /// Ketiga tombol terakhir adalah Ctrl, Alt, dan Shift.
    fn key_with(
        &self,
        window: HWND,
        key: VIRTUAL_KEY,
        [control, alt, shift]: [bool; 3],
    ) -> (bool, Option<Action>) {
        let is_inside =
            window == self.frame.handle() || self.boxes.iter().any(|text| text.handle == window);
        if !is_inside {
            return (false, None);
        }
        // Ctrl bersama Alt adalah AltGr, yang mengetik huruf.
        let reply = match key {
            VK_RETURN if control && !alt => Reply::Does(Action::Stamp),
            VK_S if control && !alt => Reply::Does(Action::Save),
            _ if control || alt => Reply::Ignored,
            _ => self.press_key(key, shift),
        };
        match reply {
            Reply::Ignored => (false, None),
            Reply::Handled => (true, None),
            Reply::Does(action) => {
                let is_enabled = self.page.borrow().is_enabled(action);
                let action = is_enabled.then(|| self.perform(action));
                (true, action.flatten())
            }
        }
    }

    fn press_key(&self, key: VIRTUAL_KEY, shift: bool) -> Reply {
        let Some(key) = components::key(key, shift) else {
            return Reply::Ignored;
        };
        let before = self.page.borrow().typed_in();
        let reply = self.change_page(|page| page.key(key));
        let after = self.page.borrow().typed_in();
        if before != after {
            self.follow_focus();
            // Kolom satu baris yang dicapai dengan Tab langsung bisa diketik ulang.
            if let Some(field) = after.filter(|field| *field != Field::Lyrics) {
                let text = self.text_box(field);
                text.select(0..text.length());
            }
        }
        reply.unwrap_or(Reply::Handled)
    }

    /// Keyboard mengikuti bagian yang dipilih: salah satu kotak teks, atau jendela ini sendiri.
    fn follow_focus(&self) {
        let Ok(field) = self.page.try_borrow().map(|page| page.typed_in()) else {
            return;
        };
        let wanted = field.map_or(self.frame.handle(), |field| self.text_box(field).handle);
        // SAFETY: kedua jendelanya milik struct ini.
        unsafe {
            if GetFocus() != wanted {
                let _ = SetFocus(Some(wanted));
            }
        }
    }

    /// Mengubah isi yang digambar. Sebagian pesan datang selama isinya sedang diubah, dan tidak perlu
    /// ditangani lagi.
    fn change_page<T>(&self, change: impl FnOnce(&mut Page) -> T) -> Option<T> {
        let result = self
            .page
            .try_borrow_mut()
            .ok()
            .map(|mut page| change(&mut page));
        self.frame.redraw();
        result
    }

    // Tampilannya.

    /// Warna dan font kotak teksnya.
    fn dress(&self) {
        let palette = self.palette.get();
        for (field, text) in Field::ALL.into_iter().zip(&self.boxes) {
            let size = if field == Field::Lyrics {
                LYRICS_SIZE
            } else {
                TEXT_SIZE
            };
            text.dress(&palette, size);
        }
    }

    /// Kotak teksnya mengikuti ukuran jendela.
    fn arrange(&self) {
        let inside = self.frame.inside();
        if inside.is_none() || self.arranged.get() == inside {
            return;
        }
        let Some((size, pixels)) = inside else {
            return;
        };
        let areas = {
            let Ok(mut page) = self.page.try_borrow_mut() else {
                return;
            };
            page.resize(&self.writer, size);
            Field::ALL.map(|field| page.field(field))
        };
        self.arranged.set(inside);
        for (area, text) in areas.into_iter().zip(&self.boxes) {
            text.place(native(area, pixels));
        }
    }

    fn draw(&self) {
        self.arrange();
        let drawn = self.frame.draw(|canvas| {
            let brush = Brush {
                canvas,
                writer: &self.writer,
            };
            if let Ok(page) = self.page.try_borrow() {
                page.draw(&brush, &self.palette.get());
            }
            Ok(())
        });
        if let Err(error) = drawn {
            eprintln!("gambar editor lirik dibuat ulang: {error}");
        }
    }
}

fn native(area: Rect, pixels: f64) -> RECT {
    let round = |value: f64| (value * pixels).round() as i32;
    RECT {
        left: round(area.x),
        top: round(area.y),
        right: round(area.x + area.width),
        bottom: round(area.y + area.height),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::OnceCell;
    use std::rc::{Rc, Weak};
    use std::{env, fs, process, thread};

    use super::*;
    use crate::notch::pictures::{bmp, folder, photograph, play, song};
    use crate::settings::{Color, Language};
    use crate::utils::palette::Theme;
    use notch_tail_core::features::lyrics::editor::{Row, Shown};
    use windows::core::init_sta;

    const LRC: &str = "[00:01.00]今天的天气很好\n我们一起去海边唱歌\n\n[00:40.00]Selesai";
    const CONTROL: [bool; 3] = [true, false, false];
    const NOTHING: [bool; 3] = [false; 3];

    /// Editor yang pesannya sampai ke dirinya sendiri, seperti di `app`.
    struct Desk {
        editor: Rc<Editor>,
        sync: Arc<Mutex<sync::State>>,
        cache: PathBuf,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.cache);
        }
    }

    impl Desk {
        fn new(language: Language) -> Self {
            let thread = thread::current().id();
            let name = format!("notch-tail-editor-{}-{thread:?}", process::id());
            let cache = env::temp_dir().join(name);
            lrc::save(&cache, "song:tes", LRC).unwrap();
            let (sync, commands) = play(song(true), cache.clone());
            let me: Rc<OnceCell<Weak<Editor>>> = Rc::default();
            let receiver = Rc::clone(&me);
            let editor = Editor::new(
                language.strings(),
                Arc::clone(&sync),
                commands,
                cache.clone(),
                Box::new(move |message, wparam, lparam| {
                    let editor = receiver.get()?.upgrade()?;
                    editor.receive(message, wparam, lparam).0
                }),
            );
            let editor = Rc::new(editor.unwrap());
            me.set(Rc::downgrade(&editor)).unwrap();
            let desk = Self {
                editor,
                sync,
                cache,
            };
            // SAFETY: jendelanya masih ada, dan letaknya di luar semua layar.
            unsafe {
                let flags = SWP_NOACTIVATE | SWP_NOZORDER;
                let handle = desk.editor.frame.handle();
                SetWindowPos(handle, None, -30_000, 0, 920, 570, flags).unwrap();
            }
            desk.editor.arrange();
            desk.follow();
            desk
        }

        fn follow(&self) {
            let (playback, lyrics) = {
                let state = self.sync.lock().unwrap();
                (state.playback().cloned(), state.lyrics)
            };
            self.editor.follow(playback.as_ref(), lyrics, 0);
        }

        fn text(&self) -> String {
            self.editor.lyrics().text()
        }

        /// Ditekan di jendela yang sedang menerima keyboard.
        fn key(&self, key: VIRTUAL_KEY, held: [bool; 3]) -> (bool, Option<Action>) {
            // SAFETY: tanpa syarat.
            let window = unsafe { GetFocus() };
            self.editor.key_with(window, key, held)
        }

        fn click(&self, action: Action) -> Option<Action> {
            let Rect {
                x,
                y,
                width,
                height,
            } = self.editor.page.borrow().button(action);
            let pixels = self.editor.frame.pixels();
            let [x, y] = [x + width / 2.0, y + height / 2.0].map(|at| (at * pixels) as isize);
            let at = LPARAM(x | y << 16);
            let (_, pressed) = self.editor.receive(WM_LBUTTONDOWN, WPARAM(0), at);
            assert_eq!(pressed, None);
            self.editor.receive(WM_LBUTTONUP, WPARAM(0), at).1
        }

        fn is_typing_in(&self, field: Field) -> bool {
            // SAFETY: tanpa syarat.
            unsafe { GetFocus() == self.editor.text_box(field).handle }
        }
    }

    #[test]
    fn the_song_fills_the_text_boxes() {
        let desk = Desk::new(Language::Indonesian);
        assert_eq!(desk.text(), LRC);
        assert_eq!(desk.editor.text_box(Field::Title).text(), "今天的天气");
        assert_eq!(
            desk.editor.text_box(Field::Artist).text(),
            "Penyanyi Percobaan"
        );
        assert!(!desk.editor.draft.borrow().is_edited(&desk.text()));
    }

    #[test]
    fn lines_are_stamped_one_after_another() {
        let desk = Desk::new(Language::Indonesian);
        desk.editor.follow_focus();
        assert!(desk.is_typing_in(Field::Lyrics));
        desk.editor.lyrics().select(20..20);
        assert_eq!(desk.key(VK_RETURN, CONTROL), (true, None));
        let text = desk.text();
        let lines: Vec<&str> = text.split('\n').collect();
        assert!(lines[1].starts_with("[00:0"), "{}", lines[1]);
        assert!(lines[1].ends_with("]我们一起去海边唱歌"), "{}", lines[1]);
        let last = text.encode_utf16().count() - lines[3].encode_utf16().count();
        assert_eq!(desk.editor.lyrics().selection(), last..last);

        assert_eq!(desk.key(VK_RETURN, NOTHING), (false, None), "ganti baris");
        // AltGr mengetik huruf di beberapa bahasa.
        assert_eq!(desk.key(VK_S, [true, true, false]), (false, None));
        desk.follow();
        assert_eq!(desk.key(VK_S, CONTROL), (true, None));
        let saved = lrc::saved(&desk.cache, "song:tes").unwrap();
        assert_eq!(lrc::editable(&saved), text);
    }

    #[test]
    fn buttons_change_the_text_and_keep_the_keyboard_there() {
        let desk = Desk::new(Language::Indonesian);
        desk.editor.follow_focus();
        desk.editor.lyrics().select(5..7);
        assert_eq!(desk.click(Action::Shift(500)), None);
        assert!(desk.text().starts_with("[00:01.50]"));
        assert!(desk.text().ends_with("[00:40.50]Selesai"));
        assert_eq!(desk.editor.lyrics().selection(), 5..7);
        assert!(desk.is_typing_in(Field::Lyrics));
        assert_eq!(desk.click(Action::PlayPause), Some(Action::PlayPause));
        assert_eq!(desk.click(Action::Refetch), Some(Action::Refetch));
        desk.follow();
        assert_eq!(desk.click(Action::Save), None);
        assert!(!desk.editor.draft.borrow().is_edited(&desk.text()));
    }

    #[test]
    fn tab_moves_between_the_text_boxes_and_the_buttons() {
        let desk = Desk::new(Language::Indonesian);
        desk.editor.change_page(|page| page.type_in(Field::Title));
        desk.editor.follow_focus();
        assert_eq!(desk.key(VK_TAB, NOTHING), (true, None));
        assert!(desk.is_typing_in(Field::Artist));
        let artist = desk.editor.text_box(Field::Artist);
        assert_eq!(artist.selection(), 0..artist.length(), "siap diganti");
        desk.key(VK_TAB, NOTHING);
        // SAFETY: tanpa syarat.
        assert_eq!(unsafe { GetFocus() }, desk.editor.frame.handle());
        desk.key(VK_TAB, NOTHING);
        assert!(
            desk.is_typing_in(Field::Lyrics),
            "belum ada hasil pencarian"
        );

        // Kotak yang diklik memberi tahu halamannya.
        // SAFETY: jendelanya masih ada.
        let _ = unsafe { SetFocus(Some(desk.editor.text_box(Field::Title).handle)) };
        assert_eq!(desk.editor.page.borrow().typed_in(), Some(Field::Title));
    }

    /// Cek manual: melihat hasil gambarnya, termasuk kotak teks milik Windows.
    /// `cargo test -p notch-tail-windows save_editor -- --ignored --nocapture`
    #[test]
    #[ignore = "menampilkan jendela di luar layar"]
    fn save_editor() {
        let _apartment = init_sta().unwrap();
        for (name, language, dark) in [
            ("gelap", Language::Indonesian, true),
            ("terang", Language::English, false),
        ] {
            let desk = Desk::new(language);
            let editor = &desk.editor;
            let palette = Palette::new(Theme {
                dark,
                accent: Color(0, 120, 212),
            });
            editor.palette.set(palette);
            editor.dress();
            editor.lyrics().load(&format!("{LRC}\n").repeat(12));
            desk.follow();
            let row = |index| Row {
                title: format!("今天的天气 (versi {index})"),
                details: "3:21, NetEase, Penyanyi Percobaan".into(),
            };
            let shown = Shown {
                song: "今天的天气 — Penyanyi Percobaan".into(),
                duration: "(1:00)".into(),
                status: language.strings().saved_untimed.into(),
                search_status: format!("20 {}", language.strings().results),
                results: (0..20).map(row).collect(),
                chosen: Some(1),
                position: "0:08.4".into(),
                playing: true,
                is_current: true,
                is_edited: true,
            };
            editor.page.borrow_mut().show(shown);
            let handle = editor.frame.handle();
            for (size, (width, height)) in [("", (914, 567)), ("-besar", (1_100, 760))] {
                // SAFETY: jendelanya masih ada, dan letaknya di luar semua layar.
                unsafe {
                    let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW;
                    SetWindowPos(handle, None, -30_000, 0, width, height, flags).unwrap();
                }
                for _ in 0..3 {
                    editor.draw();
                }
                // Kotaknya sudah tampil saat jendelanya diperbesar.
                if size.is_empty() {
                    editor.boxes.iter().for_each(TextBox::appear);
                }
                let (pixels, width) = photograph(handle);
                let path = folder().join(format!("editor-{name}{size}.bmp"));
                fs::write(path, bmp(&pixels, width)).unwrap();
                let white = pixels.iter().filter(|pixel| pixel[..3] == [255; 3]);
                let white = white.count() as f64 / pixels.len() as f64;
                assert!(!dark || white < 0.02, "putih {white:.2} di {name}{size}");
            }
        }
    }
}
