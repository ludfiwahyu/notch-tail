//! Isi setiap bagian jendela pengaturan. Untuk menambah pengaturan, tambahkan barisnya di sini.

use std::rc::Rc;

use notch_tail_core::features::update;
use notch_tail_core::strings::{AUTHOR_URL, LANGUAGE_NAMES, Strings};

use super::form::{Control, Form, Item, Row};
use crate::components::button::icons;
use crate::settings::{
    self, CLOSED_FONT_SIZES, Color, FONT_SIZES, HOVER_DELAYS, Language, PAUSE_DELAYS, PeekStyle,
    Preview, Range, Roll, Settings, SliderColor, Typeface, Weight,
};
use crate::utils::drawing::Family;

/// Bagian jendela pengaturan, dipilih di sidebar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    General,
    Behavior,
    Appearance,
    Player,
    Lyrics,
    About,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Behavior,
        Self::Appearance,
        Self::Player,
        Self::Lyrics,
        Self::About,
    ];

    pub fn icon(self) -> char {
        match self {
            Self::General => icons::SETTINGS,
            Self::Behavior => icons::TOUCH,
            Self::Appearance => icons::PALETTE,
            Self::Player => icons::PLAYER,
            Self::Lyrics => icons::LYRICS,
            Self::About => icons::INFO,
        }
    }

    pub fn title(self, text: &Strings) -> &'static str {
        match self {
            Self::General => text.general,
            Self::Behavior => text.behavior,
            Self::Appearance => text.appearance,
            Self::Player => text.player,
            Self::Lyrics => text.lyrics,
            Self::About => text.about,
        }
    }

    /// Judul kelompok di sidebar yang dimulai oleh bagian ini.
    pub fn heading(self, text: &Strings) -> Option<&'static str> {
        match self {
            Self::General => Some(text.groups.app),
            Self::Player => Some(text.groups.music),
            Self::About => Some(""),
            _ => None,
        }
    }

    /// Yang diperlihatkan notch selama bagian ini tampil, sampai salah satu pengaturannya diubah.
    pub fn preview(self) -> Option<Preview> {
        match self {
            Self::General | Self::Behavior | Self::About => None,
            _ => Some(Preview::Open),
        }
    }
}

/// Keadaan komputer yang ikut tampil di jendela pengaturan.
#[derive(Clone, Default)]
pub struct Facts {
    /// Nama dan keterangan setiap layar.
    pub displays: Vec<(String, String)>,
    /// Aplikasi ini terbuka sendiri saat login.
    pub login: bool,
    pub families: Rc<[Family]>,
}

/// Letak teksnya di `Strings::toggles` dan `Strings::numbers`, yang urutannya mengikuti pengaturan
/// macOS.
mod titles {
    pub const CLOSED_LYRICS: usize = 0;
    pub const PINYIN: usize = 1;
    pub const GLOW: usize = 2;
    pub const TINT: usize = 3;
    pub const OPEN_ON_HOVER: usize = 21;
    pub const SHADOW: usize = 30;
    pub const BIG_CORNERS: usize = 31;
    pub const COLORED_BARS: usize = 33;
    pub const CLOSED_SONG: usize = 34;
    pub const SMALLER_NEXT: usize = 46;
    pub const AUTO_UPDATE: usize = 48;

    pub const HOVER_DELAY: usize = 0;
    pub const PAUSE_DELAY: usize = 2;
    pub const FONT_SIZE: usize = 5;

    pub const SLIDER_COLOR: usize = 3;
    pub const CLOSED_PLACE: usize = 8;
    pub const ROLL: usize = 9;
}

/// Tombol yang tidak ada di Windows: volume dan favorit milik pemutar tidak bisa dibaca lewat Windows.
const CONTROLS: [(usize, settings::Control); 8] = {
    use crate::settings::Control::*;
    [
        (0, Empty),
        (1, Shuffle),
        (2, Previous),
        (3, PlayPause),
        (4, Next),
        (5, Repeat),
        (7, Back),
        (8, Forward),
    ]
};

