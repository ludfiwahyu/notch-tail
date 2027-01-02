//! Jendela editor lirik: mencari lirik lagu yang sedang diputar di semua layanan, lalu memilih salah
//! satu hasilnya atau mengeditnya sendiri.
//!
//! Kelakuannya ada di `Host`, dan yang digambar di `Page`, keduanya di `core`. File ini memasang
//! ketiga kotak teksnya, dan meneruskan mouse, keyboard, serta papan klip ke sana.

use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use notch_tail_core::components::painter::Ruler;
use notch_tail_core::features::lyrics::editor::Draft;
use notch_tail_core::features::lyrics::editor::host::{Host, Parts, Press};
use notch_tail_core::features::lyrics::editor::page::{
    Action, Field, Page, Platform, SMALLEST, WINDOW,
};
use notch_tail_core::features::music::sync;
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
use crate::features::music::Command;
use crate::utils::clipboard;
use crate::utils::drawing::Writer;
use crate::utils::palette::Palette;
use crate::utils::theme;
use crate::utils::window::{self, Handler, WHEEL_STEP, is_down};

const PLATFORM: Platform = Platform {
    stamp: "Ctrl+Enter",
    save: "Ctrl+S",
    title_bar: true,
};
/// Ukuran huruf di kotak teksnya, dalam poin. Baris liriknya sebesar tulisan di daftarnya.
const TEXT_SIZE: f64 = 13.0;
const LINE_SIZE: f64 = 15.0;
/// Jarak pertanyaannya dari tepi atas jendela, dalam poin.
const QUESTION_TOP: f64 = 60.0;

pub struct Editor {
    frame: Frame,
    /// Judul, artis, dan baris yang diedit, dengan urutan yang sama dengan `Field::ALL`.
    boxes: [TextBox; 3],
    writer: Rc<Writer>,
    parts: Parts,
    palette: Cell<Palette>,
    /// Ukuran jendela saat isinya terakhir disusun.
    arranged: Cell<Option<(Size, f64)>>,
    /// Ada huruf baru, yang mungkin butuh font lain.
    has_typed: Cell<bool>,
    /// Isi kotak teksnya sedang diganti dari sini, bukan diketik.
    is_loading: Cell<bool>,
    /// Isinya masih bergerak saat terakhir digambar.
    is_moving: Cell<bool>,
}

impl Host for Editor {
    fn parts(&self) -> &Parts {
        &self.parts
    }

    fn text(&self, field: Field) -> String {
        self.text_box(field).text()
    }

    fn load(&self, field: Field, text: &str) {
        let target = self.text_box(field);
        self.is_loading.set(true);
        target.load(text);
        self.is_loading.set(false);
        if target.needs_dress() {
            self.dress(field);
        }
    }

    fn selection(&self, field: Field) -> Range<usize> {
        self.text_box(field).selection()
    }

    fn select(&self, field: Field, range: Range<usize>) {
        self.text_box(field).select(range);
    }

    fn replace(&self, field: Field, range: Range<usize>, text: &str) {
        self.text_box(field).replace(range, text);
    }

    fn letter_at(&self, field: Field, x: f64) -> usize {
        let x = x * self.frame.pixels();
        self.text_box(field).letter_at(x.round() as i32)
    }

    /// Keyboard yang sedang dipakai jendela lain tidak diambil.
    fn focus(&self, field: Option<Field>) {
        let wanted = field.map_or(self.frame.handle(), |field| self.text_box(field).handle);
        // SAFETY: kedua jendelanya milik struct ini.
        unsafe {
            let now = GetFocus();
            if now != wanted && self.is_inside(now) {
                let _ = SetFocus(Some(wanted));
            }
        }
    }

    fn copied(&self) -> String {
        clipboard::read(self.frame.handle()).unwrap_or_default()
    }

    fn copy(&self, text: &str) -> bool {
        let result = clipboard::write(self.frame.handle(), text);
        if let Err(error) = &result {
            eprintln!("lirik gagal disalin: {error}");
        }
        result.is_ok()
    }

