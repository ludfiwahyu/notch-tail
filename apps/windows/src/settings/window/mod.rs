//! Jendela pengaturan. Setiap perubahan langsung terlihat di notch.
//!
//! File ini mengurus jendelanya, `view.rs` isinya dan akibat mouse serta keyboard, `form.rs` cara
//! menyusun dan menggambar kelompok serta barisnya, dan `list.rs` daftar pilihan yang sedang terbuka.
//! Isi setiap bagian ada di `settings/page.rs` di `core`, dan pemilih warnanya di `components/`-nya.

mod form;
mod list;
#[cfg(test)]
mod pictures;
mod view;

use std::cell::RefCell;
use std::time::Instant;

use notch_tail_core::notch::geometry::Size;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::components::frame::{Frame, Kind};
use crate::features::music::Tab;
use crate::features::music::artwork::Picture;
use crate::settings::page::{Facts, Request, Section};
use crate::settings::shortcuts::Stroke;
use crate::settings::{Preview, Settings};
use crate::utils::clipboard;
use crate::utils::theme;
use crate::utils::window::{self, Handler, WHEEL_STEP, app_icon, is_down};
use view::View;

const WINDOW: Size = Size::new(740.0, 620.0);
const SMALLEST: Size = Size::new(600.0, 340.0);
/// Ctrl+V sebagai WM_CHAR.
const PASTE: char = '\u{16}';

pub struct Preferences {
    frame: Frame,
    view: RefCell<View>,
    icon: Option<Picture>,
    picture: RefCell<Option<ID2D1Bitmap1>>,
}

impl Preferences {
    /// Jendelanya belum tampil.
    pub fn new(handler: Handler) -> Result<Self> {
        let theme = theme::read();
        // Dibuka dari notch di atas permainan atau film, jendelanya tidak boleh hilang di belakangnya.
        let kind = Kind {
            usual: WINDOW,
            smallest: SMALLEST,
            has_children: false,
            on_top: true,
        };
        let preferences = Self {
            frame: Frame::new(kind, handler)?,
            view: RefCell::new(View::new(theme, WINDOW, Instant::now())?),
            icon: app_icon(256).ok(),
            picture: RefCell::default(),
        };
        preferences.frame.color(theme);
        Ok(preferences)
    }

    fn handle(&self) -> HWND {
        self.frame.handle()
    }

    pub fn is_open(&self) -> bool {
        self.frame.is_open()
    }

    /// Jendelanya, selama terlihat.
    pub fn shown(&self) -> Option<HWND> {
        self.frame.shown()
    }

    /// Mengalah pada editor lirik selama editornya dipakai.
    pub fn make_way(&self, editor: Option<HWND>) {
        self.frame.stay_behind(editor);
    }

    /// Keadaan notch yang harus diperlihatkan sekarang.
    pub fn preview(&self) -> Option<Preview> {
        let preview = self.view.borrow().preview();
        preview.filter(|_| self.shown().is_some())
    }

    /// Bagian yang sedang tampil mengatur lirik.
    pub fn shows_lyrics(&self) -> bool {
        let section = self.view.borrow().section();
        self.shown().is_some() && matches!(section, Section::Lyrics | Section::Overlay)
    }

    /// Kombinasi tombol berikutnya menjadi pintasan.
    pub fn is_recording(&self) -> bool {
        self.view
            .try_borrow()
            .is_ok_and(|view| view.recording().is_some())
    }

    /// `notch` berisi layar notch dan batas bawahnya, supaya jendelanya tidak tertutup notch yang ikut
    /// terbuka.
    pub fn open(&self, settings: &Settings, facts: Facts, notch: Option<(RECT, i32)>) {
        let was_open = self.is_open();
        if !was_open {
            self.view.borrow_mut().reopen();
        }
        self.refresh(settings, Some(facts));
        if !was_open {
            self.frame.place(notch);
        }
        self.draw(Instant::now());
        self.frame.show();
    }

    /// Jendelanya tetap ada, supaya terbuka lagi seketika di tempat dan bagian yang sama.
    pub fn close(&self) {
        self.frame.hide();
        self.picture.take();
        self.view.borrow_mut().release_all();
    }

    /// Jendelanya harus disamakan lagi, karena tab YouTube yang terbuka sekarang adalah `tabs`.
    pub fn has_old_tabs(&self, tabs: &[Tab]) -> bool {
        self.is_open() && self.view.borrow().has_old_tabs(tabs)
    }

    /// Menyamakan isinya dengan pengaturan. Tanpa `facts`, keadaan komputernya dianggap sama.
    pub fn refresh(&self, settings: &Settings, facts: Option<Facts>) {
        let title = {
            let mut view = self.view.borrow_mut();
            if let Err(error) = view.refresh(settings, facts, Instant::now()) {
                eprintln!("jendela pengaturan gagal disusun: {error}");
            }
            view.title()
        };
        self.frame.set_title(title);
        self.frame.redraw();
    }

