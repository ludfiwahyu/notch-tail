//! Kotak teks yang bisa diedit. Ketikan, pilihan, undo, dan masukan huruf Mandarin diurus RichEdit
//! milik Windows. Latar dan garis tepinya digambar pemilik jendelanya.
//!
//! Letak di dalam teksnya memakai satuan UTF-16, dan setiap ganti baris dihitung satu.

use std::cell::Cell;
use std::ops::Range;

use notch_tail_core::features::lyrics::pinyin::is_han;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Controls::{
    EM_EMPTYUNDOBUFFER, EM_REPLACESEL, EM_SCROLLCARET, SetWindowTheme,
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

pub struct TextBox {
    pub handle: HWND,
    /// Font yang sedang dipakai.
    face: Cell<&'static str>,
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
    /// Kotak di dalam jendela `parent`, yang menerima banyak baris bila `tall`. Belum punya tempat.
    pub fn new(parent: HWND, tall: bool) -> Result<Self> {
        let mut style = WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0;
        style |= if tall {
            // Tanpa ES_NOHIDESEL, `select` tidak menggulir selama keyboard-nya di tempat lain.
            let lines = ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL;
            WS_VSCROLL.0 | lines as u32
        } else {
            ES_AUTOHSCROLL as u32
        };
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
        };
        text.fade(0);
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
        let theme = if palette.is_dark() {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        };
        // SAFETY: gagal hanya di Windows yang lebih lama, yang batang gulirnya tetap terang.
        let _ = unsafe { SetWindowTheme(self.handle, theme, None) };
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

    /// Menggambar ulang seluruh kotaknya, termasuk batang gulirnya. Bagian jendela berlapis yang belum
    /// digambar berwarna putih.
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

    /// Letaknya di jendela induknya, dalam piksel.
    pub fn place(
        &self,
        RECT {
            left,
            top,
            right,
            bottom,
        }: RECT,
    ) {
        // SAFETY: jendelanya milik struct ini. Gagal berarti letaknya tidak berubah.
        let _ = unsafe { MoveWindow(self.handle, left, top, right - left, bottom - top, true) };
        self.redraw();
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
        let text = String::from_utf16_lossy(&units);
        text.replace(['\r', '\u{b}'], "\n")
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

    /// Mengganti seluruh isinya seperti `replace`, tanpa mengubah bagian yang terlihat.
    pub fn replace_all(&self, text: &str) {
        let mut scroll = POINT::default();
        self.send(EM_GETSCROLLPOS, 0, &raw mut scroll as isize);
        self.send(WM_SETREDRAW, 0, 0);
        self.replace(0..self.length(), text);
        self.send(EM_SETSCROLLPOS, 0, &raw const scroll as isize);
        self.send(WM_SETREDRAW, 1, 0);
        // SAFETY: jendelanya milik struct ini.
        let _ = unsafe { InvalidateRect(Some(self.handle), None, false) };
    }

    pub fn length(&self) -> usize {
        self.text().encode_utf16().count()
    }

    pub fn selection(&self) -> Range<usize> {
        let mut range = CHARRANGE::default();
        self.send(EM_EXGETSEL, 0, &raw mut range as isize);
        range.cpMin.max(0) as usize..range.cpMax.max(0) as usize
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

/// RichEdit memakai CR untuk ganti baris.
fn terminated(text: &str) -> Vec<u16> {
    let units = text.encode_utf16().filter(|unit| *unit != 0);
    let units = units.map(|unit| if unit == 10 { 13 } else { unit });
    units.chain([0]).collect()
}

fn native(Paint { color, .. }: Paint) -> COLORREF {
    let [red, green, blue] = color.map(|value| (value * 255.0).round() as u32);
    COLORREF(red | green << 8 | blue << 16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::pictures::{bmp, folder, photograph};
    use crate::settings::Color;
    use crate::utils::palette::Theme;
    use crate::utils::surface::{Extent, Surface};
    use crate::utils::window::Window;
    use notch_tail_core::notch::geometry::Rect;
    use windows::Win32::UI::Controls::EM_UNDO;
    use windows::core::init_sta;

    const DARK: Theme = Theme {
        dark: true,
        accent: Color(0, 120, 212),
    };

    fn boxes(tall: bool) -> (Window, TextBox) {
        let handler = Box::new(|_, _, _| None);
        let parent = Window::new(w!("Tes"), WS_POPUP, WINDOW_EX_STYLE(0), handler).unwrap();
        let text = TextBox::new(parent.handle, tall).unwrap();
        (parent, text)
    }

    #[test]
    fn every_line_break_counts_as_one_letter() {
        let (_parent, text) = boxes(true);
        let words = "[00:01.00]你好\n\nb";
        text.load(words);
        assert_eq!(text.text(), words);
        text.replace(12..14, "\nx\n");
        assert_eq!(text.text(), "[00:01.00]你好\nx\nb");
        assert_eq!(text.selection(), 15..15);
        text.send(EM_UNDO, 0, 0);
        assert_eq!(text.text(), words, "bisa di-undo");
        text.select(3..5);
        assert_eq!(text.selection(), 3..5);
        text.replace_all("habis");
        assert_eq!(text.text(), "habis");
    }

    /// Gambar Direct2D terlihat di sekeliling kotak teks, dan kotak teksnya tidak tertutup.
    /// `cargo test -p notch-tail-windows text_over_a_drawing -- --ignored --nocapture`
    #[test]
    #[ignore = "menampilkan jendela di luar layar"]
    fn text_over_a_drawing() {
        let _apartment = init_sta().unwrap();
        let (parent, text) = boxes(true);
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: jendelanya baru dibuat, dan letaknya di luar semua layar.
        unsafe {
            SetWindowLongPtrW(parent.handle, GWL_EXSTYLE, style.0 as isize);
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            SetWindowPos(parent.handle, None, -30_000, 0, 400, 200, flags).unwrap();
        }
        let palette = Palette::new(DARK);
        text.load(
            "[00:12.34]今天的天气很好\n[00:20.00]Selamat pagi\n"
                .repeat(8)
                .as_str(),
        );
        text.dress(&palette, 13.0);
        text.place(RECT {
            left: 20,
            top: 20,
            right: 300,
            bottom: 180,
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
        let inside = pixels[170 * width + 250];
        assert!(inside[2] < 60, "kotaknya di atas gambar: {inside:?}");
    }

    /// Mengganti font atau warna bukan perubahan yang bisa di-undo.
    #[test]
    fn a_new_font_keeps_the_undo_history() {
        let (_parent, text) = boxes(true);
        text.load("satu");
        text.replace_all("今天");
        assert!(text.needs_dress());
        text.dress(&Palette::new(DARK), 13.0);
        assert!(!text.needs_dress());
        text.send(EM_UNDO, 0, 0);
        assert_eq!(text.text(), "satu");
    }

    #[test]
    fn replacing_everything_keeps_the_visible_part() {
        let (_parent, text) = boxes(true);
        text.place(RECT {
            right: 300,
            bottom: 100,
            ..RECT::default()
        });
        let lines = "baris\n".repeat(60);
        text.load(&lines);
        let scroll = || {
            let mut at = POINT::default();
            text.send(EM_GETSCROLLPOS, 0, &raw mut at as isize);
            at.y
        };
        text.select(200..200);
        let before = scroll();
        assert!(before > 0);
        text.replace_all(&lines.replace("baris", "garis"));
        text.select(200..200);
        assert_eq!(scroll(), before);
    }

    #[test]
    fn loaded_text_cannot_be_undone() {
        let (_parent, text) = boxes(false);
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
        let (_parent, text) = boxes(true);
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
