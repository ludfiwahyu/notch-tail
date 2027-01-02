//! Isi jendela pengaturan: bagian-bagiannya, dan baris di setiap bagian. Untuk menambah pengaturan,
//! tambahkan barisnya di sini. Jendela dan gambarnya milik setiap aplikasi.

use std::rc::Rc;

use super::*;
use crate::features::music::Tab;
use crate::features::update;
use crate::strings::{AUTHOR_URL, LANGUAGE_NAMES, Strings};

/// Warna pertama setelah pengguna memilih warna aksennya sendiri.
const FIRST_ACCENT: Color = Color(0, 122, 255);
/// Judul video yang lebih panjang dari ini dipotong di popup, karena menu macOS selebar pilihannya.
const LONGEST_TITLE: usize = 48;

/// Yang berbeda di setiap platform. Daftar `no_…` berisi yang tidak ada di sana, jadi tidak tampil di
/// jendela pengaturannya.
#[derive(Debug)]
pub struct Platform {
    pub no_sections: &'static [Section],
    pub no_toggles: &'static [Toggle],
    pub no_choices: &'static [Choice],
    pub no_numbers: &'static [Number],
    pub no_sources: &'static [Source],
    pub no_controls: &'static [super::Control],
    /// Arti lirik bisa diterjemahkan.
    pub translates: bool,
    /// Pintasan keyboard yang berlaku di semua aplikasi.
    pub shortcuts: bool,
    /// Tulisan untuk tombol Control, Option, Shift, dan Command.
    pub modifiers: [&'static str; 4],
}

impl Platform {
    /// Platform yang punya semuanya.
    pub const COMPLETE: Self = Self {
        no_sections: &[],
        no_toggles: &[],
        no_choices: &[],
        no_numbers: &[],
        no_sources: &[],
        no_controls: &[],
        translates: true,
        shortcuts: true,
        modifiers: ["⌃", "⌥", "⇧", "⌘"],
    };

    /// Bagian jendela pengaturan, dari atas ke bawah.
    pub fn sections(&self) -> impl Iterator<Item = Section> + use<> {
        let missing = self.no_sections;
        let all = Section::ALL.into_iter();
        all.filter(move |section| !missing.contains(section))
    }
}

/// Bagian jendela pengaturan, dipilih di sidebar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    General,
    Appearance,
    /// Layar, letak, dan ukuran notch-nya.
    Placement,
    Behavior,
    /// Selama ada game atau aplikasi layar penuh.
    Games,
    Player,
    Lyrics,
    /// Lirik yang melayang.
    Overlay,
    Hud,
    Battery,
    Shelf,
    Calendar,
    Mirror,
    About,
}

impl Section {
    pub const ALL: [Self; 14] = [
        Self::General,
        Self::Appearance,
        Self::Placement,
        Self::Behavior,
        Self::Games,
        Self::Player,
        Self::Lyrics,
        Self::Overlay,
        Self::Hud,
        Self::Battery,
        Self::Shelf,
        Self::Calendar,
        Self::Mirror,
        Self::About,
    ];

    pub fn title(self, text: &Strings) -> &'static str {
        match self {
            Self::General => text.general,
            Self::Appearance => text.appearance,
            Self::Placement => text.placement,
            Self::Behavior => text.behavior,
            Self::Games => text.games,
            Self::Player => text.player,
            Self::Lyrics => text.lyrics,
            Self::Overlay => text.overlay,
            Self::Hud => "HUD",
            Self::Battery => text.battery,
            Self::Shelf => text.tabs[1],
            Self::Calendar => text.calendar,
            Self::Mirror => text.mirror,
            Self::About => text.about,
        }
    }

    /// Judul kelompoknya di sidebar. Kosong untuk bagian yang terpisah tanpa judul.
    fn group(self, text: &Strings) -> &'static str {
        match self {
            Self::Appearance | Self::Placement | Self::Behavior | Self::Games => "Notch",
            Self::Player | Self::Lyrics | Self::Overlay => text.groups.music,
            Self::Hud | Self::Battery | Self::Shelf | Self::Calendar | Self::Mirror => {
                text.groups.features
            }
            Self::General | Self::About => "",
        }
    }

    /// Judul kelompok di sidebar yang dimulai oleh bagian ini. Kelompok tanpa judul di paling atas
    /// tidak butuh jarak.
    pub fn heading(self, platform: &Platform, text: &Strings) -> Option<&'static str> {
        let group = self.group(text);
        let before = platform.sections().take_while(|section| *section != self);
        let last = before.last().map_or("", |last| last.group(text));
        (last != group).then_some(group)
    }

    /// Yang diperlihatkan notch selama bagian ini tampil, sampai salah satu pengaturannya diubah.
    pub fn preview(self) -> Option<Preview> {
        match self {
            Self::General | Self::Behavior | Self::Games | Self::Overlay => None,
            Self::Hud | Self::About => None,
            Self::Placement => Some(Preview::Closed),
            _ => Some(Preview::Open),
        }
    }
}

/// Keluarga font yang terpasang.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    /// Punya huruf Mandarin, yaitu semua huruf di `HAN`.
    pub han: bool,
}

/// Huruf yang ada di font Mandarin. Font Jepang dan Korea hanya punya bentuk tradisionalnya.
pub const HAN: [char; 2] = ['们', '这'];

/// Kalender atau daftar pengingat.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarList {
    pub id: String,
    pub title: String,
    pub reminders: bool,
}

/// Izin yang diberikan pengguna di pengaturan sistemnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    Accessibility,
    Calendar,
    Reminders,
}

