//! Kotak teks satu baris yang bisa diedit. Ketikan, pilihan, undo, dan masukan huruf Mandarin diurus
//! RichEdit milik Windows. Latar dan garis tepinya digambar pemilik jendelanya.
//!
//! Letak di dalam teksnya memakai satuan UTF-16.

use std::cell::Cell;
use std::ops::Range;

use notch_tail_core::features::lyrics::pinyin::is_han;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINTL, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Controls::{
    EM_CHARFROMPOS, EM_EMPTYUNDOBUFFER, EM_REPLACESEL, EM_SCROLLCARET,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::utils::drawing::Paint;
use crate::utils::palette::Palette;

/// Seperseratus empat puluh empat puluh inci per poin.
const TWIPS: f64 = 15.0;
/// Jauh lebih banyak dari lirik mana pun. Bawaannya hanya 32 ribu.
const LONGEST: isize = 1 << 20;
const UTF16: u32 = 1200;
/// Jarak huruf pertama dari tepi kiri kotaknya, dalam piksel.
const INDENT: i32 = 1;
/// Sampai mendapat tempat, kotaknya di luar jendela induknya.
const NOWHERE: RECT = RECT {
    left: -600,
    top: 0,
    right: -200,
    bottom: 30,
};

pub struct TextBox {
    pub handle: HWND,
    /// Font yang sedang dipakai.
    face: Cell<&'static str>,
    /// Letaknya di jendela induknya, dalam piksel.
    placed: Cell<RECT>,
}

/// Font untuk isinya. Windows mengganti huruf yang tidak dimiliki Segoe UI dengan font lama yang
/// goresannya terlihat pecah.
fn face(text: &str) -> &'static str {
    let kana = |letter: char| ('\u{3040}'..'\u{3100}').contains(&letter);
    if text.contains(kana) {
        "Yu Gothic UI"
    } else if text.contains(is_han) {
        "Microsoft YaHei UI"
    } else {
        "Segoe UI"
    }
}

