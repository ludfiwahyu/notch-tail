//! Pengendali aplikasi: menerima pesan jendela, menyimpan pengaturan, dan menggerakkan notch.

mod autostart;
mod tray;

use autostart::Autostart;
use tray::Tray;

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notch_tail_core::app::menu::{self, Choice};
use notch_tail_core::features::lyrics::editor::page::Action as EditorAction;
use notch_tail_core::features::lyrics::lrc;
use notch_tail_core::features::music::sync;
use notch_tail_core::features::shelf::strip::Target;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Owned, Result, init_sta, w};

use crate::components::panel::Panel;
use crate::components::popup::{Place, Popup};
use crate::features::battery;
use crate::features::hud::media_keys::{self, MediaKeys};
use crate::features::hud::{Kind, SAMPLE_LEVEL, levels};
use crate::features::lyrics::editor::Editor;
use crate::features::lyrics::overlay::Overlay;
use crate::features::music::{self, Command, Playback};
use crate::features::shelf::share::{self, Sharing};
use crate::features::shelf::{self, Item, Shelf, drag};
use crate::features::update::swap::{self, Quiet};
use crate::features::update::{self, Exe, Status, Updater, Version};
use crate::notch::{Action, Notch, displays, tallest_lyrics};
use crate::settings::page::{Facts, Request};
use crate::settings::shortcuts::{self, Shortcuts};
use crate::settings::window::Preferences;
use crate::settings::{self, Control, PLATFORM, Preview, Sample, Settings, ShortcutAction};
use crate::utils::ole::Ole;
use crate::utils::window::{self, notches};
use crate::utils::{apps, files};

/// Jarak antar pengecekan baris lirik dan kursor.
const TICK_MS: u32 = 50;
const TICK: usize = 1;
/// Jarak gambar selama Windows menjalankan jendela pilihan file atau seretan, sehingga `listen`
/// berhenti.
const DRAWING_MS: u32 = 15;
const DRAWING: usize = 2;
/// Tombol mundur dan maju.
const SKIP_MS: i64 = 15_000;
/// Layar yang mati tidak membuat gambar ditunggu, jadi jaraknya dibatasi di sini.
const SHORTEST_FRAME: Duration = Duration::from_millis(4);
const OFFSET_STEP_MS: i64 = 100;

pub struct App {
    /// Jendela notch pertama, yang menerima pesan dari timer, tray, dan pintasan.
    window: HWND,
    /// Diberikan ke jendela yang dibuat belakangan, supaya pesannya sampai ke sini.
    me: Rc<OnceCell<Weak<Self>>>,
    tray: Tray,
    autostart: Autostart,
    shortcuts: Shortcuts,
    /// Ada selama HUD-nya menyala dan notch terlihat.
    media_keys: RefCell<Option<MediaKeys>>,
    brightness: RefCell<levels::Watch>,
    /// Satu untuk setiap layar yang dipakai. Yang pertama selalu ada.
    notches: RefCell<Vec<Notch>>,
    shelf: Rc<Shelf>,
    /// Jendela Bagikan yang terakhir dibuka.
    sharing: RefCell<Option<Sharing>>,
    /// Isi yang sedang disiapkan di thread lain untuk dibagikan.
    package: RefCell<Option<Receiver<share::Package>>>,
    /// Lirik yang melayang di luar notch.
    overlay: RefCell<Overlay>,
    /// Jendela pengaturan, sejak pertama kali dibuka.
    preferences: OnceCell<Preferences>,
    /// Editor lirik yang terakhir dibuka.
    editor: RefCell<Option<Rc<Editor>>>,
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
    /// Menu atau pertanyaan, sejak pertama kali dibuka.
    popup: OnceCell<Popup<Choice>>,
    topic: RefCell<Topic>,
    /// Windows sedang menjalankan pemindahan jendela, jadi `listen` berhenti.
    waiting: Cell<bool>,
    /// Sama seperti `waiting`, tetapi dimulai oleh aplikasi ini lewat `modal`.
    modal: Cell<bool>,
    updater: Updater,
    quiet: RefCell<Quiet>,
    /// Aplikasinya dibuka lagi setelah keluar, dengan versi yang baru dipasang.
    reopens: Cell<bool>,
}

/// Isi popup-nya.
#[derive(Clone, Default)]
enum Topic {
    #[default]
    Menu,
    /// Rincian baterai.
    Battery,
    /// Pertanyaan sebelum lirik hasil edit lagu dengan ID ini dibuang.
    Discard(String),
    /// Pertanyaan sebelum perubahan di editor lirik hilang.
    Unsaved(Leaving),
}