/// Keadaan komputer yang ikut tampil di jendela pengaturan.
#[derive(Clone, Debug)]
pub struct Facts {
    pub platform: &'static Platform,
    /// ID dan nama setiap layar.
    pub displays: Vec<(String, String)>,
    /// Aplikasi ini terbuka sendiri saat login.
    pub login: bool,
    /// Versi portable, yang hanya diganti oleh pengguna.
    pub portable: bool,
    pub families: Rc<[Family]>,
    /// Tab YouTube yang sedang terbuka.
    pub tabs: Vec<Tab>,
    /// Layanan berbagi untuk `Settings::share_service`.
    pub services: Vec<String>,
    pub calendars: Vec<CalendarList>,
    /// Izin yang ditolak pengguna.
    pub denied: Vec<Access>,
}

impl Facts {
    pub fn new(platform: &'static Platform) -> Self {
        Self {
            platform,
            displays: Vec::new(),
            login: false,
            portable: false,
            families: Rc::default(),
            tabs: Vec::new(),
            services: Vec::new(),
            calendars: Vec::new(),
            denied: Vec::new(),
        }
    }
}

/// Yang diminta pengguna di jendela pengaturan.
pub enum Request {
    Change(Box<dyn FnOnce(&mut Settings)>),
    /// Membuka aplikasi saat login, yang tidak disimpan di file pengaturan.
    Login(bool),
    /// Membuka halaman izin itu di pengaturan sistem.
    Permit(Access),
    Visit(&'static str),
    Close,
}

/// Mengubah sebuah pengaturan.
pub type Set<T> = Rc<dyn Fn(&mut Settings, T)>;

/// Satu pilihan di popup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub title: String,
    /// Ditulis dengan huruf ini.
    pub typeface: Typeface,
    /// Judul kelompok yang dimulai pilihan ini.
    pub heading: Option<&'static str>,
}

impl Item {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub enum Control {
    Switch(bool, Set<bool>),
    Login(bool),
    Popup {
        items: Rc<[Item]>,
        selected: usize,
        set: Set<usize>,
    },
    Slider(Number, f64),
    /// Kisi tempat sampul dan pemutar diubah ukurannya, di bawah nama barisnya.
    Board(Sizes),
    Color(Color, Set<Color>),
    /// Pintasan keyboard, dan tulisannya sekarang.
    Shortcut(ShortcutAction, String),
    /// Tombol yang ditahan untuk meraih notch yang terkunci, dan tulisannya sekarang.
    Chord(String),
    /// Tombol yang membuka halaman izinnya.
    Permit(Access, &'static str),
    /// Tulisan yang membuka sebuah alamat.
    Link(&'static str),
    /// Tulisan yang tidak bisa diubah.
    Fact(String),
    /// Nama barisnya adalah keterangan untuk baris di atasnya.
    Hint,
    /// Ikon aplikasi.
    Icon,
}

#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub control: Control,
    /// Mengubahnya ada pengaruhnya, dengan pengaturan lain seperti sekarang.
    pub applies: bool,
    /// Keadaan notch yang memperlihatkan hasilnya. `None` bila tidak terlihat di notch, atau terlihat
    /// di kedua keadaan.
    pub preview: Option<Preview>,
}

impl Row {
    fn when(&mut self, applies: bool) -> &mut Self {
        self.applies = applies;
        self
    }

    fn shown(&mut self, preview: Option<Preview>) -> &mut Self {
        self.preview = preview;
        self
    }

    /// Kontrolnya bisa diklik sekarang.
    pub fn is_usable(&self) -> bool {
        let fixed = matches!(
            self.control,
            Control::Fact(_) | Control::Hint | Control::Icon
        );
        self.applies && !fixed
    }

    /// Kontrolnya juga bisa dipakai dengan keyboard. Ukuran di kisi punya slidernya sendiri.
    pub fn takes_keys(&self) -> bool {
        self.is_usable() && !matches!(self.control, Control::Board(_))
    }

    /// Barisnya sama, mungkin dengan nilai yang berbeda. Kontrolnya cukup diperbarui di tempat.
    pub fn continues(&self, old: &Self) -> bool {
        let same_kind = match (&self.control, &old.control) {
            (Control::Popup { items, .. }, Control::Popup { items: old, .. }) => items == old,
            (Control::Fact(text), Control::Fact(old)) => text == old,
            (now, old) => std::mem::discriminant(now) == std::mem::discriminant(old),
        };
        same_kind && self.title == old.title
    }

    // Permintaan saat kontrolnya dipakai. `None` bila tidak ada yang berubah.

    /// Saklarnya dibalik, atau tombolnya ditekan.
    pub fn pressed(&self) -> Option<Request> {
        match &self.control {
            Control::Switch(on, set) => {
                let (on, set) = (!on, Rc::clone(set));
                Some(change(move |settings| set(settings, on)))
            }
            Control::Login(on) => Some(Request::Login(!on)),
            Control::Permit(access, _) => Some(Request::Permit(*access)),
            Control::Link(address) => Some(Request::Visit(address)),
            _ => None,
        }
    }

    pub fn chosen(&self, index: usize) -> Option<Request> {
        let Control::Popup { selected, set, .. } = &self.control else {
            return None;
        };
        let set = Rc::clone(set);
        (index != *selected).then(|| change(move |settings| set(settings, index)))
    }

    pub fn slid(&self, value: f64) -> Option<Request> {
        let Control::Slider(number, old) = self.control else {
            return None;
        };
        let value = number.snapped(value);
        (value != old).then(|| change(move |settings| *number.of(settings) = value))
    }

    pub fn sized(&self, sizes: Sizes) -> Option<Request> {
        let Control::Board(old) = self.control else {
            return None;
        };
        (sizes != old).then(|| {
            change(move |settings| {
                settings.cover_size = sizes.cover;
                settings.player_width = sizes.player.width;
                settings.player_height = sizes.player.height;
            })
        })
    }

    pub fn colored(&self, color: Color) -> Option<Request> {
        let Control::Color(old, set) = &self.control else {
            return None;
        };
        let set = Rc::clone(set);
        (color != *old).then(|| change(move |settings| set(settings, color)))
    }

    pub fn recorded(&self, shortcut: Shortcut) -> Option<Request> {
        let Control::Shortcut(action, _) = self.control else {
            return None;
        };
        Some(change(move |settings| {
            settings.shortcuts[action as usize] = shortcut;
        }))
    }