    fn redraw(&self) {
        self.frame.redraw();
    }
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
        let writer = Rc::new(Writer::new()?);
        let draft = Draft::new(text, sync, commands, cache_dir);
        let ruler = Rc::clone(&writer) as Rc<dyn Ruler>;
        let editor = Self {
            boxes: [
                TextBox::new(parent)?,
                TextBox::new(parent)?,
                TextBox::new(parent)?,
            ],
            frame,
            writer,
            parts: Parts::new(draft, ruler, PLATFORM),
            palette: Cell::new(Palette::new(theme)),
            arranged: Cell::default(),
            has_typed: Cell::default(),
            is_loading: Cell::default(),
            is_moving: Cell::default(),
        };
        editor.dress_all();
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
        self.draw(Instant::now());
        self.frame.show();
        self.boxes.iter().for_each(TextBox::appear);
    }

    /// Notch kembali menampilkan lirik yang tersimpan.
    pub fn close(&self) {
        self.frame.hide();
        self.change_page(Page::release_all);
        self.discard();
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

    // Isinya.

    pub fn is_editing(&self, track_id: &str) -> bool {
        self.parts.draft.borrow().is_editing(track_id)
    }

    pub fn has_changes(&self) -> bool {
        self.is_open() && self.parts.draft.borrow().is_edited()
    }

    /// Dipanggil tiap tick.
    pub fn follow(&self, offset_ms: i64) {
        // Tidak saat diketik, supaya huruf yang masih dirangkai tidak terputus.
        if self.has_typed.take() {
            let fields = Field::ALL.into_iter();
            fields
                .filter(|field| self.text_box(*field).needs_dress())
                .for_each(|field| self.dress(field));
        }
        self.follow_song(offset_ms);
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
            let page = self.parts.page.try_borrow().ok()?;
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
                self.draw(Instant::now());
            }
            WM_CLOSE => action = Some(Action::Close),
            WM_LBUTTONDOWN => {
                // SAFETY: jendelanya milik struct ini. Dilepas lagi di WM_LBUTTONUP.
                unsafe { SetCapture(self.frame.handle()) };
                self.mouse_down(self.frame.point(lparam));
            }
            WM_MOUSEMOVE => {
                self.frame.notify_leave();
                self.mouse_moved(self.frame.point(lparam));
            }
            WM_LBUTTONUP => {
                // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
                let _ = unsafe { ReleaseCapture() };
                action = self.mouse_up(self.frame.point(lparam));
            }
            WM_MOUSELEAVE => {
                self.frame.did_leave();
                self.mouse_left();
            }
            WM_MOUSEWHEEL => {
                let point = self.frame.point_on_screen(lparam);
                self.wheel(point, -window::notches(wparam) * WHEEL_STEP);
            }
            // Jendelanya dipilih lagi, jadi ketikan kembali ke kotak teks yang terakhir dipakai.
            WM_SETFOCUS => self.follow_focus(),
            WM_COMMAND => self.notice((wparam.0 >> 16) as u32, HWND(lparam.0 as *mut _)),
            WM_SETTINGCHANGE => {
                let theme = theme::read();
                let palette = Palette::new(theme);
                self.frame.color(theme);
                if self.palette.replace(palette) != palette {
                    self.dress_all();
                    self.redraw();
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
        let field = Field::ALL[index];
        match code {
            EN_CHANGE if !self.is_loading.get() => {
                self.has_typed.set(true);
                self.typed(field);
            }
            EN_SETFOCUS => self.focused(field),
            _ => {}
        }
    }

    /// Jendela ini atau salah satu kotak teksnya.
    fn is_inside(&self, window: HWND) -> bool {
        window == self.frame.handle() || self.boxes.iter().any(|text| text.handle == window)
    }

    /// Pesan sebelum sampai ke kotak teksnya. `true` berarti tidak boleh diteruskan ke sana.
    pub fn intercept(&self, message: &MSG) -> (bool, Option<Action>) {
        match message.message {
            _ if !self.is_inside(message.hwnd) => (false, None),
            WM_KEYDOWN => {
                let held = [VK_CONTROL, VK_MENU, VK_SHIFT].map(is_down);
                self.key(VIRTUAL_KEY(message.wParam.0 as u16), held)
            }
            // Yang digulir daftar di sekelilingnya.
            WM_MOUSEWHEEL => {
                self.receive(message.message, message.wParam, message.lParam);
                (true, None)
            }
            _ => (false, None),
        }
    }

    /// `held` berisi Ctrl, Alt, dan Shift.
    fn key(&self, key: VIRTUAL_KEY, held: [bool; 3]) -> (bool, Option<Action>) {
        press(key, held).map_or((false, None), |press| self.press(press))
    }

    // Tampilannya.

    /// Warna dan font kotak teksnya.
    fn dress(&self, field: Field) {
        let size = match field {
            Field::Title | Field::Artist => TEXT_SIZE,
            Field::Line => LINE_SIZE,
        };
        self.text_box(field).dress(&self.palette.get(), size);
    }

    fn dress_all(&self) {
        let fields = Field::ALL.into_iter();
        fields.for_each(|field| self.dress(field));
    }

    /// Isinya mengikuti ukuran jendela.
    fn arrange(&self) {
        let inside = self.frame.inside();
        let Some((size, _)) = inside.filter(|_| self.arranged.get() != inside) else {
            return;
        };
        if self.change_page(|page| page.resize(size)).is_some() {
            self.arranged.set(inside);
        }
    }

    /// Kotak teksnya mengikuti isi yang digambar, yang bisa sedang bergerak.
    fn place_boxes(&self) {
        let fields = |page: &mut Page| Field::ALL.map(|field| (field, page.field(field)));
        let Some(areas) = self.change_page(fields) else {
            return;
        };
        let pixels = self.frame.pixels();
        for ((field, area), text) in areas.into_iter().zip(&self.boxes) {
            match area {
                Some(area) => text.place(native(inside(field, area), pixels)),
                None => text.hide(),
            }
        }
    }

    /// Masih harus digambar lagi, karena isinya bergerak.
    pub fn is_moving(&self) -> bool {
        self.is_moving.get()
    }

    pub fn draw(&self, now: Instant) {
        self.arrange();
        if let Some(is_moving) = self.change_page(|page| page.advance(now)) {
            self.is_moving.set(is_moving);
        }
        self.place_boxes();
        let drawn = self.frame.draw(|canvas| {
            let brush = Brush {
                canvas,
                writer: &self.writer,
            };
            if let Ok(page) = self.parts.page.try_borrow() {
                page.draw(&brush, &self.palette.get());
            }
            Ok(())
        });
        if let Err(error) = drawn {
            eprintln!("gambar editor lirik dibuat ulang: {error}");
        }
    }
}

fn press(key: VIRTUAL_KEY, [control, alt, shift]: [bool; 3]) -> Option<Press> {
    // Ctrl bersama Alt adalah AltGr, yang mengetik huruf.
    if control && !alt {
        return Some(match key {
            VK_RETURN => Press::Stamp,
            VK_S => Press::Save,
            VK_Z if shift => Press::Redo,
            VK_Z => Press::Undo,
            VK_Y => Press::Redo,
            VK_C => Press::Copy,
            VK_V => Press::Paste,
            _ => return None,
        });
    }
    match key {
        _ if control || alt => None,
        VK_BACK => Some(Press::Backspace),
        _ => components::key(key, shift).map(Press::Key),
    }
}

/// Tempat kotak teksnya, supaya tulisannya tepat di atas yang digambar `Page`.
fn inside(field: Field, area: Rect) -> Rect {
    // Huruf di daftar liriknya lebih besar.
    let (above, below) = match field {
        Field::Title | Field::Artist => (6.0, 6.0),
        Field::Line => (5.0, 3.0),
    };
    Rect {
        y: area.y + above,
        height: area.height - above - below,
        ..area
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
    use std::rc::Weak;
    use std::time::Duration;
    use std::{env, fs, process, thread};

    use super::*;
    use crate::components::text_box::tests::Turn;
    use crate::notch::pictures::{bmp, folder, photograph, play, song};
    use crate::settings::{Color, Language};
    use crate::utils::drawing::{Font, Limit};
    use crate::utils::palette::Theme;
    use crate::utils::window::Window;
    use notch_tail_core::features::lyrics::editor::{Mark, Row, Shown};
    use notch_tail_core::features::lyrics::lrc;
    use notch_tail_core::notch::geometry::Point;
    use windows::core::w;

    const LRC: &str = "[00:01.00]今天的天气很好\n我们一起去海边唱歌\n[00:40.00]Selesai";
    const CONTROL: [bool; 3] = [true, false, false];
    const SHIFT: [bool; 3] = [false, false, true];
    const NOTHING: [bool; 3] = [false; 3];
    const LINE: Font = Font::Regular(LINE_SIZE);

    /// Editor yang pesannya sampai ke dirinya sendiri, seperti di `app`.
    struct Desk {
        editor: Rc<Editor>,
        sync: Arc<Mutex<sync::State>>,
        cache: PathBuf,
        _turn: Turn,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.cache);
        }
    }

    impl Desk {
        fn new() -> Self {
            Self::with(Language::Indonesian, LRC)
        }

        fn with(language: Language, lrc: &str) -> Self {
            let turn = Turn::wait();
            let thread = thread::current().id();
            let name = format!("notch-tail-editor-{}-{thread:?}", process::id());
            let cache = env::temp_dir().join(name);
            lrc::save(&cache, "song:tes", lrc).unwrap();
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
                _turn: turn,
            };
            desk.resize(1_000, 680);
            // SAFETY: jendelanya masih ada.
            let _ = unsafe { SetFocus(Some(desk.editor.frame.handle())) };
            desk.follow();
            desk.settle();
            desk
        }

        /// Ukurannya dalam piksel. Letaknya di luar semua layar.
        fn resize(&self, width: i32, height: i32) {
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            let handle = self.editor.frame.handle();
            // SAFETY: jendelanya masih ada.
            unsafe { SetWindowPos(handle, None, -30_000, 0, width, height, flags).unwrap() };
        }

        fn follow(&self) {
            self.editor.follow(0);
        }

        /// Menggambar sampai isinya diam, lalu menyebut waktu gambar terakhirnya.
        fn settle(&self) -> Instant {
            let mut now = Instant::now();
            for _ in 0..10 {
                self.editor.draw(now);
                if !self.editor.is_moving() {
                    return now;
                }
                now += Duration::from_secs(1);
            }
            panic!("tidak pernah diam");
        }

        fn shown(&self) -> Shown {
            self.editor.parts.draft.borrow_mut().shown()
        }

        fn texts(&self) -> Vec<String> {
            let shown = self.shown();
            let verses = shown.verses.iter();
            verses.map(|verse| verse.text.clone()).collect()
        }

        /// Baris yang sedang tampil di notch.
        fn notch(&self) -> String {
            let content = self.sync.lock().unwrap().content(0, 0);
            content.lines[0].line.text.clone()
        }

        fn line(&self) -> &TextBox {
            self.editor.text_box(Field::Line)
        }

        /// Ditekan di jendela yang sedang menerima keyboard.
        fn key(&self, key: VIRTUAL_KEY, held: [bool; 3]) -> (bool, Option<Action>) {
            self.editor.key(key, held)
        }

        fn click(&self, Point { x, y }: Point) -> Option<Action> {
            let pixels = self.editor.frame.pixels();
            let [x, y] = [x, y].map(|at| (at * pixels) as isize);
            let at = LPARAM(x | y << 16);
            let (_, pressed) = self.editor.receive(WM_LBUTTONDOWN, WPARAM(0), at);
            assert_eq!(pressed, None);
            self.editor.receive(WM_LBUTTONUP, WPARAM(0), at).1
        }

        fn push(&self, action: Action) -> Option<Action> {
            let button = self.editor.parts.page.borrow().button(action);
            let Rect {
                x,
                y,
                width,
                height,
            } = button.unwrap_or_else(|| panic!("{action:?}"));
            self.click(Point::new(x + width / 2.0, y + height / 2.0))
        }

        /// Mengklik teks baris itu, sejauh `x` dari awal teksnya.
        fn choose(&self, index: usize, x: f64) {
            self.settle();
            let (row, left) = {
                let page = self.editor.parts.page.borrow();
                (page.line(index), page.text_left())
            };
            let at = Point::new(left + x, row.y + 12.0);
            assert_eq!(self.click(at), None);
            self.settle();
        }

        fn is_typing_in(&self, field: Field) -> bool {
            // SAFETY: tanpa syarat.
            unsafe { GetFocus() == self.editor.text_box(field).handle }
        }

        /// Keyboard-nya di jendelanya sendiri, bukan di kotak teks.
        fn is_outside_the_boxes(&self) -> bool {
            // SAFETY: tanpa syarat.
            unsafe { GetFocus() == self.editor.frame.handle() }
        }
    }

    #[test]
    fn the_song_fills_the_window() {
        let desk = Desk::new();
        let text = |field| desk.editor.text_box(field).text();
        assert_eq!(text(Field::Title), "今天的天气");
        assert_eq!(text(Field::Artist), "Penyanyi Percobaan");
        assert_eq!(
            desk.texts(),
            ["今天的天气很好", "我们一起去海边唱歌", "Selesai"]
        );
        assert!(!desk.editor.parts.draft.borrow().is_edited());
        assert!(desk.is_outside_the_boxes(), "belum ada baris yang dipilih");
    }

    #[test]
    fn typing_changes_the_lyrics_at_once() {
        let desk = Desk::new();
        desk.choose(0, 0.0);
        assert!(desk.is_typing_in(Field::Line));
        assert_eq!(desk.line().text(), "今天的天气很好");
        // Seperti mengetik satu huruf.
        desk.line().replace(2..2, "x");
        assert_eq!(desk.texts()[0], "今天x的天气很好");
        for _ in 0..2 {
            desk.follow();
            assert_eq!(desk.line().selection(), 3..3, "kursornya tidak pindah");
        }
        assert_eq!(desk.notch(), "今天x的天气很好");
        desk.editor.close();
        assert_eq!(desk.notch(), "今天的天气很好", "belum disimpan");
        assert!(!desk.editor.parts.draft.borrow().is_edited());
    }

    /// Setiap tulisan mendapat fontnya sendiri, tetapi tidak saat masih diketik.
    #[test]
    fn a_new_script_gets_its_font_at_the_next_tick() {
        let desk = Desk::new();
        desk.choose(2, 0.0);
        desk.line().replace(0..0, "今");
        assert!(desk.line().needs_dress());
        desk.follow();
        assert!(!desk.line().needs_dress());
    }

    /// Huruf yang tidak bisa ditampilkan kotak teksnya tetap ada di liriknya.
    #[test]
    fn choosing_a_line_changes_nothing() {
        let desk = Desk::with(Language::Indonesian, "[00:01.00]satu\tdua");
        desk.choose(0, 0.0);
        assert_eq!(desk.line().text(), "satu dua");
        assert_eq!(desk.texts(), ["satu\tdua"]);
        assert!(!desk.editor.parts.draft.borrow().is_edited());
    }

    /// Lagunya bisa berganti selama pengguna mengetik di jendela pengaturan.
    #[test]
    fn the_keyboard_is_never_taken_from_another_window() {
        let desk = Desk::new();
        desk.choose(0, 0.0);
        let other = Window::new(
            w!("Tes"),
            WS_POPUP,
            WINDOW_EX_STYLE(0),
            Box::new(|_, _, _| None),
        );
        let other = other.unwrap();
        // SAFETY: jendelanya masih ada.
        let _ = unsafe { SetFocus(Some(other.handle)) };
        desk.editor
            .parts
            .draft
            .borrow_mut()
            .perform(Action::Select(None));
        desk.follow();
        // SAFETY: tanpa syarat.
        assert_eq!(unsafe { GetFocus() }, other.handle);
    }

    #[test]
    fn a_clicked_letter_gets_the_caret() {
        let desk = Desk::new();
        let width = |text| {
            let size = desk.editor.writer.measure(text, LINE, Limit::Nothing);
            size.width
        };
        for (x, letter) in [
            (1.0, 0),
            (width("Sele"), 4),
            (width("Selesa"), 6),
            (width("Selesai") + 90.0, 7),
        ] {
            desk.choose(2, x);
            assert_eq!(desk.line().text(), "Selesai");
            assert_eq!(desk.line().selection(), letter..letter, "{x}");
            desk.choose(0, 0.0);
        }
    }

    #[test]
    fn enter_and_backspace_work_like_in_a_text_editor() {
        let desk = Desk::new();
        desk.choose(2, 0.0);
        desk.line().select(3..3);
        assert_eq!(desk.key(VK_BACK, NOTHING), (false, None), "menghapus huruf");
        assert_eq!(desk.key(VK_RETURN, NOTHING), (true, None));
        assert_eq!(desk.texts()[2..], ["Sel", "esai"]);
        assert_eq!(desk.line().text(), "esai");
        assert_eq!(desk.line().selection(), 0..0);
        assert_eq!(desk.key(VK_BACK, NOTHING), (true, None));
        assert_eq!(desk.texts()[2..], ["Selesai"]);
        assert_eq!(desk.line().selection(), 3..3);

        desk.line().select(1..4);
        desk.key(VK_RETURN, NOTHING);
        assert_eq!(desk.texts()[2..], ["S", "sai"], "yang dipilih diganti");
        for _ in 0..4 {
            assert_eq!(desk.key(VK_Z, CONTROL), (true, None));
        }
        assert_eq!(desk.texts()[2..], ["Selesai"]);
        assert!(!desk.editor.parts.draft.borrow().is_edited());
        assert_eq!(desk.line().text(), "Selesai");
        desk.key(VK_Y, CONTROL);
        assert_eq!(desk.texts()[2..], ["Sel", "esai"]);
        desk.key(VK_Z, CONTROL);
        desk.key(VK_Z, [true, false, true]);
        assert_eq!(desk.texts()[2..], ["Sel", "esai"]);
    }

    #[test]
    fn lines_are_stamped_one_after_another() {
        let desk = Desk::new();
        desk.choose(1, 0.0);
        assert_eq!(desk.key(VK_RETURN, CONTROL), (true, None));
        let shown = desk.shown();
        assert!(shown.verses[1].time.unwrap() >= 8_000);
        assert_eq!(shown.selected, Some(2));
        assert_eq!(desk.line().text(), "Selesai");
        assert!(desk.is_typing_in(Field::Line));

        // AltGr mengetik huruf di beberapa bahasa.
        assert_eq!(desk.key(VK_S, [true, true, false]), (false, None));
        assert_eq!(desk.key(VK_S, CONTROL), (true, None));
        assert!(!desk.editor.parts.draft.borrow().is_edited());
        let saved = lrc::saved(&desk.cache, "song:tes").unwrap();
        assert!(lrc::rows(&saved).iter().all(|(time, _)| time.is_some()));
    }

    #[test]
    fn arrows_and_escape_walk_through_the_lines() {
        let desk = Desk::new();
        desk.choose(0, 0.0);
        assert_eq!(desk.key(VK_DOWN, NOTHING), (true, None));
        assert_eq!(desk.line().text(), "我们一起去海边唱歌");
        assert_eq!(desk.line().selection(), 9..9, "di akhir barisnya");
        desk.key(VK_UP, NOTHING);
        assert_eq!(desk.line().text(), "今天的天气很好");
        assert_eq!(desk.key(VK_LEFT, NOTHING), (false, None));

        assert_eq!(desk.key(VK_ESCAPE, NOTHING), (true, None));
        assert_eq!(desk.shown().selected, None);
        assert!(desk.is_outside_the_boxes());
        assert_eq!(desk.key(VK_SPACE, NOTHING), (true, None), "jeda");
        desk.key(VK_DOWN, NOTHING);
        assert_eq!(desk.shown().selected, Some(0), "yang sedang dinyanyikan");
        assert!(desk.is_typing_in(Field::Line));
    }

    #[test]
    fn several_pasted_lines_become_new_lines() {
        let desk = Desk::new();
        desk.choose(2, 0.0);
        desk.line().select(3..7);
        desk.editor.paste_lines("x y\r\n");
        assert_eq!(desk.texts()[2..], ["Selx y"]);
        desk.editor.paste_lines("satu\r\n\r\n[00:50.00]dua\r\n");
        assert_eq!(desk.texts()[2..], ["Selx y", "satu", "dua"]);
        assert_eq!(desk.line().text(), "dua");
        desk.editor.paste_lines(" \n");
        assert_eq!(desk.texts().len(), 5);
    }

    #[test]
    fn buttons_change_the_lyrics_and_keep_the_keyboard_there() {
        let desk = Desk::new();
        desk.choose(0, 0.0);
        assert_eq!(desk.push(Action::ShiftAll(500)), None);
        let times = desk.shown().verses.iter().map(|verse| verse.time).collect();
        let times: Vec<_> = times;
        assert_eq!(times, [Some(1_500), None, Some(40_500)]);
        assert!(desk.is_typing_in(Field::Line));
        desk.push(Action::ShiftLine(-100));
        assert_eq!(desk.shown().verses[0].time, Some(1_400));
        assert!(desk.is_typing_in(Field::Line));
        assert_eq!(desk.push(Action::Refetch), Some(Action::Refetch));
        assert_eq!(desk.push(Action::Save), None);
        assert!(!desk.editor.parts.draft.borrow().is_edited());
    }

    #[test]
    fn tab_moves_between_the_text_boxes_and_the_buttons() {
        let desk = Desk::new();
        // Kotak yang diklik memberi tahu halamannya.
        // SAFETY: jendelanya masih ada.
        let _ = unsafe { SetFocus(Some(desk.editor.text_box(Field::Title).handle)) };
        assert_eq!(
            desk.editor.parts.page.borrow().typed_in(),
            Some(Field::Title)
        );
        for key in [VK_Z, VK_C, VK_V] {
            assert_eq!(desk.key(key, CONTROL), (false, None), "milik kotaknya");
        }
        assert_eq!(desk.key(VK_TAB, NOTHING), (true, None));
        assert!(desk.is_typing_in(Field::Artist));
        let artist = desk.editor.text_box(Field::Artist);
        let length = artist.text().len();
        assert_eq!(artist.selection(), 0..length, "siap diganti");
        desk.key(VK_TAB, NOTHING);
        assert!(desk.is_outside_the_boxes(), "tombol Cari");

        desk.choose(2, 0.0);
        desk.line().select(2..2);
        desk.key(VK_TAB, SHIFT);
        assert!(desk.is_outside_the_boxes());
        desk.key(VK_TAB, NOTHING);
        assert!(desk.is_typing_in(Field::Line));
        assert_eq!(
            desk.line().selection(),
            2..2,
            "liriknya tidak ikut terpilih"
        );
    }

    /// Selama daftarnya bergulir, kotak teksnya tidak tertinggal di tempat lamanya.
    #[test]
    fn the_wheel_over_the_text_box_scrolls_the_list() {
        let lines = (0..60).map(|index| format!("[00:{index:02}.00]Baris {index}\n"));
        let desk = Desk::with(Language::Indonesian, &lines.collect::<String>());
        desk.choose(10, 0.0);
        let y = || desk.editor.parts.page.borrow().line(10).y;
        let left = || {
            let mut area = RECT::default();
            // SAFETY: jendelanya masih ada, dan `area` hidup selama ditulis.
            unsafe { GetWindowRect(desk.line().handle, &mut area).unwrap() };
            area.left
        };
        let (before, shown_at) = (y(), left());
        let mut wheel = MSG {
            hwnd: desk.line().handle,
            message: WM_MOUSEWHEEL,
            wParam: WPARAM(usize::from(-120_i16 as u16) << 16),
            lParam: LPARAM((-29_400_i16 as u16 as isize) | 300 << 16),
            ..MSG::default()
        };
        assert_eq!(desk.editor.intercept(&wheel), (true, None));
        desk.editor.draw(Instant::now());
        assert!(desk.editor.is_moving());
        assert!(left() < -30_000, "disembunyikan");
        assert!(desk.is_typing_in(Field::Line), "tetap bisa diketik");
        desk.settle();
        assert_eq!((y(), left()), (before - WHEEL_STEP, shown_at));
        wheel.hwnd = HWND::default();
        assert_eq!(desk.editor.intercept(&wheel), (false, None));
    }

    /// Cek manual: melihat hasil gambarnya, termasuk kotak teks milik Windows.
    /// `cargo test -p notch-tail-windows save_editor -- --ignored --nocapture`
    #[test]
    #[ignore = "menampilkan jendela di luar layar"]
    fn save_editor() {
        const WIDE: (i32, i32) = (976, 648);
        const NARROW: (i32, i32) = (500, 608);
        let verses = (0..18).map(|index| {
            let time = format!("[00:{:02}.{index}0]", index * 3);
            match index % 6 {
                0 => format!("{time}作词 : Penulis Lirik\n"),
                1 => format!("{time}今天的天气很好\n"),
                2 => format!("{time}我们一起去海边唱歌\n"),
                3 => format!("{time}\n"),
                4 => format!("{time}Kita bernyanyi bersama\n"),
                _ => "下辈子让我们早点相遇\n".to_string(),
            }
        });
        let verses: String = verses.collect();
        for (name, language, dark, size, lrc, chosen) in [
            ("lebar", Language::Indonesian, true, WIDE, &verses, Some(2)),
            ("terang", Language::English, false, WIDE, &verses, None),
            (
                "sempit",
                Language::Indonesian,
                true,
                NARROW,
                &verses,
                Some(1),
            ),
            ("cari", Language::Indonesian, false, NARROW, &verses, None),
            (
                "kosong",
                Language::Indonesian,
                true,
                WIDE,
                &"[00:01.00]作词 : x".to_string(),
                None,
            ),
        ] {
            let desk = Desk::with(language, lrc);
            let editor = &desk.editor;
            editor.palette.set(Palette::new(Theme {
                dark,
                accent: Color(0, 120, 212),
            }));
            editor.dress_all();
            desk.resize(size.0, size.1);
            if let Some(index) = chosen {
                desk.choose(index, 60.0);
                desk.push(Action::ShiftAll(100));
                editor.follow(0);
            }
            if name == "cari" {
                desk.click(Point::new(360.0, 50.0));
            }
            if name == "kosong" {
                editor
                    .parts
                    .draft
                    .borrow_mut()
                    .perform(Action::Select(Some(0)));
                editor.parts.draft.borrow_mut().perform(Action::Delete);
                editor.refresh();
            }
            let row = |index| Row {
                title: format!("今天的天气 (versi {index})"),
                details: "3:21, NetEase, Penyanyi Percobaan".into(),
            };
            let mut shown = desk.shown();
            shown.results = (0..20).map(row).collect();
            shown.search_status = format!("20 {}", language.strings().results);
            if chosen.is_some() {
                (shown.chosen, shown.open) = (Some(1), Some(1));
                shown.mark = Mark::Unsaved;
                shown.opened = "hasil dari NetEase, belum disimpan".into();
            }
            editor.parts.page.borrow_mut().show(shown);
            desk.settle();
            let handle = editor.frame.handle();
            // SAFETY: jendelanya masih ada, dan letaknya di luar semua layar.
            let _ = unsafe { ShowWindow(handle, SW_SHOWNOACTIVATE) };
            // Windows meminta gambarnya lagi saat difoto.
            thread::sleep(Duration::from_millis(400));
            for _ in 0..3 {
                editor.draw(Instant::now());
            }
            editor.boxes.iter().for_each(TextBox::appear);
            let (pixels, width) = photograph(handle);
            let path = folder().join(format!("editor-{name}.bmp"));
            fs::write(path, bmp(&pixels, width)).unwrap();
            let white = pixels.iter().filter(|pixel| pixel[..3] == [255; 3]);
            let white = white.count() as f64 / pixels.len() as f64;
            assert!(!dark || white < 0.02, "putih {white:.2} di {name}");
        }
    }
}
