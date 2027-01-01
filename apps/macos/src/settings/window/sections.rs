//! Isi setiap bagian jendela pengaturan. Untuk menambah pengaturan, tambahkan barisnya di sini.

use objc2::sel;
use objc2_app_kit::{NSApplication, NSColor, NSImageScaling, NSImageView, NSView};
use objc2_foundation::{NSSize, NSString};

use super::form::{CONTROL_WIDTH, Form, pin, set_width};
use super::{Facts, Section, position};
use crate::app::AUTHOR_URL;
use crate::features::calendar::{Access, List};
use crate::features::shelf::view::service_names;
use crate::features::update;
use crate::settings::shortcuts::Recorder;
use crate::settings::{
    Choice, Control, Height, Language, Meaning, Number, ShortcutAction, Source, Toggle,
};
use notch_tail_core::strings::LANGUAGE_NAMES;

/// Nama aplikasi di pilihan sumber musik. Yang terakhir di `Source::ALL` adalah `any_app`.
const SOURCES: [&str; 3] = ["Spotify", "Apple Music", "YouTube Music"];
const APP_ICON: f64 = 72.0;

impl Form<'_> {
    pub fn section(&mut self, section: Section, facts: &Facts) {
        match section {
            Section::General => self.general(facts),
            Section::Behavior => self.behavior(),
            Section::Appearance => self.appearance(),
            Section::Player => self.player(),
            Section::Lyrics => self.lyrics(),
            Section::Hud => self.hud(facts.accessibility),
            Section::Battery => self.battery(),
            Section::Shelf => self.shelf(),
            Section::Calendar => self.calendar(&facts.lists, facts.access),
            Section::Mirror => self.toggles(&[Toggle::Mirror, Toggle::RoundMirror]),
            Section::About => self.about(),
        }
    }

    fn toggles(&mut self, toggles: &[Toggle]) {
        for toggle in toggles {
            self.toggle(*toggle);
        }
    }

    fn general(&mut self, facts: &Facts) {
        let text = self.text;
        self.group(text.groups.app);
        let selected = position(&Language::ALL, self.settings.language);
        let action = sel!(chooseLanguage:);
        self.choice(text.language, &LANGUAGE_NAMES, selected, action);
        self.toggle(Toggle::MenuIcon);
        self.switch(text.login, 0, facts.login, sel!(toggleLogin:));

        self.group(text.display);
        let names = facts.displays.iter().map(|(_, name)| name.as_str());
        let names: Vec<_> = [text.automatic].into_iter().chain(names).collect();
        let chosen = facts
            .displays
            .iter()
            .position(|(id, _)| Some(id) == self.settings.display.as_ref());
        let selected = chosen.map_or(0, |index| index + 1);
        let action = sel!(chooseDisplay:);
        let (popup, _) = self.choice(text.shown_on, &names, selected, action);
        popup.setEnabled(!self.settings.all_displays);
        self.toggles(&[Toggle::AllDisplays, Toggle::SwitchDisplay]);

        self.group(text.groups.closed_size);
        self.option(Choice::NotchHeight, &text.height_choices);
        if self.settings.notch_height == Height::Custom {
            self.number(Number::CustomHeight);
        }
        self.option(Choice::PlainHeight, &text.height_choices);
        if self.settings.plain_height == Height::Custom {
            self.number(Number::CustomPlainHeight);
        }

        self.group(text.groups.hiding);
        self.option(Choice::Fullscreen, &text.fullscreen_choices);
        self.toggles(&[Toggle::HideInRecordings, Toggle::LockScreen]);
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

        self.group(text.groups.shortcuts);
        for (index, title) in text.shortcuts.into_iter().enumerate() {
            let shortcut = self.settings.shortcuts[index].clone();
            let action = sel!(recordShortcut:);
            let recorder = Recorder::new(self.mtm, shortcut, self.target, action, text);
            recorder.setTag(ShortcutAction::ALL[index] as isize);
            set_width(&recorder, CONTROL_WIDTH);
            self.add(title, &recorder, None);
        }
    }

    fn appearance(&mut self) {
        let text = self.text;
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
        self.option(Choice::SliderColor, &text.slider_choices);
        let accent = self.settings.accent;
        let selected = accent.is_some().into();
        let action = sel!(chooseAccent:);
        self.choice(text.accent, &text.accent_choices, selected, action);
        if let Some(color) = accent {
            self.color(text.accent_color, color, sel!(changeAccent:));
        }
    }

    fn player(&mut self) {
        let text = self.text;
        self.group(text.groups.source);
        let names: Vec<_> = SOURCES.into_iter().chain([text.any_app]).collect();
        self.option(Choice::Source, &names);
        if self.settings.source == Source::YoutubeMusic {
            self.hint(text.youtube_hint);
        }

        self.group(text.groups.closed_notch);
        self.toggle(Toggle::ClosedSong);
        self.number(Number::PauseDelay);
        self.toggle(Toggle::Peek);
        self.option(Choice::PeekStyle, &text.peek_choices);

        self.group(text.groups.open_notch);
        self.toggles(&[Toggle::Glow, Toggle::Tint]);

        self.group(text.groups.buttons);
        for (index, control) in self.settings.controls.into_iter().enumerate() {
            let title = format!("{} {}", text.slot, index + 1);
            let selected = position(&Control::ALL, control);
            let action = sel!(chooseControl:);
            let (popup, _) = self.choice(&title, &text.controls, selected, action);
            popup.setTag(index as isize);
        }
    }

    fn lyrics(&mut self) {
        let (text, settings) = (self.text, self.settings.clone());
        self.group(text.groups.closed_notch);
        self.toggle(Toggle::ClosedLyrics);
        self.option(Choice::ClosedPlace, &text.peek_choices);
        self.toggle(Toggle::ClosedNext);
        self.number(Number::ClosedFontSize);

        self.group(text.groups.open_notch);
        self.number(Number::FontSize);

        self.group(text.overlay);
        self.toggle(Toggle::Overlay);
        self.hint(text.overlay_hint);
        self.number(Number::OverlayFontSize);
        self.number(Number::OverlayBackdrop);

        self.group(text.groups.lines);
        self.option(Choice::Roll, &text.roll_choices);
        self.choice(
            text.next_lines,
            &text.next_lines_choices,
            settings.next_lines,
            sel!(chooseNextLines:),
        );
        self.hint(text.next_lines_hint);
        self.toggle(Toggle::SmallerNext);

        self.group(text.groups.words);
        self.toggle(Toggle::Pinyin);
        self.choice(
            text.meaning,
            &text.meaning_choices,
            position(&Meaning::ALL, settings.meaning),
            sel!(chooseMeaning:),
        );

        self.group(text.groups.colors);
        let (pinyin, meaning) = (settings.pinyin_color, settings.meaning_color);
        self.color(text.text_color, settings.text_color, sel!(changeTextColor:));
        self.color(text.pinyin_color, pinyin, sel!(changePinyinColor:));
        self.color(text.meaning_color, meaning, sel!(changeMeaningColor:));
    }

    fn hud(&mut self, permitted: bool) {
        let text = self.text;
        self.group("HUD");
        self.toggle(Toggle::Hud);
        if self.settings.hud && !permitted {
            let action = sel!(openAccessibilityAccess:);
            self.button(text.accessibility_denied, text.open_system_settings, action);
        }
        self.option(Choice::OptionKey, &text.option_choices);

        self.group(text.appearance);
        self.toggles(&[Toggle::HudGradient, Toggle::HudGlow, Toggle::HudAccent]);

        self.group(text.groups.closed_notch);
        self.option(Choice::HudStyle, &text.peek_choices);
        self.toggle(Toggle::HudPercentage);

        self.group(text.groups.open_notch);
        self.toggles(&[Toggle::HudOpen, Toggle::HudOpenPercentage]);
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
        let services = service_names();
        let chosen = position(&services, self.settings.share_service.clone());
        // Pilihan terakhir berupa nama kosong.
        let names: Vec<&str> = services
            .iter()
            .map(|name| match name.as_str() {
                "" => text.share_menu,
                name => name,
            })
            .collect();
        self.choice(text.share_service, &names, chosen, sel!(chooseService:));
    }

    fn calendar(&mut self, lists: &[List], access: [Access; 2]) {
        let text = self.text;
        self.group(text.calendar);
        self.toggles(&[
            Toggle::Calendar,
            Toggle::HideCompleted,
            Toggle::HideAllDay,
            Toggle::FullTitles,
            Toggle::ScrollToNext,
        ]);
        if !self.settings.calendar {
            return;
        }
        for (reminders, title, denied, action) in [
            (
                false,
                text.calendars,
                text.calendar_denied,
                sel!(openCalendarAccess:),
            ),
            (
                true,
                text.reminder_lists,
                text.reminders_denied,
                sel!(openReminderAccess:),
            ),
        ] {
            self.group(title);
            if access[usize::from(reminders)] == Access::Denied {
                self.button(denied, text.open_system_settings, action);
                continue;
            }
            for (index, list) in lists.iter().enumerate() {
                if list.reminders == reminders {
                    let on = !self.settings.hidden_calendars.contains(&list.id);
                    let action = sel!(toggleCalendar:);
                    self.switch(&list.title, index as isize, on, action);
                }
            }
        }
    }

    fn about(&mut self) {
        let text = self.text;
        let app = NSApplication::sharedApplication(self.mtm);
        if let Some(icon) = app.applicationIconImage() {
            let picture = NSImageView::imageViewWithImage(&icon, self.mtm);
            picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            picture
                .heightAnchor()
                .constraintEqualToConstant(APP_ICON)
                .setActive(true);
            let row = NSView::new(self.mtm);
            pin(&row, &picture, NSSize::new(0.0, 16.0), 16.0);
            self.push(&row, true);
        }
        self.fact(text.app_name, "Notch Tail");
        self.fact(text.version, &update::version_name());
        self.toggle(Toggle::AutoUpdate);
        let address = AUTHOR_URL.trim_start_matches("https://");
        let link = self.button(text.created_by, address, sel!(openAuthor:));
        link.setBordered(false);
        link.setContentTintColor(Some(&NSColor::linkColor()));
        link.setToolTip(Some(&NSString::from_str(AUTHOR_URL)));
        self.fact(text.license, "GPL-3.0");
    }
}