    pub fn held(&self, chord: Chord) -> Option<Request> {
        let is_chord = matches!(self.control, Control::Chord(_));
        is_chord.then(|| change(move |settings| settings.unlock = chord))
    }
}

fn change(change: impl FnOnce(&mut Settings) + 'static) -> Request {
    Request::Change(Box::new(change))
}

/// Semua kelompok, dari atas ke bawah. Kelompok yang kosong tidak ada di sini.
#[derive(Default)]
pub struct Form {
    pub groups: Vec<(&'static str, Vec<Row>)>,
}

impl Form {
    pub fn new(section: Section, settings: &Settings, facts: &Facts) -> Self {
        let mut builder = Builder {
            form: Self::default(),
            text: settings.language.strings(),
            settings,
            facts,
        };
        match section {
            Section::General => builder.general(),
            Section::Appearance => builder.appearance(),
            Section::Placement => builder.placement(),
            Section::Behavior => builder.behavior(),
            Section::Games => builder.games(),
            Section::Player => builder.player(),
            Section::Lyrics => builder.lyrics(),
            Section::Overlay => builder.overlay(),
            Section::Hud => builder.hud(),
            Section::Battery => builder.battery(),
            Section::Shelf => builder.shelf(),
            Section::Calendar => builder.calendar(),
            Section::Mirror => {
                builder.group(builder.text.mirror);
                builder.toggles(&[Toggle::Mirror, Toggle::RoundMirror]);
            }
            Section::About => builder.about(),
        }
        let mut form = builder.form;
        form.groups.retain(|(_, rows)| !rows.is_empty());
        form
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.groups.iter().flat_map(|(_, rows)| rows)
    }

    /// Semua barisnya masih sama, jadi tidak perlu disusun ulang.
    pub fn continues(&self, old: &Self) -> bool {
        let titles = |form: &Self| -> Vec<(&str, usize)> {
            let groups = form.groups.iter();
            groups.map(|(title, rows)| (*title, rows.len())).collect()
        };
        titles(self) == titles(old)
            && (self.rows().zip(old.rows())).all(|(now, old)| now.continues(old))
    }
}

struct Builder<'a> {
    form: Form,
    text: &'static Strings,
    settings: &'a Settings,
    facts: &'a Facts,
}

impl Builder<'_> {
    /// Baris-baris berikutnya masuk ke kelompok ini.
    fn group(&mut self, title: &'static str) {
        self.form.groups.push((title, Vec::new()));
    }

    fn add(&mut self, title: impl Into<String>, control: Control) -> &mut Row {
        if self.form.groups.is_empty() {
            self.group("");
        }
        let (_, rows) = self.form.groups.last_mut().expect("baru saja dibuat");
        rows.push(Row {
            title: title.into(),
            control,
            applies: true,
            preview: None,
        });
        rows.last_mut().expect("baru saja ditambahkan")
    }

    fn toggle(&mut self, toggle: Toggle) {
        if self.facts.platform.no_toggles.contains(&toggle) {
            return;
        }
        let on = *toggle.of(&mut self.settings.clone());
        let set = Rc::new(move |settings: &mut Settings, on| *toggle.of(settings) = on);
        let applies = toggle.applies(self.settings);
        self.add(self.text.toggles[toggle as usize], Control::Switch(on, set))
            .when(applies)
            .shown(toggle.preview());
    }

    fn toggles(&mut self, toggles: &[Toggle]) {
        for toggle in toggles {
            self.toggle(*toggle);
        }
    }

    fn number(&mut self, number: Number) {
        if self.facts.platform.no_numbers.contains(&number) {
            return;
        }
        let value = match number {
            // Sampul yang besar melebarkan pemutarnya.
            Number::PlayerWidth => self.settings.full_sizes().player.width,
            _ => *number.of(&mut self.settings.clone()),
        };
        let applies = number.applies(self.settings);
        self.add(
            self.text.numbers[number as usize],
            Control::Slider(number, value),
        )
        .when(applies)
        .shown(number.preview());
    }

    /// Popup yang isinya ditentukan di sini.
    fn popup(
        &mut self,
        title: impl Into<String>,
        items: impl IntoIterator<Item = Item>,
        selected: usize,
        set: impl Fn(&mut Settings, usize) + 'static,
    ) -> &mut Row {
        let control = Control::Popup {
            items: items.into_iter().collect(),
            selected,
            set: Rc::new(set),
        };
        self.add(title, control)
    }

    /// Popup untuk pengaturan di `Choice`.
    fn choice(&mut self, choice: Choice) {
        if self.facts.platform.no_choices.contains(&choice) {
            return;
        }
        let names = choice.names(self.text).into_iter().map(Item::new);
        let selected = choice.get(self.settings);
        let applies = choice.applies(self.settings);
        let title = self.text.choices[choice as usize];
        self.popup(title, names, selected, move |settings, index| {
            choice.set(settings, index);
        })
        .when(applies)
        .shown(choice.preview());
    }

    fn color(&mut self, title: &str, color: Color, set: fn(&mut Settings, Color)) -> &mut Row {
        self.add(title, Control::Color(color, Rc::new(set)))
    }

    fn hint(&mut self, text: &str) {
        self.add(text, Control::Hint);
    }

    fn general(&mut self) {
        let (text, facts, settings) = (self.text, self.facts, self.settings);
        self.group(text.groups.app);
        let names = LANGUAGE_NAMES.map(Item::new);
        let selected = index(&Language::ALL, settings.language);
        self.popup(text.language, names, selected, |settings, index| {
            settings.language = Language::ALL[index];
        });
        self.toggle(Toggle::MenuIcon);
        self.add(text.login, Control::Login(facts.login));
    }

