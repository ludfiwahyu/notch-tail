//! Pengendali aplikasi: menerima pesan jendela, menyimpan pengaturan, dan menggerakkan notch.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notch_tail_core::features::music::sync;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, init_sta, w};

use crate::features::music::{self, Command, Playback};
use crate::notch::panel::Panel;
use crate::notch::{Action, Notch};
use crate::settings::{self, Control, Settings};

/// Jarak antar pengecekan baris lirik dan kursor.
const TICK_MS: u32 = 50;
const TICK: usize = 1;
/// Tombol mundur dan maju.
const SKIP_MS: i64 = 15_000;
/// Layar yang mati tidak membuat gambar ditunggu, jadi jaraknya dibatasi di sini.
const SHORTEST_FRAME: Duration = Duration::from_millis(4);

pub struct App {
    notch: RefCell<Notch>,
    settings: RefCell<Settings>,
    settings_path: PathBuf,
    sync: Arc<Mutex<sync::State>>,
    /// Dikirim ke pemutar oleh thread background.
    commands: Sender<Command>,
    /// Susunan layar baru saja berubah.
    screens_changed: Cell<bool>,
    /// Kesalahan terakhir yang sudah ditulis, supaya tidak ditulis tiap tick.
    failed: Cell<bool>,
}

/// Menjalankan aplikasi sampai pengguna keluar. Selesai seketika bila sudah ada yang berjalan.
pub fn run() -> Result<()> {
    // SAFETY: handle-nya sengaja dibiarkan terbuka sampai aplikasi selesai.
    let _instance = unsafe {
        let mutex = CreateMutexW(None, false, w!(r"Local\NotchTail"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        mutex
    };
    let _apartment = init_sta()?;
    let app = App::new()?;
    app.listen()
}

impl App {
    fn new() -> Result<Rc<Self>> {
        let slot: Rc<OnceCell<Weak<Self>>> = Rc::default();
        let receiver = Rc::clone(&slot);
        let panel = Panel::new(Box::new(move |message, wparam, lparam| {
            let app = receiver.get()?.upgrade()?;
            app.receive(message, wparam, lparam)
        }))?;
        // SAFETY: jendelanya baru saja dibuat.
        unsafe { SetTimer(Some(panel.window), TICK, TICK_MS, None) };

        let settings_path = settings::path();
        let mut settings: Settings = settings::load(&settings_path);
        settings.clamp();
        let platform = Arc::new(music::Windows);
        let (sync, commands) = sync::start(platform, settings::cache_dir());
        let app = Rc::new(Self {
            notch: RefCell::new(Notch::new(panel)?),
            settings: RefCell::new(settings),
            settings_path,
            sync,
            commands,
            screens_changed: Cell::new(true),
            failed: Cell::default(),
        });
        slot.set(Rc::downgrade(&app))
            .unwrap_or_else(|_| unreachable!("baru saja dibuat"));
        Ok(app)
    }

    fn listen(&self) -> Result<()> {
        let mut message = MSG::default();
        loop {
            // SAFETY: `message` hidup selama ditulis, dan hanya dipakai setelah diisi.
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_QUIT {
                        return Ok(());
                    }
                    DispatchMessageW(&message);
                }
            }
            let started = Instant::now();
            let wait = match self.notch.borrow().next_frame(started) {
                Some(Duration::ZERO) => None,
                Some(wait) => Some(wait.as_millis() as u32 + 1),
                None => Some(INFINITE),
            };
            let wait = wait.unwrap_or_else(|| {
                self.notch.borrow_mut().draw(started);
                let rest = SHORTEST_FRAME.saturating_sub(started.elapsed());
                rest.as_millis() as u32
            });
            if wait > 0 {
                // SAFETY: tidak ada handle yang dikirim.
                unsafe {
                    MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }

    /// `None` berarti pesannya diteruskan ke Windows.
    fn receive(&self, message: u32, wparam: WPARAM, _lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_TIMER if wparam.0 == TICK => self.tick(),
            WM_LBUTTONDOWN => {
                self.notch.borrow_mut().press();
                self.tick();
            }
            WM_MOUSEMOVE => self.notch.borrow_mut().drag(),
            WM_LBUTTONUP => {
                let action = self.notch.borrow_mut().release();
                if let Some(action) = action {
                    self.perform(action);
                }
                self.tick();
            }
            // Klik di notch tidak mengambil fokus dari aplikasi yang sedang dipakai.
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            // Bisa datang selama jendelanya sedang dipindah, jadi ditangani di tick berikutnya.
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                self.screens_changed.set(true);
                return None;
            }
            WM_DESTROY => {
                // SAFETY: hanya mengirim pesan ke thread ini.
                unsafe { PostQuitMessage(0) };
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn tick(&self) {
        let now = Instant::now();
        let mut notch = self.notch.borrow_mut();
        let settings = self.settings.borrow();
        let mut update = || {
            if self.screens_changed.take() {
                notch.move_to_screen(&settings)?;
            }
            notch.update(&self.sync.lock().unwrap(), &settings, now)
        };
        match update() {
            Ok(()) => self.failed.set(false),
            Err(error) => {
                if !self.failed.replace(true) {
                    eprintln!("notch gagal diperbarui: {error}");
                }
            }
        }
    }

    fn perform(&self, action: Action) {
        match action {
            Action::Control(control) => self.control(control),
            Action::Seek(position) => self.seek(position),
            Action::Refetch => self.sync.lock().unwrap().reload(),
            Action::Menu => {}
        }
    }

    fn control(&self, control: Control) {
        let song = self.sync.lock().unwrap().playback().cloned();
        let Some(song) = song else {
            return;
        };
        match control {
            Control::Empty | Control::Volume | Control::Favorite => {}
            Control::Shuffle => self.send(Command::Shuffle(!song.shuffling)),
            Control::Previous => self.send(Command::Previous),
            Control::PlayPause => self.send(Command::PlayPause),
            Control::Next => self.send(Command::Next),
            Control::Repeat => self.send(Command::Repeat(song.next_repeat())),
            Control::Back => self.skip(&song, -SKIP_MS),
            Control::Forward => self.skip(&song, SKIP_MS),
        }
    }

    fn skip(&self, song: &Playback, change_ms: i64) {
        let end = song.track.duration_ms.max(0);
        self.seek((song.position_ms() + change_ms).clamp(0, end));
    }

    fn seek(&self, position_ms: i64) {
        self.sync.lock().unwrap().seek(position_ms);
        self.send(Command::Seek(position_ms));
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("thread pemutar sudah berhenti");
        }
    }
}
