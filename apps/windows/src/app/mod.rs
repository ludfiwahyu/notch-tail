//! Pengendali aplikasi: menerima pesan jendela, menyimpan pengaturan, dan menggerakkan notch.

mod autostart;
mod tray;

use autostart::Autostart;
use tray::{Choice, Tray};

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::music::sync;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Owned, Result, init_sta, w};

use crate::features::music::{self, Command, Playback};
use crate::features::update::swap::{self, Quiet};
use crate::features::update::{self, Exe, Status, Updater, Version};
use crate::notch::panel::Panel;
use crate::notch::{Action, Notch, displays};
use crate::settings::window::{Facts, Preferences, Request};
use crate::settings::{self, Control, Settings};

/// Jarak antar pengecekan baris lirik dan kursor.
const TICK_MS: u32 = 50;
const TICK: usize = 1;
/// Tombol mundur dan maju.
const SKIP_MS: i64 = 15_000;
/// Layar yang mati tidak membuat gambar ditunggu, jadi jaraknya dibatasi di sini.
const SHORTEST_FRAME: Duration = Duration::from_millis(4);
const OFFSET_STEP_MS: i64 = 100;

pub struct App {
    /// Diberikan ke jendela yang dibuat belakangan, supaya pesannya sampai ke sini.
    me: Rc<OnceCell<Weak<Self>>>,
    window: HWND,
    tray: Tray,
    autostart: Autostart,
    notch: RefCell<Notch>,
    /// Jendela pengaturan, sejak pertama kali dibuka.
    preferences: OnceCell<Preferences>,
    settings: RefCell<Settings>,
    settings_path: PathBuf,
    /// Tempat lirik disimpan.
    cache_dir: PathBuf,
    sync: Arc<Mutex<sync::State>>,
    /// Dikirim ke pemutar oleh thread background.
    commands: Sender<Command>,
    /// Susunan layar baru saja berubah.
    screens_changed: Cell<bool>,
    /// Kesalahan terakhir yang sudah ditulis, supaya tidak ditulis tiap tick.
    failed: Cell<bool>,
    menu_open: Cell<bool>,
    /// Windows sedang menjalankan menu, dialog, atau pemindahan jendela, jadi `listen` berhenti.
    waiting: Cell<bool>,
    updater: Updater,
    quiet: RefCell<Quiet>,
    /// Aplikasinya dibuka lagi setelah keluar, dengan versi yang baru dipasang.
    reopens: Cell<bool>,
}

/// Menjalankan aplikasi sampai pengguna keluar. Selesai seketika bila sudah ada yang berjalan.
pub fn run() -> Result<()> {
    // SAFETY: handle-nya baru dibuat, dan hanya dilepas di sini.
    let instance = unsafe {
        let mutex = CreateMutexW(None, false, w!(r"Local\NotchTail"))?;
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let mutex = Owned::new(mutex);
        if exists {
            return Ok(());
        }
        mutex
    };
    let _apartment = init_sta()?;
    let exe = Exe::running()?;
    // Build lokal tidak pernah memasang pembaruan, jadi tidak punya versi lama.
    if Version::current().is_some() {
        swap::clean(exe.old());
    }
    let app = App::new(exe.clone())?;
    app.listen()?;
    if app.reopens.get() {
        drop(app);
        // Versi yang baru langsung keluar bila versi ini masih terhitung berjalan.
        drop(instance);
        exe.open()?;
    }
    Ok(())
}