    fn placement(&mut self) {
        let (text, facts, settings) = (self.text, self.facts, self.settings);
        self.group(text.display);
        let ids: Vec<Option<String>> = [None]
            .into_iter()
            .chain(facts.displays.iter().map(|(id, _)| Some(id.clone())))
            .collect();
        let names = facts.displays.iter().map(|(_, name)| name.as_str());
        let items = [text.automatic].into_iter().chain(names).map(Item::new);
        // Layar yang sedang dicabut tetap tersimpan, dan sementara itu dipilihkan otomatis.
        let selected = index(&ids, settings.display.clone());
        self.popup(text.shown_on, items, selected, move |settings, index| {
            settings.display = ids[index].clone();
        })
        .when(!settings.all_displays);
        self.toggles(&[Toggle::AllDisplays, Toggle::SwitchDisplay]);

        self.group(text.groups.spot);
        self.number(Number::NotchX);
        self.number(Number::NotchY);
        self.hint(text.spot_hint);

        self.group(text.groups.closed_size);
        self.choice(Choice::NotchHeight);
        if settings.notch_height == Height::Custom {
            self.number(Number::CustomHeight);
        }
        self.choice(Choice::PlainHeight);
        if settings.plain_height == Height::Custom {
            self.number(Number::CustomPlainHeight);
        }
    }

    fn behavior(&mut self) {
        let text = self.text;
        self.group(text.groups.opening);
        self.toggle(Toggle::OpenOnHover);
        self.number(Number::HoverDelay);
        self.toggles(&[Toggle::Haptics, Toggle::RememberTab]);

        self.group(text.groups.scrolling);
        self.toggles(&[Toggle::Gestures, Toggle::CloseGesture]);
        self.number(Number::GestureDistance);

        if !self.facts.platform.shortcuts {
            return;
        }
        self.group(text.groups.shortcuts);
        for action in ShortcutAction::ALL {
            let shortcut = self.settings.shortcuts.get(action as usize);
            let signs = self.facts.platform.modifiers;
            let name = shortcut.and_then(|shortcut| shortcut.describe(signs));
            let name = name.unwrap_or_else(|| text.no_shortcut.to_string());
            self.add(
                text.shortcuts[action as usize],
                Control::Shortcut(action, name),
            );
        }
    }

    fn games(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.group(text.groups.hiding);
        self.choice(Choice::Fullscreen);
        self.toggles(&[Toggle::HideInRecordings, Toggle::LockScreen]);

        self.group(text.groups.locking);
        self.choice(Choice::Lock);
        if !self.facts.platform.shortcuts {
            return;
        }
        let name = match settings.unlock.name.as_str() {
            "" => text.no_shortcut,
            name => name,
        };
        // Lirik yang melayang juga tembus klik selama tidak terkunci.
        let locks = settings.lock != Lock::Never;
        let floats = settings.overlay && !settings.overlay_clickable;
        self.add(text.unlock, Control::Chord(name.to_string()))
            .when(locks || floats);
        self.hint(text.unlock_hint);
    }

    fn appearance(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.group(text.groups.theme);
        self.choice(Choice::Backdrop);
        self.number(Number::BackdropOpacity);

        self.group(text.groups.open_notch);
        self.toggles(&[
            Toggle::AlwaysTabs,
            Toggle::Gear,
            Toggle::BigCorners,
            Toggle::Shadow,
        ]);

        self.group(text.groups.closed_notch);
        self.toggles(&[Toggle::ColoredBars, Toggle::Face]);

        self.group(text.groups.colors);
        self.choice(Choice::SliderColor);
        // Warna aksen juga dipakai HUD.
        let applies =
            settings.slider_color == SliderColor::Accent || settings.hud && settings.hud_accent;
        let names = text.accent_choices.map(Item::new);
        let selected = settings.accent.is_some().into();
        self.popup(text.accent, names, selected, |settings, index| {
            settings.accent = (index == 1).then(|| settings.accent.unwrap_or(FIRST_ACCENT));
        })
        .when(applies)
        .shown(Some(Preview::Open));
        if let Some(accent) = settings.accent {
            self.color(text.accent_color, accent, |settings, color| {
                settings.accent = Some(color);
            })
            .when(applies)
            .shown(Some(Preview::Open));
        }
    }

    fn player(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.group(text.appearance);
        self.toggle(Toggle::Player);
        self.hint(text.player_hint);
        self.choice(Choice::PlayerStyle);

        self.group(text.groups.source);
        self.source();

        self.group(text.groups.closed_notch);
        self.toggle(Toggle::ClosedSong);
        self.number(Number::PauseDelay);
        self.toggle(Toggle::Peek);
        self.choice(Choice::PeekStyle);

        self.group(text.groups.open_notch);
        self.add(text.sizes, Control::Board(settings.full_sizes()))
            .when(Number::PlayerHeight.applies(settings))
            .shown(Number::CoverSize.preview());
        for number in [Number::CoverSize, Number::PlayerHeight, Number::PlayerWidth] {
            self.number(number);
        }
        self.toggles(&[Toggle::Glow, Toggle::Tint]);

        self.group(text.groups.buttons);
        let missing = self.facts.platform.no_controls;
        let (controls, names): (Vec<_>, Vec<_>) = super::Control::ALL
            .into_iter()
            .zip(text.controls)
            .filter(|(control, _)| !missing.contains(control))
            .unzip();
        for (slot, control) in settings.controls.into_iter().enumerate() {
            let title = format!("{} {}", text.slot, slot + 1);
            let selected = index(&controls, control);
            let (items, controls) = (names.iter().copied().map(Item::new), controls.clone());
            self.popup(title, items, selected, move |settings, index| {
                settings.controls[slot] = controls[index];
            })
            .when(settings.player)
            .shown(Some(Preview::Open));
        }
    }