pub fn form(section: Section, settings: &Settings, facts: &Facts) -> Form {
    let mut builder = Builder {
        form: Form::default(),
        text: settings.language.strings(),
        settings,
        facts,
    };
    match section {
        Section::General => builder.general(),
        Section::Behavior => builder.behavior(),
        Section::Appearance => builder.appearance(),
        Section::Player => builder.player(),
        Section::Lyrics => builder.lyrics(),
        Section::About => builder.about(),
    }
    builder.form
}

struct Builder<'a> {
    form: Form,
    text: &'static Strings,
    settings: &'a Settings,
    facts: &'a Facts,
}

impl Builder<'_> {
    fn toggle(&mut self, title: usize, field: fn(&mut Settings) -> &mut bool) -> &mut Row {
        let on = *field(&mut self.settings.clone());
        let set = Rc::new(move |settings: &mut Settings, on| *field(settings) = on);
        self.form
            .add(self.text.toggles[title], Control::Switch(on, set))
    }

    fn number(
        &mut self,
        title: usize,
        range: Range,
        describe: fn(f64) -> String,
        field: fn(&mut Settings) -> &mut f64,
    ) -> &mut Row {
        let value = *field(&mut self.settings.clone());
        let control = Control::Slider {
            value,
            range,
            describe,
            set: Rc::new(move |settings: &mut Settings, value| *field(settings) = value),
        };
        self.form.add(self.text.numbers[title], control)
    }

    fn choice(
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
        self.form.add(title, control)
    }

    /// Popup yang mengubah satu pengaturan menjadi salah satu dari `all`.
    fn option<T: Copy + PartialEq + 'static>(
        &mut self,
        title: &str,
        choices: &[&str],
        all: &'static [T],
        field: fn(&mut Settings) -> &mut T,
    ) -> &mut Row {
        let selected = position(all, *field(&mut self.settings.clone()));
        let items = choices.iter().map(|choice| Item::new(*choice));
        self.choice(title, items, selected, move |settings, index| {
            *field(settings) = all[index];
        })
    }

    fn color(&mut self, title: &str, color: Color, set: fn(&mut Settings, Color)) -> &mut Row {
        self.form.add(title, Control::Color(color, Rc::new(set)))
    }

    fn general(&mut self) {
        let (text, facts) = (self.text, self.facts);
        self.form.group(text.groups.app);
        self.option(text.language, &LANGUAGE_NAMES, &Language::ALL, |settings| {
            &mut settings.common.language
        });
        self.form.add(text.login, Control::Login(facts.login));

        self.form.group(text.display);
        let names: Vec<Option<String>> = [None]
            .into_iter()
            .chain(facts.displays.iter().map(|(name, _)| Some(name.clone())))
            .collect();
        let titles = facts.displays.iter().map(|(_, title)| title.as_str());
        let items = [text.automatic].into_iter().chain(titles).map(Item::new);
        // Layar yang sedang dicabut tetap tersimpan, dan sementara itu dipilihkan otomatis.
        let selected = position(&names, self.settings.display.clone());
        self.choice(text.shown_on, items, selected, move |settings, index| {
            settings.display = names[index].clone();
        });

        self.form.group(text.groups.hiding);
        let hide = Rc::new(|settings: &mut Settings, on| settings.hide_in_fullscreen = on);
        let control = Control::Switch(self.settings.hide_in_fullscreen, hide);
        self.form.add(text.windows.hide_in_fullscreen, control);
    }

    fn behavior(&mut self) {
        self.form.group(self.text.groups.opening);
        let hovers = self.settings.open_on_hover;
        self.toggle(titles::OPEN_ON_HOVER, |settings| {
            &mut settings.common.open_on_hover
        });
        let describe = |value| format!("{value:.1} s");
        self.number(titles::HOVER_DELAY, HOVER_DELAYS, describe, |settings| {
            &mut settings.common.hover_delay
        })
        .when(hovers);
    }

    fn appearance(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.form.group(text.groups.open_notch);
        self.toggle(titles::BIG_CORNERS, |settings| {
            &mut settings.common.big_corners
        })
        .shown(Preview::Open);
        self.toggle(titles::SHADOW, |settings| &mut settings.common.shadow)
            .shown(Preview::Open);

        self.form.group(text.groups.closed_notch);
        self.toggle(titles::COLORED_BARS, |settings| {
            &mut settings.common.colored_bars
        })
        .when(settings.closed_song)
        .shown(Preview::Closed);

        self.form.group(text.groups.colors);
        let title = text.choices[titles::SLIDER_COLOR];
        self.option(title, &text.slider_choices, &SliderColor::ALL, |settings| {
            &mut settings.common.slider_color
        })
        .shown(Preview::Open);
        let choices = [text.windows.system_accent, text.accent_choices[1]];
        let selected = settings.accent.is_some().into();
        self.choice(
            text.accent,
            choices.map(Item::new),
            selected,
            |settings, index| {
                settings.accent = (index == 1).then(|| settings.accent.unwrap_or(FIRST_ACCENT));
            },
        )
        .when(settings.slider_color == SliderColor::Accent)
        .shown(Preview::Open);
        if let Some(accent) = settings.accent {
            self.color(text.accent_color, accent, |settings, color| {
                settings.accent = Some(color);
            })
            .when(settings.slider_color == SliderColor::Accent)
            .shown(Preview::Open);
        }
    }

    fn player(&mut self) {
        let (text, settings) = (self.text, self.settings);
        self.form.group(text.groups.closed_notch);
        self.toggle(titles::CLOSED_SONG, |settings| {
            &mut settings.common.closed_song
        })
        .shown(Preview::Closed);
        let describe = |value| format!("{value:.0} s");
        self.number(titles::PAUSE_DELAY, PAUSE_DELAYS, describe, |settings| {
            &mut settings.common.pause_delay
        })
        .when(settings.closed_song || settings.closed_lyrics);

        self.form.group(text.groups.open_notch);
        self.toggle(titles::GLOW, |settings| &mut settings.common.glow)
            .shown(Preview::Open);
        self.toggle(titles::TINT, |settings| &mut settings.common.tint)
            .shown(Preview::Open);

        self.form.group(text.groups.buttons);
        for (slot, control) in settings.controls.into_iter().enumerate() {
            let title = format!("{} {}", text.slot, slot + 1);
            let items = CONTROLS.map(|(index, _)| Item::new(text.controls[index]));
            let selected = position(&CONTROLS.map(|(_, control)| control), control);
            self.choice(title, items, selected, move |settings, index| {
                settings.controls[slot] = CONTROLS[index].1;
            })
            .shown(Preview::Open);
        }
    }

    fn lyrics(&mut self) {
        let (text, settings) = (self.text, self.settings);
        let size = |value| format!("{value:.0} pt");
        let below = settings.closed_place == PeekStyle::Below;
        self.form.group(text.groups.closed_notch);
        self.toggle(titles::CLOSED_LYRICS, |settings| {
            &mut settings.common.closed_lyrics
        })
        .shown(Preview::Closed);
        let title = text.choices[titles::CLOSED_PLACE];
        self.option(title, &text.peek_choices, &PeekStyle::ALL, |settings| {
            &mut settings.common.closed_place
        })
        .when(settings.closed_lyrics)
        .shown(Preview::Closed);
        self.lines(settings.closed_next_lines, |settings, lines| {
            settings.closed_next_lines = lines;
        })
        // Di samping notch selalu ada satu baris berikutnya.
        .when(settings.closed_lyrics && below)
        .shown(Preview::Closed);
        self.number(titles::FONT_SIZE, CLOSED_FONT_SIZES, size, |settings| {
            &mut settings.common.closed_font_size
        })
        .when(settings.closed_lyrics)
        .shown(Preview::Closed);

        self.form.group(text.groups.open_notch);
        self.lines(settings.next_lines, |settings, lines| {
            settings.next_lines = lines;
        })
        .shown(Preview::Open);
        self.number(titles::FONT_SIZE, FONT_SIZES, size, |settings| {
            &mut settings.common.font_size
        })
        .shown(Preview::Open);

        self.form.group(text.windows.letters);
        self.font();
        let weights = &text.windows.weights;
        self.option(text.windows.weight, weights, &Weight::ALL, |settings| {
            &mut settings.weight
        });

        self.form.group(text.groups.lines);
        let title = text.choices[titles::ROLL];
        self.option(title, &text.roll_choices, &Roll::ALL, |settings| {
            &mut settings.common.roll
        });
        let beside = settings.closed_lyrics && !below;
        let closed_next = settings.closed_lyrics && settings.closed_next_lines > 0;
        self.toggle(titles::SMALLER_NEXT, |settings| {
            &mut settings.common.smaller_next
        })
        .when(settings.next_lines > 0 || beside || closed_next);

        self.form.group("Pinyin");
        self.toggle(titles::PINYIN, |settings| &mut settings.common.pinyin);

        self.form.group(text.groups.colors);
        self.color(text.text_color, settings.text_color, |settings, color| {
            settings.text_color = color;
        });
        self.color(
            text.pinyin_color,
            settings.pinyin_color,
            |settings, color| settings.pinyin_color = color,
        )
        .when(settings.pinyin);
    }

    /// Banyaknya baris berikutnya yang ikut tampil.
    fn lines(&mut self, lines: usize, set: fn(&mut Settings, usize)) -> &mut Row {
        let items = self.text.next_lines_choices.map(Item::new);
        self.choice(self.text.next_lines, items, lines, set)
    }

    /// Font yang punya huruf Mandarin lebih dulu. Setiap nama ditulis dengan font-nya sendiri.
    fn font(&mut self) {
        let text = &self.text.windows;
        let mut items = vec![Item::new(text.default_font)];
        let mut names = vec![None];
        for (han, heading) in [(true, text.chinese_fonts), (false, text.other_fonts)] {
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
        // Font yang sudah dihapus diganti Windows dengan font bawaannya.
        let selected = position(&names, self.settings.font.clone());
        self.choice(text.font, items, selected, move |settings, index| {
            settings.font = names[index].clone();
        });
        self.form.add(text.font_hint, Control::Hint);
    }

    fn about(&mut self) {
        let text = self.text;
        self.form.add("", Control::Icon);
        self.form
            .add(text.app_name, Control::Fact("Notch Tail".to_string()));
        self.form
            .add(text.version, Control::Fact(update::version_name()));
        self.toggle(titles::AUTO_UPDATE, |settings| {
            &mut settings.common.auto_update
        });
        self.form.add(text.created_by, Control::Link(AUTHOR_URL));
        self.form
            .add(text.license, Control::Fact("GPL-3.0".to_string()));
    }
}