/// Yang akan menutup editor lirik.
#[derive(Clone, Copy)]
enum Leaving {
    Editor,
    /// Aplikasinya keluar.
    App,
    /// Aplikasinya keluar, lalu dibuka lagi dengan versi yang baru dipasang.
    Version,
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
    let _ole = Ole::start()?;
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
        let panel = notch_panel(&me, 0)?;
        let window = panel.window;
        // SAFETY: jendelanya baru saja dibuat.
        unsafe { SetTimer(Some(window), TICK, TICK_MS, None) };

        let settings = settings::load();
        let platform = Arc::new(music::Windows);
        let cache_dir = settings::cache_dir();
        let (sync, commands) = sync::start(platform, cache_dir.clone());
        sync.lock().unwrap().source = settings.source;
        let updater = update::start(Version::current(), Box::new(exe), settings.auto_update);
        let mut overlay = Overlay::new(overlay_panel(&me)?)?;
        overlay.configure(&settings);
        let shelf = Rc::new(Shelf::load(settings::shelf_path()));
        let notch = new_notch(panel, &shelf)?;
        let app = Rc::new(Self {
            window,
            me: Rc::clone(&me),
            tray: Tray::new(window, settings.menu_icon),
            autostart: Autostart::new(),
            shortcuts: Shortcuts::new(window),
            media_keys: RefCell::default(),
            brightness: RefCell::default(),
            notches: RefCell::new(vec![notch]),
            shelf,
            sharing: RefCell::default(),
            package: RefCell::default(),
            overlay: RefCell::new(overlay),
            preferences: OnceCell::new(),
            editor: RefCell::default(),
            settings: RefCell::new(settings),
            settings_path: settings::path(),
            cache_dir,
            sync,
            commands,
            screens_changed: Cell::new(true),
            failed: Cell::default(),
            popup: OnceCell::new(),
            topic: RefCell::default(),
            waiting: Cell::default(),
            modal: Cell::default(),
            updater,
            quiet: RefCell::default(),
            reopens: Cell::default(),
        });
        me.set(Rc::downgrade(&app))
            .unwrap_or_else(|_| unreachable!("baru saja dibuat"));
        app.follow_shortcuts();
        Ok(app)
    }

    /// Satu notch untuk setiap layar yang dipilih di pengaturan.
    fn follow_screens(&self) -> Result<()> {
        let settings = self.settings.borrow();
        let mut places = displays::places(&settings, tallest_lyrics()).into_iter();
        let mut notches = self.notches.borrow_mut();
        // Notch pertama tetap ada walaupun tidak ada layar untuknya.
        notches.truncate(places.len().max(1));
        while notches.len() < places.len() {
            let panel = notch_panel(&self.me, notches.len())?;
            notches.push(new_notch(panel, &self.shelf)?);
        }
        for notch in &mut *notches {
            notch.move_to(places.next(), &settings)?;
        }
        Ok(())
    }

    /// Selama pintasannya direkam di pengaturan, tidak ada yang berlaku.
    fn follow_shortcuts(&self) {
        let preferences = self.preferences.get();
        if preferences.is_some_and(Preferences::is_recording) {
            self.shortcuts.set(&[]);
        } else {
            self.shortcuts.set(&self.settings.borrow().shortcuts);
        }
    }

    /// Mengambil alih tombol volume selama HUD-nya menyala, dan menampilkan kecerahan yang baru
    /// diubah. Selama notch tersembunyi, tombolnya kembali ke Windows.
    fn follow_levels(&self) {
        let wanted =
            self.settings.borrow().hud && !self.notches.borrow().iter().all(Notch::is_hidden);
        let mut keys = self.media_keys.borrow_mut();
        if wanted != keys.is_some() {
            *keys = wanted.then(|| MediaKeys::start(self.window));
        }
        drop(keys);
        if !wanted {
            return;
        }
        let now = Instant::now();
        let read = || levels::read(Kind::Brightness);
        let changed = self.brightness.borrow_mut().update(read, now);
        if let Some(level) = changed {
            self.show_level(Kind::Brightness, level, now);
        }
    }

    /// Menampilkan volume atau kecerahan di semua notch. `level` antara 0 dan 1.
    fn show_level(&self, kind: Kind, level: f32, now: Instant) {
        for notch in &mut *self.notches.borrow_mut() {
            notch.show_level(kind, level, now);
        }
    }

    /// Notch di layar yang sedang dipakai.
    fn with_notch<T>(&self, act: impl FnOnce(&mut Notch) -> T) -> T {
        let mut notches = self.notches.borrow_mut();
        let used = notches.iter().position(Notch::has_cursor);
        act(&mut notches[used.unwrap_or(0)])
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
                    if message.message == WM_KEYDOWN && self.takes_key(&message) {
                        continue;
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
            let popup = self.popup.get();
            let popup = popup.filter(|popup| popup.is_moving(started));
            if let Some(popup) = popup {
                popup.draw(started);
            }
            let next = self.next_frame(started);
            let wait = match next {
                _ if (preferences.is_some() || popup.is_some()) && next != Some(Duration::ZERO) => {
                    Some(1)
                }
                Some(Duration::ZERO) => None,
                Some(wait) => Some(wait.as_millis() as u32 + 1),
                None => Some(INFINITE),
            };
            let wait = wait.unwrap_or_else(|| {
                self.draw_notches(started);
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

    /// Kapan gambar berikutnya dibutuhkan salah satu notch atau lirik yang melayang.
    fn next_frame(&self, now: Instant) -> Option<Duration> {
        if self.overlay.borrow().is_moving(now) {
            return Some(Duration::ZERO);
        }
        let notches = self.notches.borrow();
        notches
            .iter()
            .filter_map(|notch| notch.next_frame(now))
            .min()
    }

    fn draw_notches(&self, now: Instant) {
        for notch in &mut *self.notches.borrow_mut() {
            if notch.next_frame(now) == Some(Duration::ZERO) {
                notch.draw(now);
            }
        }
        let mut overlay = self.overlay.borrow_mut();
        if overlay.is_moving(now) {
            overlay.draw(now);
        }
    }

    /// Jendela pengaturan, bila ada isinya yang sedang bergerak.
    fn moving_preferences(&self, now: Instant) -> Option<&Preferences> {
        let preferences = self.preferences.get()?;
        (preferences.is_open() && preferences.is_moving(now)).then_some(preferences)
    }

    /// Pesan untuk jendela notch ke-`index`. `None` berarti pesannya diteruskan ke Windows.
    fn receive(
        &self,
        index: usize,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match message {
            WM_TIMER if wparam.0 == TICK => {
                // Hanya di sini, karena notch yang menerima pesan lain tidak boleh ikut dihapus.
                if !self.modal.get()
                    && self.screens_changed.take()
                    && let Err(error) = self.follow_screens()
                {
                    eprintln!("notch gagal dipindah: {error}");
                }
                self.follow_levels();
                self.follow_shelf();
                self.tick();
            }
            WM_TIMER if wparam.0 == DRAWING => self.draw_notches(Instant::now()),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN if self.open_popup_now().is_some() => {
                // Notch tidak mengambil fokus, jadi popup-nya tidak tertutup sendiri.
                self.open_popup_now().into_iter().for_each(Popup::close);
            }
            WM_LBUTTONDOWN => {
                self.act(index, Notch::press);
                self.tick();
            }
            WM_MOUSEMOVE => self.act(index, Notch::drag),
            WM_LBUTTONUP => {
                self.act(index, Notch::release);
                self.tick();
            }
            WM_MOUSEWHEEL => {
                let now = Instant::now();
                if let Some(notch) = self.notches.borrow_mut().get_mut(index) {
                    notch.scroll(notches(wparam), now);
                }
                self.tick();
            }
            WM_MOUSEHWHEEL => {
                let now = Instant::now();
                if let Some(notch) = self.notches.borrow_mut().get_mut(index) {
                    notch.scroll_shelf(notches(wparam), now);
                }
            }
            WM_HOTKEY => {
                let now = Instant::now();
                match shortcuts::pressed(wparam) {
                    Some(ShortcutAction::Peek) => self.with_notch(|notch| notch.toggle_peek(now)),
                    Some(ShortcutAction::Open) => self.with_notch(|notch| notch.toggle_open(now)),
                    None => {
                        let option_key = self.settings.borrow().option_key;
                        if let Some((kind, level)) = media_keys::handle(wparam, option_key) {
                            self.show_level(kind, level, now);
                        }
                    }
                }
                self.tick();
            }
            WM_RBUTTONUP => self.open_menu(window::cursor()),
            tray::CALLBACK => {
                if let Some(place) = tray::requested_at(wparam, lparam) {
                    self.open_menu(place);
                }
            }
            _ if message == self.tray.taskbar_created => self.tray.restore(),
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
            WM_DESTROY => self.finish(Leaving::App),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Pesan untuk lirik yang melayang. Hasilnya sama seperti `receive`.
    fn receive_overlay(&self, message: u32) -> Option<LRESULT> {
        match message {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN if self.open_popup_now().is_some() => {
                self.open_popup_now().into_iter().for_each(Popup::close);
            }
            WM_LBUTTONDOWN => self.overlay.borrow().press(),
            WM_MOUSEMOVE => {
                let dragged = self.overlay.borrow().moved();
                if dragged {
                    self.drag_lyrics();
                }
            }
            WM_LBUTTONUP => {
                let dragged = self.overlay.borrow().release();
                if dragged {
                    self.drop_lyrics();
                }
            }
            WM_RBUTTONUP => self.open_menu(window::cursor()),
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Lirik diseret keluar dari notch, atau sedang melayang dan diseret ke tempat lain.
    fn drag_lyrics(&self) {
        let floats = self.settings.borrow().overlay;
        if !floats {
            self.change(|settings| settings.overlay = true);
        }
        let returning = self.takes_lyrics();
        if let Err(error) = self.overlay.borrow_mut().drag(returning) {
            eprintln!("lirik melayang gagal dipindah: {error}");
        }
    }

    /// Dilepas di dekat notch, liriknya kembali ke notch.
    fn drop_lyrics(&self) {
        let returned = self.takes_lyrics();
        let top = self.overlay.borrow_mut().drop();
        self.change(|settings| {
            if returned {
                settings.overlay = false;
            } else {
                settings.overlay_position = Some([top.x, top.y]);
            }
        });
    }

    /// Salah satu notch menerima lirik yang dilepas di letak kursor sekarang.
    fn takes_lyrics(&self) -> bool {
        let notches = self.notches.borrow();
        notches
            .iter()
            .any(|notch| notch.accepts_lyrics(window::cursor()))
    }

    /// Menjalankan akibat mouse di notch ke-`index`.
    fn act(&self, index: usize, act: impl FnOnce(&mut Notch) -> Option<Action>) {
        let action = self.notches.borrow_mut().get_mut(index).and_then(act);
        if let Some(action) = action {
            self.perform(action);
        }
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
        self.follow_shortcuts();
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
        let lowest = self.with_notch(|notch| notch.lowest());
        let settings = self.settings.borrow().clone();
        preferences.open(&settings, self.facts(&settings), lowest);
        self.tick();
    }

    /// Editor lirik, bila sedang terbuka.
    fn editor(&self) -> Option<Rc<Editor>> {
        let editor = self.editor.borrow().clone();
        editor.filter(|editor| editor.is_open())
    }

    fn open_editor(&self) {
        let editor = match self.editor() {
            Some(editor) => editor,
            // Dibuat lagi setiap kali dibuka, supaya bahasanya sesuai pengaturan.
            None => match self.new_editor() {
                Ok(editor) => editor,
                Err(error) => {
                    eprintln!("editor lirik gagal dibuka: {error}");
                    return;
                }
            },
        };
        let lowest = self.with_notch(|notch| notch.lowest());
        // Liriknya sudah ada saat jendelanya muncul.
        self.follow_editor(&editor);
        editor.open(lowest);
        self.tick();
    }

    fn new_editor(&self) -> Result<Rc<Editor>> {
        let receiver = Rc::clone(&self.me);
        let editor = Editor::new(
            self.settings.borrow().language.strings(),
            Arc::clone(&self.sync),
            self.commands.clone(),
            self.cache_dir.clone(),
            Box::new(move |message, wparam, lparam| {
                let app = receiver.get()?.upgrade()?;
                app.receive_editor(message, wparam, lparam)
            }),
        )?;
        let editor = Rc::new(editor);
        let old = self.editor.replace(Some(Rc::clone(&editor)));
        // Jendela yang dihancurkan masih mengirim pesan, yang membaca `self.editor`.
        drop(old);
        Ok(editor)
    }

    /// Pesan untuk editor lirik. Hasilnya sama seperti `receive`.
    fn receive_editor(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ENTERSIZEMOVE => self.waiting.set(true),
            WM_EXITSIZEMOVE => self.waiting.set(false),
            // Windows akan dimatikan. Pertanyaannya terlihat bila pengguna membatalkannya.
            WM_QUERYENDSESSION if self.has_changes() => {
                self.leave(Leaving::App);
                return Some(LRESULT(0));
            }
            _ => {}
        }
        let editor = self.editor.borrow().clone()?;
        let (result, action) = editor.receive(message, wparam, lparam);
        if let Some(action) = action {
            self.grant_editor(action);
        }
        result
    }

    /// Tombol untuk editor lirik, sebelum sampai ke kotak teksnya.
    fn takes_key(&self, message: &MSG) -> bool {
        let Some(editor) = self.editor() else {
            return false;
        };
        let key = VIRTUAL_KEY(message.wParam.0 as u16);
        let (taken, action) = editor.key(message.hwnd, key);
        if let Some(action) = action {
            self.grant_editor(action);
        }
        taken
    }

    /// Yang diminta pengguna di editor lirik, di luar mengubah isinya.
    fn grant_editor(&self, action: EditorAction) {
        match action {
            EditorAction::Close => self.leave(Leaving::Editor),
            EditorAction::PlayPause => self.control(Control::PlayPause),
            EditorAction::Refetch => self.refetch(),
            // Sudah dikerjakan editornya.
            EditorAction::Search
            | EditorAction::Choose(_)
            | EditorAction::PlayLine
            | EditorAction::Stamp
            | EditorAction::Shift(_)
            | EditorAction::Save => {}
        }
    }

    fn follow_editor(&self, editor: &Editor) {
        let (playback, lyrics) = {
            let state = self.sync.lock().unwrap();
            (state.playback().cloned(), state.lyrics)
        };
        let offset_ms = self.settings.borrow().offset_ms;
        editor.follow(playback.as_ref(), lyrics, offset_ms);
    }

    fn has_changes(&self) -> bool {
        self.editor().is_some_and(|editor| editor.has_changes())
    }

    /// Menutup editor lirik, atau seluruh aplikasinya. Perubahan yang belum disimpan ditanyakan dulu.
    fn leave(&self, leaving: Leaving) {
        match self.editor().filter(|editor| editor.has_changes()) {
            Some(editor) => {
                let (x, y) = editor.question_place();
                self.open_popup(Topic::Unsaved(leaving), Place::Top(x, y));
            }
            None => self.finish(leaving),
        }
    }

    fn finish(&self, leaving: Leaving) {
        if let Leaving::Editor = leaving {
            if let Some(editor) = self.editor() {
                editor.close();
            }
            return;
        }
        self.reopens.set(matches!(leaving, Leaving::Version));
        // SAFETY: hanya mengirim pesan ke thread ini.
        unsafe { PostQuitMessage(0) };
    }

    fn facts(&self, settings: &Settings) -> Facts {
        Facts {
            displays: displays::list(settings.language.strings().display),
            login: self.autostart.is_on(),
            ..Facts::new(&PLATFORM)
        }
    }

    /// Yang diminta pengguna di jendela pengaturan.
    fn grant(&self, request: Request) {
        match request {
            Request::Change(change) => self.change(change),
            Request::Login(on) => self.open_at_login(on),
            Request::Visit(address) => visit(address),
            // Belum ada fitur di Windows yang membutuhkan izin.
            Request::Permit(_) => {}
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
        // Jendela lain bisa mengambil alih mouse sebelum tombolnya dilepas.
        let dragged = self.overlay.borrow().is_dragged();
        if dragged && !window::is_pressed() {
            self.drop_lyrics();
        }
        if let Some(popup) = self.open_popup_now() {
            popup.watch();
        }
        if let Some(editor) = self.editor() {
            self.follow_editor(&editor);
        }
        let popup = self.open_popup_now();
        if let Some(popup) = popup {
            popup.refresh(self.popup_items());
        }
        let preferences = self.preferences.get();
        let mut notches = self.notches.borrow_mut();
        let settings = self.settings.borrow();
        // Lirik yang melayang tidak ada di notch, jadi notch-nya tidak perlu terbuka.
        let shows_lyrics = preferences.is_some_and(Preferences::shows_lyrics);
        let preview = if shows_lyrics && settings.overlay {
            Some(Preview::Closed)
        } else {
            preferences.and_then(Preferences::preview)
        };
        let updated = notches.iter_mut().try_for_each(|notch| {
            notch.menu_open = popup.is_some();
            notch.preview = preview;
            notch.update(&self.sync.lock().unwrap(), &settings, now)
        });
        let updated = updated.and_then(|()| {
            let (mut overlay, state) = (self.overlay.borrow_mut(), self.sync.lock().unwrap());
            overlay.update(&state, &settings, shows_lyrics, now)
        });
        match updated {
            Ok(()) => self.failed.set(false),
            Err(error) => {
                if !self.failed.replace(true) {
                    eprintln!("notch gagal diperbarui: {error}");
                }
            }
        }
        let configuring = preferences.is_some_and(Preferences::is_open);
        let open = notches.iter().any(Notch::is_open)
            || popup.is_some()
            || configuring
            || self.modal.get()
            || self.editor().is_some();
        drop(notches);
        if self.waiting.get() {
            self.draw_notches(now);
            if let Some(preferences) = self.moving_preferences(now) {
                preferences.draw(now);
            }
        }
        let automatic = settings.auto_update;
        drop(settings);
        self.follow_update(automatic, open, now);
    }

    /// Membuka versi yang baru dipasang saat tidak ada lagu dan notch tidak dipakai.
    fn follow_update(&self, automatic: bool, open: bool, now: Instant) {
        let ready = automatic && matches!(self.updater.status(), Status::Ready(_));
        let playing = |state: &sync::State| state.playback().is_some_and(|song| song.playing);
        let busy = open || playing(&self.sync.lock().unwrap());
        if self.quiet.borrow_mut().is_due(ready, busy, now) {
            self.leave(Leaving::Version);
        }
    }

    fn perform(&self, action: Action) {
        match action {
            Action::Control(control) => self.control(control),
            Action::Seek(position) => self.seek(position),
            Action::Volume(percent) => {
                self.sync.lock().unwrap().set_volume(percent);
                self.send(Command::Volume(percent));
            }
            Action::Level(kind, percent) => {
                let level = percent as f32 / 100.0;
                levels::set(kind, level);
                if kind == Kind::Brightness {
                    self.brightness.borrow_mut().set(level);
                }
            }
            Action::Battery => {
                let below = self.with_notch(|notch| notch.below_battery());
                if let Some((x, y)) = below {
                    self.open_popup(Topic::Battery, Place::Top(x, y));
                }
            }
            Action::OpenPlayer => {
                let song = self.sync.lock().unwrap().playback().cloned();
                if let Some(song) = song {
                    apps::open(&song.app);
                }
            }
            Action::Refetch => self.refetch(),
            Action::Mirror => self.with_notch(Notch::toggle_mirror),
            Action::TapMirror => {
                if self.with_notch(Notch::tap_mirror) {
                    visit("ms-settings:privacy-webcam");
                }
            }
            // Notch berpindah tab sendiri.
            Action::Tab(_) => {}
            Action::ShareFiles => self.choose_files(),
            Action::OpenItems => {
                let items = self.with_notch(|notch| notch.selected_items());
                items.iter().for_each(open_item);
            }
            Action::CarryItems => self.carry_items(),
            Action::Settings => self.open_settings(),
            Action::DragLyrics => self.drag_lyrics(),
            Action::DropLyrics => self.drop_lyrics(),
        }
    }

    /// Menjalankan jendela milik Windows yang baru selesai setelah ditutup pengguna. Notch tetap
    /// bergerak selama itu. `None` bila masih ada jendela lain yang seperti itu.
    fn modal<T>(&self, run: impl FnOnce() -> T) -> Option<T> {
        if self.modal.replace(true) {
            return None;
        }
        // SAFETY: jendelanya milik aplikasi ini.
        unsafe { SetTimer(Some(self.window), DRAWING, DRAWING_MS, None) };
        let result = run();
        // SAFETY: sama seperti di atas.
        let _ = unsafe { KillTimer(Some(self.window), DRAWING) };
        self.modal.set(false);
        Some(result)
    }

    /// Isi rak yang baru dilepas di notch, dan yang sudah siap dibagikan.
    fn follow_shelf(&self) {
        let dropped: Vec<_> = {
            let notches = self.notches.borrow();
            notches.iter().filter_map(Notch::take_drop).collect()
        };
        for (target, items) in dropped {
            match target {
                Target::Shelf => self.shelf.store.borrow_mut().add(items),
                Target::Share => self.share(items),
            }
        }
        let ready = self.package.borrow().as_ref().map(Receiver::try_recv);
        match ready {
            Some(Ok(package)) => {
                self.package.take();
                self.open_sharing(package);
            }
            // Thread-nya berhenti karena isinya tidak bisa dibagikan.
            Some(Err(TryRecvError::Disconnected)) => drop(self.package.take()),
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }

    /// Menyiapkan isinya di thread lain, lalu membuka jendela Bagikan.
    fn share(&self, items: Vec<Item>) {
        if !items.is_empty() {
            self.package.replace(Some(share::prepare(items)));
        }
    }

    fn open_sharing(&self, package: share::Package) {
        let window = self.with_notch(|notch| notch.window());
        // Yang lama dilepas dulu, supaya isinya tidak tertukar.
        self.sharing.take();
        match Sharing::open(window, package) {
            Ok(sharing) => drop(self.sharing.replace(Some(sharing))),
            Err(error) => eprintln!("jendela Bagikan gagal dibuka: {error}"),
        }
    }

    /// Memilih file untuk dibagikan.
    fn choose_files(&self) {
        let window = self.with_notch(|notch| notch.window());
        if let Some(Ok(paths)) = self.modal(|| files::choose(window)) {
            self.share(paths.into_iter().map(shelf::data::file).collect());
        }
    }

    /// Item yang terpilih dibawa dengan mouse sampai tombolnya dilepas.
    fn carry_items(&self) {
        let (window, items, ids, stamp) = self.with_notch(|notch| {
            let ids = notch.selection().ids().clone();
            (notch.window(), notch.selected_items(), ids, notch.stamp())
        });
        let Some(stamp) = stamp.filter(|_| !items.is_empty()) else {
            return;
        };
        let (copy_only, removes) = {
            let settings = self.settings.borrow();
            (settings.copy_on_drag, settings.remove_after_drag)
        };
        self.shelf.carried.replace(items.clone());
        let taken = self.modal(|| drag::carry(window, &items, &stamp, copy_only));
        self.shelf.carried.take();
        let mut store = self.shelf.store.borrow_mut();
        match taken {
            Some(Ok(true)) if removes => store.remove(&ids),
            // File yang dipindah oleh aplikasi tujuan tidak lagi di tempatnya.
            Some(Ok(_)) => store.clean_up(),
            Some(Err(error)) => eprintln!("isi rak gagal dibawa: {error}"),
            None => {}
        }
    }

    fn open_menu(&self, (x, y): (i32, i32)) {
        self.open_popup(Topic::Menu, Place::Corner(x, y));
    }

    fn open_popup(&self, topic: Topic, place: Place) {
        self.topic.replace(topic);
        let popup = match self.popup.get() {
            Some(popup) => popup,
            None => {
                let receiver = Rc::clone(&self.me);
                let created = Popup::new(Box::new(move |message, wparam, lparam| {
                    let app = receiver.get()?.upgrade()?;
                    app.receive_popup(message, wparam, lparam)
                }));
                match created {
                    Ok(created) => self.popup.get_or_init(|| created),
                    Err(error) => {
                        eprintln!("popup gagal dibuat: {error}");
                        return;
                    }
                }
            }
        };
        if let Err(error) = popup.open(self.popup_items(), place) {
            eprintln!("popup gagal dibuka: {error}");
        }
        self.tick();
    }

    fn popup_items(&self) -> Vec<menu::Item> {
        let settings = self.settings.borrow();
        let text = settings.language.strings();
        match &*self.topic.borrow() {
            Topic::Discard(_) => return menu::discard_question(text),
            Topic::Unsaved(_) => return menu::unsaved_question(text),
            Topic::Battery => {
                if let Some(battery) = battery::read() {
                    return menu::battery(battery, text);
                }
            }
            Topic::Menu => {}
        }
        let state = self.sync.lock().unwrap();
        menu::items(menu::Facts {
            settings: &settings,
            status: state.status(text),
            has_song: state.playback().is_some(),
            opens_at_login: self.autostart.is_on(),
            update: &self.updater.status(),
            updatable: Version::current().is_some(),
        })
    }

    /// Popup, bila sedang terbuka.
    fn open_popup_now(&self) -> Option<&Popup<Choice>> {
        self.popup.get().filter(|popup| popup.is_open())
    }

    /// Pesan untuk popup. Hasilnya sama seperti `receive`.
    fn receive_popup(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let (result, choice) = self.popup.get()?.receive(message, wparam, lparam);
        if let Some(choice) = choice {
            self.choose(choice);
            self.tick();
        }
        result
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
            Choice::Discard => {
                if let Topic::Discard(track_id) = self.topic.take() {
                    self.fetch_again(&track_id);
                }
            }
            Choice::Save | Choice::DoNotSave => {
                let Topic::Unsaved(leaving) = self.topic.take() else {
                    return;
                };
                if choice == Choice::Save {
                    self.editor().iter().for_each(|editor| editor.save());
                    // Gagal disimpan, dan editornya menulis sebabnya.
                    if self.has_changes() {
                        return;
                    }
                }
                self.finish(leaving);
            }
            Choice::Overlay => self.change(|settings| settings.overlay = !settings.overlay),
            Choice::Edit => self.open_editor(),
            Choice::Settings => self.open_settings(),
            Choice::BatterySettings => visit("ms-settings:batterysaver"),
            Choice::Language(language) => self.change(|settings| settings.language = language),
            Choice::OpenAtLogin => self.open_at_login(!self.autostart.is_on()),
            Choice::AutoUpdate => {
                self.change(|settings| settings.auto_update = !settings.auto_update);
            }
            Choice::CheckUpdate => self.updater.check_now(),
            Choice::Reopen => self.leave(Leaving::Version),
            Choice::Quit => self.leave(Leaving::App),
        }
    }

    /// Mengubah pengaturan, menyimpannya, dan langsung memperlihatkan hasilnya.
    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let (old, new) = {
            let mut settings = self.settings.borrow_mut();
            let old = settings.clone();
            change(&mut settings);
            settings.save(&self.settings_path);
            (old, settings.clone())
        };
        if old.auto_update != new.auto_update {
            self.updater.set_automatic(new.auto_update);
        }
        self.sync.lock().unwrap().source = new.source;
        self.tray.show(new.menu_icon);
        self.overlay.borrow_mut().configure(&new);
        let screens = |settings: &Settings| {
            (
                settings.display.clone(),
                settings.all_displays,
                settings.switch_display,
                settings.hide_in_recordings,
                (settings.plain_height, settings.custom_plain_height),
            )
        };
        if screens(&old) != screens(&new) {
            self.screens_changed.set(true);
        }
        let now = Instant::now();
        match new.sample_since(&old) {
            Some(Sample::Title) => self.with_notch(|notch| notch.show_title(now)),
            Some(Sample::Level) => {
                self.with_notch(|notch| notch.show_level(Kind::Volume, SAMPLE_LEVEL, now));
            }
            None => {}
        }
        self.follow_shortcuts();
        self.refresh_preferences();
        self.tick();
    }

    /// Mencari lagi lirik lagu ini. Hasil edit pengguna tidak dibuang tanpa bertanya dulu.
    fn refetch(&self) {
        let song = self.sync.lock().unwrap().playback().cloned();
        let Some(track_id) = song.map(|song| song.track.id) else {
            return;
        };
        let saved = lrc::saved(&self.cache_dir, &track_id);
        let was_edited = saved.is_some_and(|lrc| lrc::origin(&lrc).is_none());
        let editor = self.editor();
        let editor = editor.filter(|editor| editor.is_editing(&track_id));
        if !was_edited && !editor.as_ref().is_some_and(|editor| editor.has_changes()) {
            self.fetch_again(&track_id);
            return;
        }
        let (x, y) = match editor {
            Some(editor) => editor.question_place(),
            None => {
                let lowest = self.with_notch(|notch| notch.lowest());
                lowest.map_or_else(window::cursor, |(screen, lowest)| {
                    ((screen.left + screen.right) / 2, lowest)
                })
            }
        };
        self.open_popup(Topic::Discard(track_id), Place::Top(x, y));
    }

    /// Mencari lirik tanpa memakai yang sudah disimpan.
    fn fetch_again(&self, track_id: &str) {
        if let Err(error) = lrc::forget(&self.cache_dir, track_id) {
            eprintln!("gagal menghapus lirik: {error}");
        }
        let editor = self.editor();
        if let Some(editor) = editor.filter(|editor| editor.is_editing(track_id)) {
            editor.discard();
        }
        let mut state = self.sync.lock().unwrap();
        // Lagunya bisa berganti selama pertanyaannya terbuka.
        if state
            .playback()
            .is_some_and(|song| song.track.id == track_id)
        {
            state.reload();
        }
    }

    fn control(&self, control: Control) {
        let song = self.sync.lock().unwrap().playback().cloned();
        let Some(song) = song else {
            return;
        };
        match control {
            // Slider volumenya dibuka oleh notch sendiri.
            Control::Empty | Control::Volume => {}
            Control::Favorite => {
                if let Some(favorite) = song.favorite {
                    self.send(Command::Favorite(!favorite));
                }
            }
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

/// Jendela notch ke-`index`, yang pesannya diteruskan ke `App::receive`.
fn notch_panel(me: &Rc<OnceCell<Weak<App>>>, index: usize) -> Result<Panel> {
    let receiver = Rc::clone(me);
    Panel::new(Box::new(move |message, wparam, lparam| {
        let app = receiver.get()?.upgrade()?;
        app.receive(index, message, wparam, lparam)
    }))
}

/// Jendela lirik yang melayang, yang pesannya diteruskan ke `App::receive_overlay`.
fn overlay_panel(me: &Rc<OnceCell<Weak<App>>>) -> Result<Panel> {
    let receiver = Rc::clone(me);
    Panel::new(Box::new(move |message, _, _| {
        receiver.get()?.upgrade()?.receive_overlay(message)
    }))
}

fn new_notch(panel: Panel, shelf: &Rc<Shelf>) -> Result<Notch> {
    let mut notch = Notch::new(panel, Rc::clone(shelf))?;
    notch.accept_drops(shelf);
    Ok(notch)
}

/// Membuka sebuah alamat, atau halaman pengaturan Windows.
fn visit(address: &str) {
    open(&HSTRING::from(address));
}

/// Membuka file atau tautan dari rak dengan aplikasi bawaannya. Teks tidak bisa dibuka.
fn open_item(item: &Item) {
    match item {
        Item::File { path, .. } => open(&HSTRING::from(&**path)),
        Item::Link { url } => visit(url),
        Item::Text { .. } => {}
    }
}

fn open(address: &HSTRING) {
    // SAFETY: alamatnya ada sampai fungsinya selesai.
    unsafe { ShellExecuteW(None, w!("open"), address, None, None, SW_SHOWNORMAL) };
}