    fn source(&mut self) {
        let text = self.text;
        let missing = self.facts.platform.no_sources;
        let names = Choice::Source.names(text);
        let (sources, names): (Vec<_>, Vec<_>) = Source::ALL
            .into_iter()
            .zip(names)
            .filter(|(source, _)| !missing.contains(source))
            .unzip();
        let selected = index(&sources, self.settings.source);
        let title = text.choices[Choice::Source as usize];
        let items = names.into_iter().map(Item::new);
        self.popup(title, items, selected, move |settings, index| {
            settings.source = sources[index];
        });
        match self.settings.source {
            Source::Youtube => self.youtube_tab(),
            Source::YoutubeMusic => self.hint(text.youtube_hint),
            Source::Spotify | Source::AppleMusic | Source::NowPlaying => {}
        }
    }

    /// Tab mana yang diikuti di browser. Tab yang sudah ditutup sama seperti yang otomatis.
    fn youtube_tab(&mut self) {
        let (text, tabs) = (self.text, &self.facts.tabs);
        let automatic = [YoutubeTab::Playing, YoutubeTab::Latest].into_iter();
        let ids = tabs.iter().map(|tab| YoutubeTab::One(tab.id.clone()));
        let choices: Vec<_> = automatic.chain(ids).collect();
        let names = tabs.iter().enumerate().map(|(index, tab)| Item {
            title: video_title(&tab.title, text),
            heading: (index == 0).then_some(text.open_tabs),
            ..Item::default()
        });
        let items = text.youtube_tab_choices.into_iter().map(Item::new);
        let items: Vec<_> = items.chain(names).collect();
        let selected = index(&choices, self.settings.youtube_tab.clone());
        self.popup(text.youtube_tab, items, selected, move |settings, index| {
            settings.youtube_tab = choices[index].clone();
        });
        self.hint(text.youtube_tab_hint);
    }

    fn lyrics(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.group(text.groups.closed_notch);
        self.toggle(Toggle::ClosedLyrics);
        self.choice(Choice::ClosedPlace);
        // Hanya layar Mac yang punya notch asli.
        let is_real = !self
            .facts
            .platform
            .no_choices
            .contains(&Choice::NotchHeight);
        if is_real && settings.closed_place == LyricPlace::Inside {
            self.hint(text.inside_hint);
        }
        // Di samping notch selalu ada satu baris berikutnya.
        let chooses = settings.closed_place != LyricPlace::Beside;
        self.lines(settings.closed_next_lines, |settings, lines| {
            settings.closed_next_lines = lines;
        })
        .when(settings.shows_closed_lyrics() && chooses)
        .shown(Some(Preview::Closed));
        self.number(Number::ClosedFontSize);

        let floats = !(self.facts.platform.no_sections).contains(&Section::Overlay);
        self.group(text.groups.open_notch);
        self.lines(settings.next_lines, |settings, lines| {
            settings.next_lines = lines;
        })
        .shown((!settings.overlay).then_some(Preview::Open));
        if floats {
            self.hint(text.next_lines_hint);
        }
        self.number(Number::FontSize);

        let translates = self.facts.platform.translates;
        self.group(if translates {
            text.groups.words
        } else {
            "Pinyin"
        });
        self.toggle(Toggle::Pinyin);
        if translates {
            let selected = index(&Meaning::ALL, settings.meaning);
            let names = text.meaning_choices.map(Item::new);
            self.popup(text.meaning, names, selected, |settings, index| {
                settings.meaning = Meaning::ALL[index];
            });
        }

        self.group(text.groups.lines);
        self.choice(Choice::Roll);
        self.toggle(Toggle::SmallerNext);

        self.group(text.groups.letters);
        self.font();
        self.choice(Choice::Weight);

        self.group(text.groups.colors);
        self.color(text.text_color, settings.text_color, |settings, color| {
            settings.text_color = color;
        });
        self.color(
            text.pinyin_color,
            settings.pinyin_color,
            |settings, color| settings.pinyin_color = color,
        )
        .when(settings.pinyin);
        if translates {
            self.color(
                text.meaning_color,
                settings.meaning_color,
                |settings, color| settings.meaning_color = color,
            )
            .when(settings.meaning != Meaning::Off);
        }

        self.group(text.groups.outline);
        self.number(Number::OutlineWidth);
        self.color(
            text.outline_color,
            settings.outline_color,
            |settings, color| settings.outline_color = color,
        )
        .when(settings.outline_width > 0.0);
    }

    fn overlay(&mut self) {
        let text = self.text;
        self.group(text.overlay);
        self.toggle(Toggle::Overlay);
        self.hint(text.overlay_hint);
        self.toggle(Toggle::OverlayClicks);
        self.number(Number::OverlayFontSize);
        self.number(Number::OverlayBackdrop);
    }

    /// Banyaknya baris berikutnya yang ikut tampil.
    fn lines(&mut self, lines: usize, set: fn(&mut Settings, usize)) -> &mut Row {
        let items = self.text.next_lines_choices.map(Item::new);
        self.popup(self.text.next_lines, items, lines, set)
    }

    /// Font yang punya huruf Mandarin lebih dulu. Setiap nama ditulis dengan font-nya sendiri.
    fn font(&mut self) {
        let text = &self.text.fonts;
        let mut items = vec![Item::new(text.default)];
        let mut names = vec![None];
        for (han, heading) in [(true, text.chinese), (false, text.other)] {
            let families = self.facts.families.iter();
            let families = families.filter(|family| family.han == han);
            for (index, family) in families.enumerate() {
                names.push(Some(family.name.clone()));
                items.push(Item {
                    title: family.name.clone(),
                    typeface: Typeface {
                        family: Some(family.name.clone()),
                        weight: Weight::Regular,
                    },
                    heading: (index == 0).then_some(heading),
                });
            }
        }
        // Font yang sudah dihapus diganti dengan font bawaannya.
        let selected = index(&names, self.settings.font.clone());
        self.popup(text.title, items, selected, move |settings, index| {
            settings.font = names[index].clone();
        });
        self.hint(text.hint);
    }