/// Warna pertama setelah pengguna memilih warna aksennya sendiri.
const FIRST_ACCENT: Color = Color(0, 120, 212);

fn position<T: PartialEq>(all: &[T], value: T) -> usize {
    all.iter().position(|item| *item == value).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        let family = |name: &str, han| Family {
            name: name.to_string(),
            han,
        };
        Facts {
            displays: ["1", "2"]
                .map(|name| (name.to_string(), format!("Layar {name}")))
                .into(),
            login: false,
            families: [
                family("Arial", false),
                family("KaiTi", true),
                family("SimSun", true),
            ]
            .into(),
        }
    }

    fn rows(section: Section, settings: &Settings) -> Vec<Row> {
        let form = form(section, settings, &facts());
        form.groups.into_iter().flat_map(|(_, rows)| rows).collect()
    }

    /// Setiap kontrol mengubah pengaturan yang ditampilkannya sendiri, dan hanya itu.
    #[test]
    fn every_control_shows_what_it_changed() {
        // Warnanya dipilih sendiri supaya kotak warnanya ikut tampil.
        let common = notch_tail_core::settings::Settings {
            accent: Some(Color(1, 2, 3)),
            slider_color: SliderColor::Accent,
            ..Settings::default().common
        };
        let settings = Settings {
            common,
            ..Settings::default()
        };
        for section in Section::ALL {
            for (index, row) in rows(section, &settings).into_iter().enumerate() {
                let name = format!("{section:?}: {}", row.title);
                let after = |change: &dyn Fn(&mut Settings)| {
                    let mut changed = settings.clone();
                    change(&mut changed);
                    let mut valid = changed.clone();
                    valid.clamp();
                    assert_eq!(valid, changed, "{name}");
                    rows(section, &changed).swap_remove(index).control
                };
                match row.control {
                    Control::Switch(on, set) => {
                        let control = after(&|settings| set(settings, !on));
                        assert!(
                            matches!(control, Control::Switch(now, _) if now != on),
                            "{name}"
                        );
                    }
                    Control::Popup { items, set, .. } => {
                        for choice in 0..items.len() {
                            let control = after(&|settings| set(settings, choice));
                            let Control::Popup { selected, .. } = control else {
                                panic!("{name}");
                            };
                            assert_eq!(selected, choice, "{name}");
                        }
                    }
                    Control::Slider { range, set, .. } => {
                        for end in [range.0, range.1] {
                            let control = after(&|settings| set(settings, end));
                            assert!(
                                matches!(control, Control::Slider { value, .. } if value == end),
                                "{name}"
                            );
                        }
                    }
                    Control::Color(_, set) => {
                        let other = Color(9, 8, 7);
                        let control = after(&|settings| set(settings, other));
                        assert!(
                            matches!(control, Control::Color(color, _) if color == other),
                            "{name}"
                        );
                    }
                    Control::Login(_)
                    | Control::Link(_)
                    | Control::Fact(_)
                    | Control::Hint
                    | Control::Icon => {}
                }
            }
        }
    }

    #[test]
    fn titles_are_taken_from_the_right_place() {
        let text = Language::English.strings();
        for (index, word) in [
            (titles::CLOSED_LYRICS, "lyrics"),
            (titles::PINYIN, "pinyin"),
            (titles::OPEN_ON_HOVER, "hovering"),
            (titles::SHADOW, "shadow"),
            (titles::BIG_CORNERS, "corners"),
            (titles::COLORED_BARS, "visualizer"),
            (titles::CLOSED_SONG, "artwork"),
            (titles::SMALLER_NEXT, "upcoming"),
            (titles::AUTO_UPDATE, "update"),
        ] {
            let title = text.toggles[index].to_lowercase();
            assert!(title.contains(word), "{title} bukan {word}");
        }
    }

    #[test]
    fn chinese_fonts_come_first() {
        let rows = rows(Section::Lyrics, &Settings::default());
        let text = Language::Indonesian.strings();
        let font = rows.iter().find(|row| row.title == text.windows.font);
        let Control::Popup { items, .. } = &font.unwrap().control else {
            panic!("bukan popup");
        };
        let titles: Vec<_> = items.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(
            titles,
            [text.windows.default_font, "KaiTi", "SimSun", "Arial"]
        );
        let headings = items.iter().filter_map(|item| item.heading);
        assert!(headings.eq([text.windows.chinese_fonts, text.windows.other_fonts]));
    }

    #[test]
    fn settings_without_any_effect_are_disabled() {
        let text = Language::Indonesian.strings();
        let applies = |settings: &Settings, title: &str| {
            let rows = rows(Section::Lyrics, settings);
            let mut rows = rows.iter().filter(|row| row.title == title);
            rows.next().unwrap().applies
        };
        let mut settings = Settings::default();
        assert!(applies(&settings, text.next_lines));
        settings.closed_place = PeekStyle::Beside;
        assert!(!applies(&settings, text.next_lines), "selalu satu baris");
        assert!(applies(&settings, text.pinyin_color));
        settings.pinyin = false;
        assert!(!applies(&settings, text.pinyin_color));
    }
}