impl App {
    fn new(exe: Exe) -> Result<Rc<Self>> {
        let me: Rc<OnceCell<Weak<Self>>> = Rc::default();
        let receiver = Rc::clone(&me);
        let panel = Panel::new(Box::new(move |message, wparam, lparam| {
            let app = receiver.get()?.upgrade()?;
            app.receive(message, wparam, lparam)
        }))?;
        let window = panel.window;
        // SAFETY: jendelanya baru saja dibuat.
        unsafe { SetTimer(Some(window), TICK, TICK_MS, None) };

        let settings_path = settings::path();
        let mut settings: Settings = settings::load(&settings_path);
        settings.clamp();
        let platform = Arc::new(music::Windows);
        let cache_dir = settings::cache_dir();
        let (sync, commands) = sync::start(platform, cache_dir.clone());
        let updater = update::start(Version::current(), Box::new(exe), settings.auto_update);
        let app = Rc::new(Self {
            me: Rc::clone(&me),
            window,
            tray: Tray::new(window),
            autostart: Autostart::new(),
            notch: RefCell::new(Notch::new(panel)?),
            preferences: OnceCell::new(),
            settings: RefCell::new(settings),
            settings_path,
            cache_dir,
            sync,
            commands,
            screens_changed: Cell::new(true),
            failed: Cell::default(),
            menu_open: Cell::default(),
            waiting: Cell::default(),
            updater,
            quiet: RefCell::default(),
            reopens: Cell::default(),
        });
        me.set(Rc::downgrade(&app))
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
                    // Membuat WM_CHAR untuk huruf yang diketik.
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            let started = Instant::now();
            let preferences = self.moving_preferences(started);
            if let Some(preferences) = preferences {
                preferences.draw(started);
            }
            let next = self.notch.borrow().next_frame(started);
            let wait = match next {
                _ if preferences.is_some() && next != Some(Duration::ZERO) => Some(1),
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

    /// Jendela pengaturan, bila ada isinya yang sedang bergerak.
    fn moving_preferences(&self, now: Instant) -> Option<&Preferences> {
        let preferences = self.preferences.get()?;
        (preferences.is_open() && preferences.is_moving(now)).then_some(preferences)
    }

    /// Menjalankan yang tidak selesai sebelum pengguna memilih. Sementara itu notch digambar di `tick`.
    fn wait<T>(&self, run: impl FnOnce() -> T) -> T {
        let waited = self.waiting.replace(true);
        let result = run();
        self.waiting.set(waited);
        result
    }

    /// `None` berarti pesannya diteruskan ke Windows.
    fn receive(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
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
            WM_RBUTTONUP => self.open_menu(cursor()),
            tray::CALLBACK => {
                if let Some(place) = tray::requested_at(wparam, lparam) {
                    self.open_menu(place);
                }
            }
            _ if message == self.tray.taskbar_created => self.tray.show(),
            // Klik di notch tidak mengambil fokus dari aplikasi yang sedang dipakai.
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            // Bisa datang selama jendelanya sedang dipindah, jadi ditangani di tick berikutnya.
            WM_DISPLAYCHANGE
            | WM_DPICHANGED
            | WM_SETTINGCHANGE
            | WM_DWMCOLORIZATIONCOLORCHANGED => {
                self.screens_changed.set(true);
                return None;
            }
            WM_DESTROY => self.quit(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Pesan untuk jendela pengaturan. Hasilnya sama seperti `receive`.
    fn receive_settings(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ENTERSIZEMOVE => self.waiting.set(true),
            WM_EXITSIZEMOVE => self.waiting.set(false),
            _ => {}
        }
        let (result, request) = self.preferences.get()?.receive(message, wparam, lparam);
        if let Some(request) = request {
            self.grant(request);
        }
        result
    }

    fn open_settings(&self) {
        let preferences = match self.preferences.get() {
            Some(preferences) => preferences,
            None => {
                let receiver = Rc::clone(&self.me);
                let created = Preferences::new(Box::new(move |message, wparam, lparam| {
                    let app = receiver.get()?.upgrade()?;
                    app.receive_settings(message, wparam, lparam)
                }));
                match created {
                    Ok(created) => self.preferences.get_or_init(|| created),
                    Err(error) => {
                        eprintln!("jendela pengaturan gagal dibuka: {error}");
                        return;
                    }
                }
            }
        };
        let lowest = self.notch.borrow().lowest();
        let settings = self.settings.borrow().clone();
        preferences.open(&settings, self.facts(&settings), lowest);
        self.tick();
    }

    fn facts(&self, settings: &Settings) -> Facts {
        Facts {
            displays: displays::list(settings.language.strings().display),
            login: self.autostart.is_on(),
            ..Facts::default()
        }
    }

    /// Yang diminta pengguna di jendela pengaturan.
    fn grant(&self, request: Request) {
        match request {
            Request::Change(change) => self.change(change),
            Request::Login(on) => self.open_at_login(on),
            Request::Color(color, set) => {
                let preferences = self.preferences.get();
                let chosen = self.wait(|| preferences?.ask_color(color));
                if let Some(chosen) = chosen {
                    self.change(|settings| set(settings, chosen));
                }
            }
            Request::Visit(address) => {
                let address = HSTRING::from(address);
                // SAFETY: alamatnya ada sampai fungsinya selesai.
                unsafe {
                    ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL);
                }
            }
            Request::Close => {
                if let Some(preferences) = self.preferences.get() {
                    preferences.close();
                }
            }
        }
    }

    fn open_at_login(&self, on: bool) {
        if let Err(error) = self.autostart.set(on) {
            eprintln!("buka saat login gagal diubah: {error}");
        }
        self.refresh_preferences();
    }

    /// Jendela pengaturan mengikuti yang diubah di sana atau di menu.
    fn refresh_preferences(&self) {
        if let Some(preferences) = self.preferences.get()
            && preferences.is_open()
        {
            let settings = self.settings.borrow().clone();
            preferences.refresh(&settings, Some(self.facts(&settings)));
        }
    }

    fn tick(&self) {
        let now = Instant::now();
        let preferences = self.preferences.get();
        let mut notch = self.notch.borrow_mut();
        notch.preview = preferences.and_then(Preferences::preview);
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
        let configuring = preferences.is_some_and(Preferences::is_open);
        let open = notch.is_open() || self.menu_open.get() || configuring;
        if self.waiting.get() {
            if notch.next_frame(now) == Some(Duration::ZERO) {
                notch.draw(now);
            }
            if let Some(preferences) = self.moving_preferences(now) {
                preferences.draw(now);
            }
        }
        let automatic = settings.auto_update;
        drop((notch, settings));
        self.follow_update(automatic, open, now);
    }

    /// Membuka versi yang baru dipasang saat tidak ada lagu dan notch tidak dipakai.
    fn follow_update(&self, automatic: bool, open: bool, now: Instant) {
        let ready = automatic && matches!(self.updater.status(), Status::Ready(_));
        let playing = |state: &sync::State| state.playback().is_some_and(|song| song.playing);
        let busy = open || playing(&self.sync.lock().unwrap());
        if self.quiet.borrow_mut().is_due(ready, busy, now) {
            self.reopen();
        }
    }

    fn reopen(&self) {
        self.reopens.set(true);
        self.quit();
    }

    fn quit(&self) {
        // SAFETY: hanya mengirim pesan ke thread ini.
        unsafe { PostQuitMessage(0) };
    }

    fn perform(&self, action: Action) {
        match action {
            Action::Control(control) => self.control(control),
            Action::Seek(position) => self.seek(position),
            Action::Refetch => self.refetch(),
            Action::Settings => self.open_settings(),
        }
    }

    fn open_menu(&self, place: (i32, i32)) {
        // Ikon tray masih bisa diklik selama menunya terbuka.
        if self.menu_open.replace(true) {
            return;
        }
        let items = {
            let settings = self.settings.borrow();
            let state = self.sync.lock().unwrap();
            tray::items(tray::Facts {
                settings: &settings,
                status: state.status(settings.language.strings()),
                has_song: state.playback().is_some(),
                opens_at_login: self.autostart.is_on(),
                update: &self.updater.status(),
                updatable: Version::current().is_some(),
            })
        };
        self.notch.borrow_mut().menu_open = true;
        let choice = self.wait(|| tray::ask(self.window, place, &items));
        self.notch.borrow_mut().menu_open = false;
        self.menu_open.set(false);
        match choice {
            Ok(Some(choice)) => self.choose(choice),
            Ok(None) => {}
            Err(error) => eprintln!("menu gagal dibuka: {error}"),
        }
    }

    fn choose(&self, choice: Choice) {
        match choice {
            Choice::ClosedLyrics => self.change(|settings| {
                settings.closed_lyrics = !settings.closed_lyrics;
            }),
            Choice::Pinyin => self.change(|settings| settings.pinyin = !settings.pinyin),
            Choice::Sooner => self.change(|settings| settings.offset_ms += OFFSET_STEP_MS),
            Choice::Later => self.change(|settings| settings.offset_ms -= OFFSET_STEP_MS),
            Choice::Refetch => self.refetch(),
            Choice::Settings => self.open_settings(),
            Choice::Language(language) => self.change(|settings| settings.language = language),
            Choice::OpenAtLogin => self.open_at_login(!self.autostart.is_on()),
            Choice::AutoUpdate => {
                self.change(|settings| settings.auto_update = !settings.auto_update);
            }
            Choice::CheckUpdate => self.updater.check_now(),
            Choice::Reopen => self.reopen(),
            Choice::Quit => self.quit(),
        }
    }

    /// Mengubah pengaturan, menyimpannya, dan langsung memperlihatkan hasilnya.
    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let (old, new) = {
            let mut settings = self.settings.borrow_mut();
            let old = settings.clone();
            change(&mut settings);
            settings::save(&*settings, &self.settings_path);
            (old, settings.clone())
        };
        if old.auto_update != new.auto_update {
            self.updater.set_automatic(new.auto_update);
        }
        if old.display != new.display {
            self.screens_changed.set(true);
        }
        self.refresh_preferences();
        self.tick();
    }

    /// Mencari lagi lirik lagu ini, tanpa memakai yang sudah disimpan.
    fn refetch(&self) {
        let id = |state: &sync::State| state.playback().map(|song| song.track.id.clone());
        let Some(track_id) = id(&self.sync.lock().unwrap()) else {
            return;
        };
        let saved = lrc::saved(&self.cache_dir, &track_id);
        let was_edited = saved.is_some_and(|lrc| lrc::origin(&lrc).is_none());
        if was_edited && !self.may_discard_lyrics() {
            return;
        }
        if let Err(error) = lrc::forget(&self.cache_dir, &track_id) {
            eprintln!("gagal menghapus lirik: {error}");
        }
        let mut state = self.sync.lock().unwrap();
        // Lagunya bisa berganti selama peringatannya terbuka.
        if id(&state) == Some(track_id) {
            state.reload();
        }
    }

    fn may_discard_lyrics(&self) -> bool {
        let text = self.settings.borrow().language.strings();
        let [warning, title] = [text.refetch_warning, text.refetch_title].map(HSTRING::from);
        let style = MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND;
        // SAFETY: kedua teksnya ada sampai dialognya ditutup.
        unsafe { MessageBoxW(Some(self.window), &warning, &title, style) == IDOK }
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

/// Letak kursor di layar, untuk membuka menu di sana.
fn cursor() -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: `point` hidup selama ditulis. Bila gagal, menunya terbuka di sudut layar.
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}