    fn hud(&mut self) {
        let text = self.text;
        self.group("HUD");
        self.toggle(Toggle::Hud);
        if self.settings.hud {
            self.permit(Access::Accessibility, text.accessibility_denied);
        }
        self.choice(Choice::OptionKey);

        self.group(text.appearance);
        self.toggles(&[Toggle::HudGradient, Toggle::HudGlow, Toggle::HudAccent]);

        self.group(text.groups.closed_notch);
        self.choice(Choice::HudStyle);
        self.toggle(Toggle::HudPercentage);

        self.group(text.groups.open_notch);
        self.toggles(&[Toggle::HudOpen, Toggle::HudOpenPercentage]);
    }

    /// Tombol ke halaman izinnya, bila izinnya ditolak.
    fn permit(&mut self, access: Access, title: &str) -> bool {
        let denied = self.facts.denied.contains(&access);
        if denied {
            let button = Control::Permit(access, self.text.open_system_settings);
            self.add(title, button);
        }
        denied
    }

    fn battery(&mut self) {
        self.group(self.text.groups.open_notch);
        self.toggles(&[
            Toggle::Battery,
            Toggle::BatteryPercentage,
            Toggle::PowerIcons,
        ]);
        self.group(self.text.groups.closed_notch);
        self.toggle(Toggle::PowerNotices);
    }

    fn shelf(&mut self) {
        let text = self.text;
        self.group(text.tabs[1]);
        self.toggles(&[Toggle::Shelf, Toggle::OpenShelf, Toggle::WideDrop]);

        self.group(text.groups.files);
        self.toggles(&[Toggle::CopyOnDrag, Toggle::RemoveAfterDrag]);
        let services = self.facts.services.clone();
        if services.is_empty() {
            return;
        }
        let chosen = index(&services, self.settings.share_service.clone());
        // Nama kosong berarti menu Bagikan.
        let names = services.iter().map(|name| match name.as_str() {
            "" => text.share_menu,
            name => name,
        });
        let items: Vec<_> = names.map(Item::new).collect();
        self.popup(text.share_service, items, chosen, move |settings, index| {
            settings.share_service = services[index].clone();
        });
    }

    fn calendar(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.group(text.calendar);
        self.toggles(&[
            Toggle::Calendar,
            Toggle::HideCompleted,
            Toggle::HideAllDay,
            Toggle::FullTitles,
            Toggle::ScrollToNext,
        ]);
        if !settings.calendar {
            return;
        }
        for (reminders, title, access, denied) in [
            (
                false,
                text.calendars,
                Access::Calendar,
                text.calendar_denied,
            ),
            (
                true,
                text.reminder_lists,
                Access::Reminders,
                text.reminders_denied,
            ),
        ] {
            self.group(title);
            if self.permit(access, denied) {
                continue;
            }
            let lists = self.facts.calendars.iter();
            for list in lists.filter(|list| list.reminders == reminders) {
                let id = list.id.clone();
                let shown = !settings.hidden_calendars.contains(&id);
                let set = Rc::new(move |settings: &mut Settings, on: bool| {
                    settings.hidden_calendars.retain(|hidden| *hidden != id);
                    if !on {
                        settings.hidden_calendars.push(id.clone());
                    }
                });
                self.add(list.title.as_str(), Control::Switch(shown, set));
            }
        }
    }

    fn about(&mut self) {
        let text = self.text;
        self.add("", Control::Icon);
        self.add(text.app_name, Control::Fact("Notch Tail".to_string()));
        self.add(
            text.version,
            Control::Fact(update::version_name(self.facts.portable)),
        );
        if !self.facts.portable {
            self.toggle(Toggle::AutoUpdate);
        }
        self.add(text.created_by, Control::Link(AUTHOR_URL));
        self.add(text.license, Control::Fact("GPL-3.0".to_string()));
    }
}

/// Nama tab di popup.
fn video_title(title: &str, text: &Strings) -> String {
    if title.is_empty() {
        return text.youtube_home.into();
    }
    if title.chars().count() <= LONGEST_TITLE {
        return title.into();
    }
    title.chars().take(LONGEST_TITLE - 1).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        let family = |name: &str, han| Family {
            name: name.to_string(),
            han,
        };
        let list = |id: &str, reminders| CalendarList {
            id: id.to_string(),
            title: id.to_string(),
            reminders,
        };
        let displays = ["1", "2"].map(|name| (name.to_string(), format!("Layar {name}")));
        Facts {
            displays: displays.into(),
            families: [
                family("Arial", false),
                family("KaiTi", true),
                family("SimSun", true),
            ]
            .into(),
            tabs: vec![Tab::new("a", "Lagu"), Tab::new("b", "")],
            services: vec!["AirDrop".into(), "Mail".into(), String::new()],
            calendars: vec![list("kerja", false), list("belanja", true)],
            ..Facts::new(&Platform::COMPLETE)
        }
    }

    /// Semua baris yang hanya tampil bila pengaturan lain dinyalakan ikut tampil.
    fn everything() -> Settings {
        Settings {
            accent: Some(Color(1, 2, 3)),
            slider_color: SliderColor::Accent,
            notch_height: Height::Custom,
            plain_height: Height::Custom,
            source: Source::Youtube,
            hud: true,
            calendar: true,
            ..Settings::default()
        }
    }

    fn rows(section: Section, settings: &Settings, facts: &Facts) -> Vec<Row> {
        let form = Form::new(section, settings, facts);
        form.groups.into_iter().flat_map(|(_, rows)| rows).collect()
    }