    /// Menangani pesan jendelanya. Tanpa hasil berarti pesannya diteruskan ke Windows.
    pub fn receive(
        &self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<Request>) {
        let now = Instant::now();
        let handled = Some(LRESULT(0));
        let shaped = self.frame.receive(message, wparam, lparam, |point| {
            let view = self.view.try_borrow().ok()?;
            Some(view.is_title_bar(point, now))
        });
        if shaped.is_some() {
            return (shaped, None);
        }
        let request = match message {
            WM_SIZE | WM_PAINT => {
                // SAFETY: jendelanya milik struct ini.
                let _ = unsafe { ValidateRect(Some(self.handle()), None) };
                self.draw(now);
                return (handled, None);
            }
            WM_CLOSE => Some(Request::Close),
            WM_LBUTTONDOWN => {
                // SAFETY: jendelanya milik struct ini. Dilepas lagi di WM_LBUTTONUP.
                unsafe { SetCapture(self.handle()) };
                let point = self.frame.point(lparam);
                self.change_view(|view| view.press(point, now))
            }
            WM_MOUSEMOVE => {
                self.frame.notify_leave();
                let point = self.frame.point(lparam);
                self.change_view(|view| Ok(view.moved(point, now)))
            }
            WM_LBUTTONUP => {
                // SAFETY: gagal hanya bila mouse sudah diambil jendela lain.
                let _ = unsafe { ReleaseCapture() };
                let point = self.frame.point(lparam);
                self.change_view(|view| Ok(view.release(point, now)))
            }
            WM_MOUSELEAVE => {
                self.frame.did_leave();
                self.change_view(|view| {
                    view.left();
                    Ok(None)
                })
            }
            WM_MOUSEWHEEL => self.change_view(|view| {
                view.wheel(-window::notches(wparam) * WHEEL_STEP, now);
                Ok(None)
            }),
            // Kombinasi dengan Alt datang sebagai WM_SYSKEYDOWN.
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if self.is_recording() => {
                let held = [VK_CONTROL, VK_MENU, VK_SHIFT].map(is_down);
                let windows = is_down(VK_LWIN) || is_down(VK_RWIN);
                let stroke = Stroke {
                    key: VIRTUAL_KEY(wparam.0 as u16),
                    down: matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN),
                    held: [held[0], held[1], held[2], windows],
                    lparam,
                };
                self.change_view(|view| Ok(view.record(stroke)))
            }
            // Tanpa menu di jendelanya, Windows membunyikan peringatan untuk huruf bersama Alt.
            WM_SYSCHAR if char::from_u32(wparam.0 as u32) != Some(' ') => return (handled, None),
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(wparam.0 as u16);
                self.change_view(|view| view.key(key, is_down(VK_SHIFT), now))
            }
            WM_CHAR => {
                let letter = char::from_u32(wparam.0 as u32);
                if letter == Some(PASTE) {
                    // Isinya bisa berupa gambar, yang tidak ditempel.
                    let text = clipboard::read(self.handle()).unwrap_or_default();
                    self.change_view(|view| Ok(view.write(&text)))
                } else {
                    self.change_view(|view| Ok(letter.and_then(|letter| view.letter(letter, now))))
                }
            }
            WM_KILLFOCUS => self.change_view(|view| {
                view.release_all();
                Ok(None)
            }),
            WM_SETCURSOR if lparam.0 as u16 == HTCLIENT as u16 => {
                let view = self.view.try_borrow();
                let Some(cursor) = view.ok().and_then(|view| view.cursor(now)) else {
                    return (None, None);
                };
                // SAFETY: kursor bawaan Windows selalu ada.
                unsafe { SetCursor(LoadCursorW(None, cursor).ok()) };
                return (Some(LRESULT(1)), None);
            }
            WM_SETTINGCHANGE => {
                let theme = theme::read();
                self.frame.color(theme);
                self.change_view(|view| {
                    view.set_theme(theme);
                    Ok(None)
                });
                return (None, None);
            }
            _ => return (None, None),
        };
        (handled, request)
    }

    fn change_view(
        &self,
        change: impl FnOnce(&mut View) -> Result<Option<Request>>,
    ) -> Option<Request> {
        // Sebagian pesan datang selama isinya sedang diubah, dan tidak perlu ditangani lagi.
        let mut view = self.view.try_borrow_mut().ok()?;
        let request = change(&mut view).unwrap_or_else(|error| {
            eprintln!("jendela pengaturan gagal disusun: {error}");
            None
        });
        drop(view);
        self.frame.redraw();
        request
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.view.borrow().is_moving(now)
    }

    /// Menggambar satu frame, dan menunggu giliran layarnya.
    pub fn draw(&self, now: Instant) {
        if let Err(error) = self.try_draw(now) {
            eprintln!("gambar jendela pengaturan dibuat ulang: {error}");
            self.picture.take();
        }
    }

    fn try_draw(&self, now: Instant) -> Result<()> {
        let (Ok(mut view), Some((size, pixels))) =
            (self.view.try_borrow_mut(), self.frame.inside())
        else {
            return Ok(());
        };
        view.resize(size, pixels, now)?;
        self.frame.draw(|canvas| {
            let mut picture = self.picture.borrow_mut();
            if picture.is_none()
                && let Some(icon) = &self.icon
            {
                *picture = Some(canvas.bitmap(&icon.pixels, icon.width, icon.height)?);
            }
            view.draw(canvas, picture.as_ref(), now)
        })
    }
}