impl TextBox {
    /// Kotak di dalam jendela `parent`, yang belum punya tempat. COM harus menyala di thread ini
    /// sampai jendelanya dihancurkan. Tanpa itu, RichEdit membuat program mati setelah huruf
    /// Mandarin di dalamnya diubah.
    pub fn new(parent: HWND) -> Result<Self> {
        let style = WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0 | ES_AUTOHSCROLL as u32;
        // SAFETY: kelasnya didaftarkan oleh Msftedit.dll, dan jendelanya dihancurkan bersama
        // induknya.
        let handle = unsafe {
            LoadLibraryW(w!("Msftedit.dll"))?;
            CreateWindowExW(
                // Tanpa permukaan sendiri, kotaknya tertutup gambar Direct2D milik induknya.
                WS_EX_LAYERED,
                MSFTEDIT_CLASS,
                PCWSTR::null(),
                WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        let text = Self {
            handle,
            face: Cell::new(""),
            placed: Cell::default(),
        };
        text.fade(0);
        text.place(NOWHERE);
        let mode = TM_PLAINTEXT.0 | TM_MULTILEVELUNDO.0 | TM_MULTICODEPAGE.0;
        text.send(EM_SETTEXTMODE, mode as usize, 0);
        text.send(EM_EXLIMITTEXT, 0, LONGEST);
        text.send(EM_SETEVENTMASK, 0, ENM_CHANGE as isize);
        Ok(text)
    }

    fn send(&self, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: setiap alamat yang dikirim hidup sampai pesannya selesai.
        unsafe {
            SendMessageW(
                self.handle,
                message,
                Some(WPARAM(wparam)),
                Some(LPARAM(lparam)),
            )
            .0
        }
    }

    /// Warna dan ukuran hurufnya.
    pub fn dress(&self, palette: &Palette, size: f64) {
        self.send(EM_SETBKGNDCOLOR, 0, native(palette.field).0 as isize);
        let mut look = CHARFORMAT2W::default();
        look.Base.cbSize = size_of::<CHARFORMAT2W>() as u32;
        look.Base.dwMask = CFM_COLOR | CFM_FACE | CFM_SIZE;
        look.Base.yHeight = (size * TWIPS).round() as i32;
        look.Base.crTextColor = native(palette.label);
        let name = face(&self.text());
        for (slot, unit) in look.Base.szFaceName.iter_mut().zip(name.encode_utf16()) {
            *slot = unit;
        }
        self.send(EM_SETCHARFORMAT, SCF_ALL as usize, &raw const look as isize);
        self.face.set(name);
    }

    /// Hurufnya butuh font lain sejak `dress` terakhir.
    pub fn needs_dress(&self) -> bool {
        self.face.get() != face(&self.text())
    }

    /// Dipanggil setelah jendela induknya tampil. Sebelum isinya digambar, kotaknya putih, jadi baru
    /// diperlihatkan di sini.
    pub fn appear(&self) {
        self.redraw();
        self.fade(255);
    }

    /// Menggambar ulang seluruh kotaknya. Bagian jendela berlapis yang belum digambar berwarna putih.
    fn redraw(&self) {
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_UPDATENOW;
        // SAFETY: jendelanya milik struct ini.
        let _ = unsafe { RedrawWindow(Some(self.handle), None, None, flags) };
    }

    fn fade(&self, alpha: u8) {
        // SAFETY: jendelanya milik struct ini, dan dibuat dengan WS_EX_LAYERED.
        let faded =
            unsafe { SetLayeredWindowAttributes(self.handle, COLORREF(0), alpha, LWA_ALPHA) };
        if let Err(error) = faded {
            eprintln!("kotak teks gagal ditampilkan: {error}");
        }
    }

    /// Letaknya di jendela induknya, dalam piksel. Hurufnya mulai tepat di tepi kiri `area`.
    pub fn place(&self, area: RECT) {
        if self.placed.replace(area) == area {
            return;
        }
        let RECT {
            left,
            top,
            right,
            bottom,
        } = area;
        let left = left - INDENT;
        // SAFETY: jendelanya milik struct ini. Gagal berarti letaknya tidak berubah.
        let _ = unsafe { MoveWindow(self.handle, left, top, right - left, bottom - top, true) };
        self.redraw();
    }

    /// Menyembunyikan kotaknya tanpa mengambil keyboard darinya.
    pub fn hide(&self) {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.placed.get();
        if right > 0 {
            self.place(RECT {
                left: left - right,
                top,
                right: 0,
                bottom,
            });
        }
    }

    pub fn text(&self) -> String {
        let length = GETTEXTLENGTHEX {
            flags: GTL_NUMCHARS,
            codepage: UTF16,
        };
        let length = self.send(EM_GETTEXTLENGTHEX, &raw const length as usize, 0);
        let mut units = vec![0u16; length.max(0) as usize + 1];
        let wanted = GETTEXTEX {
            cb: size_of_val(units.as_slice()) as u32,
            flags: GT_DEFAULT,
            codepage: UTF16,
            ..Default::default()
        };
        let buffer = units.as_mut_ptr() as isize;
        let copied = self.send(EM_GETTEXTEX, &raw const wanted as usize, buffer);
        units.truncate(copied.max(0) as usize);
        String::from_utf16_lossy(&units)
    }

    /// Mengganti seluruh isinya. Tidak bisa di-undo.
    pub fn load(&self, text: &str) {
        let units = terminated(text);
        let look = SETTEXTEX {
            flags: ST_DEFAULT,
            codepage: UTF16,
        };
        let buffer = units.as_ptr() as isize;
        self.send(EM_SETTEXTEX, &raw const look as usize, buffer);
        self.send(EM_EMPTYUNDOBUFFER, 0, 0);
    }

    /// Mengganti isi `range`, yang bisa di-undo seperti ketikan.
    pub fn replace(&self, range: Range<usize>, text: &str) {
        self.select(range);
        let units = terminated(text);
        self.send(EM_REPLACESEL, 1, units.as_ptr() as isize);
    }

    pub fn selection(&self) -> Range<usize> {
        let mut range = CHARRANGE::default();
        self.send(EM_EXGETSEL, 0, &raw mut range as isize);
        range.cpMin.max(0) as usize..range.cpMax.max(0) as usize
    }

    /// Celah antar huruf yang paling dekat dengan titik sejauh `x` piksel dari awal hurufnya.
    pub fn letter_at(&self, x: i32) -> usize {
        let point = POINTL {
            x: x + INDENT,
            y: 1,
        };
        let letter = self.send(EM_CHARFROMPOS, 0, &raw const point as isize);
        letter.max(0) as usize
    }

    /// Memilih `range`, dan menggulir sampai terlihat.
    pub fn select(&self, range: Range<usize>) {
        let range = CHARRANGE {
            cpMin: range.start as i32,
            cpMax: range.end as i32,
        };
        self.send(EM_EXSETSEL, 0, &raw const range as isize);
        self.send(EM_SCROLLCARET, 0, 0);
    }
}

/// Diakhiri nol. Huruf kendali seperti ganti baris menjadi spasi.
fn terminated(text: &str) -> Vec<u16> {
    let space = u16::from(b' ');
    let units = text.encode_utf16().map(|unit| unit.max(space));
    units.chain([0]).collect()
}

fn native(Paint { color, .. }: Paint) -> COLORREF {
    let [red, green, blue] = color.map(|value| (value * 255.0).round() as u32);
    COLORREF(red | green << 8 | blue << 16)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::notch::pictures::{bmp, folder, photograph};
    use crate::settings::Color;
    use crate::utils::palette::Theme;
    use crate::utils::surface::{Extent, Surface};
    use crate::utils::window::Window;
    use notch_tail_core::notch::geometry::Rect;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    use windows::Win32::UI::Controls::{EM_POSFROMCHAR, EM_UNDO};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows::core::{StaApartment, init_sta};

    const DARK: Theme = Theme {
        dark: true,
        accent: Color(0, 120, 212),
    };

    /// Dipegang selama sebuah tes memakai kotak teks, dan dilepas setelah jendelanya.
    ///
    /// Setiap tes punya thread sendiri, sedangkan RichEdit menyimpan lebar huruf di satu tempat untuk
    /// seluruh program. Dua thread yang mengisinya bersamaan kadang mendapat lebar yang salah.
    pub struct Turn {
        _apartment: StaApartment,
        _turn: MutexGuard<'static, ()>,
    }

    impl Turn {
        pub fn wait() -> Self {
            static TURN: Mutex<()> = Mutex::new(());
            Self {
                _turn: TURN.lock().unwrap_or_else(PoisonError::into_inner),
                _apartment: init_sta().unwrap(),
            }
        }
    }

    fn boxes() -> (Turn, Window, TextBox) {
        let turn = Turn::wait();
        let handler = Box::new(|_, _, _| None);
        let parent = Window::new(w!("Tes"), WS_POPUP, WINDOW_EX_STYLE(0), handler).unwrap();
        let text = TextBox::new(parent.handle).unwrap();
        (turn, parent, text)
    }

    fn area(text: &TextBox) -> RECT {
        let mut area = RECT::default();
        // SAFETY: kedua jendelanya masih ada, dan `area` hidup selama ditulis.
        unsafe {
            GetWindowRect(text.handle, &mut area).unwrap();
            let parent = GetParent(text.handle).unwrap();
            let mut corner = [POINT::default()];
            MapWindowPoints(Some(parent), None, &mut corner);
            let [POINT { x, y }] = corner;
            RECT {
                left: area.left - x,
                top: area.top - y,
                right: area.right - x,
                bottom: area.bottom - y,
            }
        }
    }

    #[test]
    fn letters_are_counted_like_windows_does() {
        let (_turn, _parent, text) = boxes();
        let words = "你好 🎵 b";
        text.load(words);
        assert_eq!(text.text(), words);
        text.select(0..words.encode_utf16().count());
        assert_eq!(text.selection(), 0..7, "sampai huruf terakhir");
        text.replace(3..5, "x");
        assert_eq!(text.text(), "你好 x b");
        assert_eq!(text.selection(), 4..4);
        text.send(EM_UNDO, 0, 0);
        assert_eq!(text.text(), words, "bisa di-undo");
        text.select(3..5);
        assert_eq!(text.selection(), 3..5);
        text.load("satu\ndua\tx\0y");
        assert_eq!(text.text(), "satu dua x y", "satu baris saja");
    }

    /// Kursor teksnya ditaruh di tempat yang diklik, termasuk sebelum kotaknya mendapat tempat.
    #[test]
    fn a_click_finds_the_nearest_letter() {
        let (_turn, _parent, text) = boxes();
        text.load("iiiWWW");
        text.dress(&Palette::new(DARK), 15.0);
        assert_eq!(text.letter_at(-9), 0);
        assert_eq!(text.letter_at(9_999), 6);
        let letters: Vec<_> = (0..120).map(|x| text.letter_at(x)).collect();
        assert!(letters.is_sorted(), "{letters:?}");
        let width = |letter| letters.iter().filter(|other| **other == letter).count();
        assert!(width(1) > 1 && width(4) > 2 * width(1), "{letters:?}");
        text.load("");
        assert_eq!(text.letter_at(50), 0);
    }

    #[test]
    fn a_hidden_box_keeps_its_size_and_the_keyboard() {
        let (_turn, _parent, text) = boxes();
        let place = RECT {
            left: 20,
            top: 30,
            right: 220,
            bottom: 52,
        };
        text.place(place);
        let shown = area(&text);
        assert_eq!((shown.top, shown.right, shown.bottom), (30, 220, 52));
        // SAFETY: jendelanya masih ada.
        unsafe { SetFocus(Some(text.handle)).unwrap_or_default() };
        text.hide();
        let hidden = area(&text);
        assert!(hidden.right <= 0, "{hidden:?}");
        let width = |area: RECT| area.right - area.left;
        assert_eq!(width(hidden), width(shown));
        // SAFETY: tanpa syarat.
        assert_eq!(unsafe { GetFocus() }, text.handle);
        text.place(place);
        assert_eq!(area(&text), shown);
    }

    /// Sama dengan tulisan yang digambar pemilik jendelanya di tempat itu.
    #[test]
    fn the_text_starts_at_the_left_edge_of_its_place() {
        let (_turn, _parent, text) = boxes();
        text.load("satu");
        text.place(RECT {
            left: 20,
            right: 220,
            bottom: 22,
            ..RECT::default()
        });
        let mut first = POINTL::default();
        text.send(EM_POSFROMCHAR, &raw mut first as usize, 0);
        assert_eq!(area(&text).left + first.x, 20);
    }

    /// Gambar Direct2D terlihat di sekeliling kotak teks, dan kotak teksnya tidak tertutup.
    /// `cargo test -p notch-tail-windows text_over_a_drawing -- --ignored --nocapture`
    #[test]
    #[ignore = "menampilkan jendela di luar layar"]
    fn text_over_a_drawing() {
        let (_turn, parent, text) = boxes();
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: jendelanya baru dibuat, dan letaknya di luar semua layar.
        unsafe {
            SetWindowLongPtrW(parent.handle, GWL_EXSTYLE, style.0 as isize);
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(parent.handle, None, -30_000, 0, 400, 200, flags).unwrap();
        }
        let palette = Palette::new(DARK);
        text.load("今天的天气很好 Selamat pagi");
        text.dress(&palette, 13.0);
        text.place(RECT {
            left: 20,
            top: 20,
            right: 300,
            bottom: 50,
        });
        let extent = Extent {
            width: 400,
            height: 200,
            origin: (0, 0),
            pixels: 1.0,
        };
        let surface = Surface::behind_children(parent.handle, &extent).unwrap();
        let orange = Paint::new([1.0, 0.5, 0.0], 1.0);
        for _ in 0..3 {
            surface
                .draw(|canvas| {
                    canvas.rounded(Rect::new(0.0, 0.0, 400.0, 200.0), 0.0, orange);
                    Ok(())
                })
                .unwrap();
        }
        text.appear();
        let (pixels, width) = photograph(parent.handle);
        std::fs::write(folder().join("kotak-teks.bmp"), bmp(&pixels, width)).unwrap();
        assert_eq!(
            pixels[5 * width + 5][..3],
            [0, 128, 255],
            "gambarnya terlihat"
        );
        let inside = pixels[45 * width + 280];
        assert!(inside[2] < 60, "kotaknya di atas gambar: {inside:?}");
    }

    /// Mengganti font atau warna bukan perubahan yang bisa di-undo.
    #[test]
    fn a_new_font_keeps_the_undo_history() {
        let (_turn, _parent, text) = boxes();
        text.load("satu");
        text.replace(0..4, "今天");
        assert!(text.needs_dress());
        text.dress(&Palette::new(DARK), 13.0);
        assert!(!text.needs_dress());
        text.send(EM_UNDO, 0, 0);
        assert_eq!(text.text(), "satu");
    }

    #[test]
    fn loaded_text_cannot_be_undone() {
        let (_turn, _parent, text) = boxes();
        text.load("lama");
        text.load("baru");
        text.send(EM_UNDO, 0, 0);
        assert_eq!(text.text(), "baru");
    }

    #[test]
    fn chinese_and_japanese_get_their_own_fonts() {
        assert_eq!(face("Selamat"), "Segoe UI");
        assert_eq!(face("今天 Selamat"), "Microsoft YaHei UI");
        assert_eq!(face("今日は"), "Yu Gothic UI");
        let (_turn, _parent, text) = boxes();
        text.load("今天");
        text.dress(&Palette::new(DARK), 13.0);
        let mut look = CHARFORMAT2W::default();
        look.Base.cbSize = size_of::<CHARFORMAT2W>() as u32;
        text.send(
            EM_GETCHARFORMAT,
            SCF_DEFAULT as usize,
            &raw mut look as isize,
        );
        let name = look.Base.szFaceName;
        assert!(String::from_utf16_lossy(&name).starts_with("Microsoft YaHei UI\0"));
    }
}