    fn named<'a>(rows: &'a [Row], title: &str) -> &'a Row {
        rows.iter().find(|row| row.title == title).expect(title)
    }

    /// Setiap kontrol mengubah pengaturan yang ditampilkannya sendiri, dan nilainya selalu valid.
    #[test]
    fn every_control_shows_what_it_changed() {
        let (settings, facts) = (everything(), facts());
        for section in Section::ALL {
            for (index, row) in rows(section, &settings, &facts).into_iter().enumerate() {
                let name = format!("{section:?}: {}", row.title);
                let after = |request: Option<Request>| {
                    let Some(Request::Change(change)) = request else {
                        panic!("{name} tidak mengubah apa-apa");
                    };
                    let mut changed = settings.clone();
                    change(&mut changed);
                    let mut valid = changed.clone();
                    valid.clamp();
                    assert_eq!(valid, changed, "{name}");
                    // Yang muncul atau hilang karenanya selalu di bawahnya.
                    let mut rows = rows(section, &changed, &facts);
                    rows.swap_remove(index).control
                };
                match &row.control {
                    Control::Switch(on, _) => {
                        let now = after(row.pressed());
                        assert!(
                            matches!(now, Control::Switch(now, _) if now != *on),
                            "{name}"
                        );
                    }
                    Control::Popup {
                        items, selected, ..
                    } => {
                        for choice in (0..items.len()).filter(|choice| choice != selected) {
                            let Control::Popup { selected, .. } = after(row.chosen(choice)) else {
                                panic!("{name}");
                            };
                            assert_eq!(selected, choice, "{name}");
                        }
                        assert!(row.chosen(*selected).is_none(), "{name}");
                    }
                    Control::Slider(number, value) => {
                        let (min, max, _) = number.range();
                        for end in [min, max].into_iter().filter(|end| end != value) {
                            let now = after(row.slid(end));
                            assert!(
                                matches!(now, Control::Slider(_, now) if now == end),
                                "{name}"
                            );
                        }
                    }
                    Control::Board(old) => {
                        let now = after(row.sized(Sizes::LARGEST));
                        assert!(
                            matches!(now, Control::Board(now) if now == Sizes::LARGEST),
                            "{name}"
                        );
                        assert!(row.sized(*old).is_none(), "{name}");
                        assert!(!row.takes_keys(), "{name}");
                    }
                    Control::Color(..) => {
                        let other = Color(9, 8, 7);
                        let now = after(row.colored(other));
                        assert!(
                            matches!(now, Control::Color(now, _) if now == other),
                            "{name}"
                        );
                    }
                    Control::Shortcut(..) => {
                        let now = after(row.recorded(Shortcut {
                            key: Some(1),
                            control: true,
                            name: "S".into(),
                            ..Shortcut::default()
                        }));
                        assert!(
                            matches!(&now, Control::Shortcut(_, text) if text == "⌃S"),
                            "{name}"
                        );
                    }
                    Control::Chord(_) => {
                        let now = after(row.held(Chord {
                            keys: vec![1, 2],
                            name: "S+D".into(),
                        }));
                        assert!(
                            matches!(&now, Control::Chord(text) if text == "S+D"),
                            "{name}"
                        );
                    }
                    Control::Login(_) | Control::Link(_) | Control::Permit(..) => {
                        assert!(row.pressed().is_some(), "{name}");
                    }
                    Control::Fact(_) | Control::Hint | Control::Icon => {
                        assert!(!row.is_usable(), "{name}");
                    }
                }
            }
        }
    }

    /// Pengaturan yang ditambahkan tanpa barisnya tidak bisa diubah siapa pun.
    #[test]
    fn every_setting_has_a_row() {
        let (settings, facts) = (everything(), facts());
        let text = settings.language.strings();
        let titles: Vec<String> = Section::ALL
            .into_iter()
            .flat_map(|section| rows(section, &settings, &facts))
            .map(|row| row.title)
            .collect();
        let count = |title: &str| titles.iter().filter(|found| *found == title).count();
        for title in text
            .toggles
            .iter()
            .chain(&text.choices)
            .chain(&text.numbers)
        {
            let all = text
                .toggles
                .iter()
                .chain(&text.choices)
                .chain(&text.numbers);
            let wanted = all.filter(|same| *same == title).count();
            assert_eq!(count(title), wanted, "{title}");
        }
    }

    #[test]
    fn what_a_platform_lacks_is_not_shown() {
        static PLATFORM: Platform = Platform {
            no_sections: &[Section::Overlay, Section::Hud, Section::Battery],
            no_toggles: &[Toggle::MenuIcon],
            no_sources: &[Source::Spotify, Source::AppleMusic],
            no_controls: &[super::super::Control::Favorite],
            translates: false,
            shortcuts: false,
            ..Platform::COMPLETE
        };
        let facts = Facts {
            platform: &PLATFORM,
            ..facts()
        };
        let settings = Settings {
            source: Source::NowPlaying,
            ..Settings::default()
        };
        let text = settings.language.strings();
        let has = |section, title: &str| {
            let rows = rows(section, &settings, &facts);
            rows.iter().any(|row| row.title == title)
        };
        assert!(!has(
            Section::General,
            text.toggles[Toggle::MenuIcon as usize]
        ));
        assert!(!has(Section::Lyrics, text.next_lines_hint));
        assert!(!has(Section::Lyrics, text.meaning));
        assert!(!has(Section::Games, text.unlock));
        assert!(!has(Section::Behavior, text.shortcuts[0]));
        assert!(has(Section::Lyrics, text.next_lines));
        let player = rows(Section::Player, &settings, &facts);
        let source = named(&player, text.choices[Choice::Source as usize]);
        let Control::Popup {
            items, selected, ..
        } = &source.control
        else {
            panic!("bukan popup");
        };
        assert_eq!((items.len(), *selected), (3, 2));
        assert_eq!(items[2].title, text.sources[4]);

        // Kelompoknya tetap berjudul walaupun bagian pertamanya tidak ada.
        let headings: Vec<_> = PLATFORM
            .sections()
            .filter_map(|section| section.heading(&PLATFORM, text))
            .collect();
        let groups = &text.groups;
        assert_eq!(headings, ["Notch", groups.music, groups.features, ""]);
        let first = PLATFORM.sections().next().unwrap();
        assert_eq!(first.heading(&PLATFORM, text), None, "tanpa jarak di atas");
    }

    #[test]
    fn open_tabs_can_be_chosen() {
        let (mut settings, mut facts) = (everything(), facts());
        facts.tabs[0].title = "很".repeat(60);
        let text = settings.language.strings();
        let popup = |settings: &Settings, facts: &Facts| {
            let rows = rows(Section::Player, settings, facts);
            let row = rows.into_iter().find(|row| row.title == text.youtube_tab)?;
            let Control::Popup {
                items, selected, ..
            } = &row.control
            else {
                panic!("bukan popup");
            };
            Some((Rc::clone(items), *selected, row))
        };
        let (items, selected, row) = popup(&settings, &facts).unwrap();
        assert_eq!((items.len(), selected), (4, 0));
        assert_eq!(items[2].title.chars().count(), LONGEST_TITLE);
        assert!(items[2].title.ends_with('…'));
        assert_eq!(items[3].title, text.youtube_home);
        let headings = items.iter().map(|item| item.heading);
        assert!(headings.eq([None, None, Some(text.open_tabs), None]));

        let Some(Request::Change(change)) = row.chosen(3) else {
            panic!("tidak mengubah apa-apa");
        };
        change(&mut settings);
        assert_eq!(settings.youtube_tab, YoutubeTab::One("b".into()));
        assert_eq!(popup(&settings, &facts).unwrap().1, 3);
        facts.tabs.pop();
        assert_eq!(popup(&settings, &facts).unwrap().1, 0, "tabnya ditutup");
        settings.source = Source::Spotify;
        assert!(popup(&settings, &facts).is_none());
    }

    #[test]
    fn chinese_fonts_come_first() {
        let rows = rows(Section::Lyrics, &Settings::default(), &facts());
        let text = &Language::Indonesian.strings().fonts;
        let Control::Popup { items, .. } = &named(&rows, text.title).control else {
            panic!("bukan popup");
        };
        let titles: Vec<_> = items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, [text.default, "KaiTi", "SimSun", "Arial"]);
        let headings = items.iter().filter_map(|item| item.heading);
        assert!(headings.eq([text.chinese, text.other]));
    }

    #[test]
    fn settings_without_any_effect_are_disabled() {
        let (text, facts) = (Language::Indonesian.strings(), facts());
        let applies = |settings: &Settings, title: &str| {
            named(&rows(Section::Lyrics, settings, &facts), title).applies
        };
        let mut settings = Settings::default();
        assert!(applies(&settings, text.next_lines));
        settings.closed_place = LyricPlace::Beside;
        assert!(!applies(&settings, text.next_lines), "selalu satu baris");
        settings.closed_place = LyricPlace::Inside;
        assert!(applies(&settings, text.next_lines));
        assert!(applies(&settings, text.pinyin_color));
        settings.pinyin = false;
        assert!(!applies(&settings, text.pinyin_color));
        assert!(
            !applies(&settings, text.outline_color),
            "belum ada garisnya"
        );
        settings.outline_width = 1.0;
        assert!(applies(&settings, text.outline_color));
    }

    #[test]
    fn a_hidden_player_has_nothing_to_arrange() {
        let (text, facts) = (Language::Indonesian.strings(), facts());
        let toggle = |toggle: Toggle| text.toggles[toggle as usize];
        let arranged = [
            toggle(Toggle::ClosedSong),
            toggle(Toggle::Glow),
            text.choices[Choice::PlayerStyle as usize],
            text.sizes,
            text.numbers[Number::CoverSize as usize],
            text.numbers[Number::PlayerWidth as usize],
            &format!("{} 1", text.slot),
        ];
        for player in [true, false] {
            let settings = Settings {
                player,
                ..Settings::default()
            };
            let rows = rows(Section::Player, &settings, &facts);
            for title in arranged {
                assert_eq!(named(&rows, title).applies, player, "{title}");
            }
            assert!(named(&rows, toggle(Toggle::Player)).applies);
        }
        // Yang tidak ada di tema ini tidak bisa diatur.
        let settings = Settings {
            player_style: PlayerStyle::Buttons,
            ..Settings::default()
        };
        let rows = rows(Section::Player, &settings, &facts);
        let applies = arranged.map(|title| named(&rows, title).applies);
        assert_eq!(applies, [true, false, true, false, false, false, true]);
    }

    /// Versi portable hanya diganti oleh pengguna.
    #[test]
    fn a_portable_app_says_so_and_offers_no_updates() {
        let text = Language::Indonesian.strings();
        for portable in [false, true] {
            let facts = Facts {
                portable,
                ..facts()
            };
            let rows = rows(Section::About, &everything(), &facts);
            let Control::Fact(version) = &named(&rows, text.version).control else {
                unreachable!("versinya hanya tulisan");
            };
            assert_eq!(version.contains("portable"), portable);
            let automatic = text.toggles[Toggle::AutoUpdate as usize];
            assert_eq!(rows.iter().any(|row| row.title == automatic), !portable);
        }
    }

    #[test]
    fn denied_permissions_have_a_button() {
        let facts = Facts {
            denied: vec![Access::Calendar],
            ..facts()
        };
        let rows = rows(Section::Calendar, &everything(), &facts);
        let text = Language::Indonesian.strings();
        let button = named(&rows, text.calendar_denied);
        assert!(matches!(
            button.pressed(),
            Some(Request::Permit(Access::Calendar))
        ));
        assert!(rows.iter().all(|row| row.title != "kerja"));
        assert!(rows.iter().any(|row| row.title == "belanja"));
    }

    #[test]
    fn a_form_continues_until_its_rows_change() {
        let facts = facts();
        let form = |settings: &Settings, section| Form::new(section, settings, &facts);
        let old = Settings::default();
        let mut new = old.clone();
        new.hover_delay = 0.8;
        assert!(form(&new, Section::Behavior).continues(&form(&old, Section::Behavior)));
        new.plain_height = Height::Custom;
        assert!(!form(&new, Section::Placement).continues(&form(&old, Section::Placement)));
        new.language = Language::English;
        assert!(!form(&new, Section::Behavior).continues(&form(&old, Section::Behavior)));
    }
}
