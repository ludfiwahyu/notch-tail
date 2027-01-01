//! Pembuat isi jendela pengaturan: kelompok berjudul yang berisi baris, dengan nama pengaturan di kiri
//! dan kontrolnya di kanan.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSColorWell, NSColorWellStyle, NSControl,
    NSControlSize, NSControlStateValueOff, NSControlStateValueOn, NSFont, NSFontWeightSemibold,
    NSLayoutAttribute, NSLayoutConstraintOrientation, NSPopUpButton, NSSlider, NSStackView,
    NSSwitch, NSTextAlignment, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation,
    NSView,
};
use objc2_foundation::{NSRect, NSSize, NSString};

use crate::settings::{Choice, Color, Number, Settings, Toggle, WithAlpha};
use notch_tail_core::strings::Strings;

/// Lebar popup dan tombol perekam pintasan.
pub const CONTROL_WIDTH: f64 = 200.0;
const COLOR_WIDTH: f64 = 44.0;
const SLIDER_WIDTH: f64 = 150.0;
const VALUE_WIDTH: f64 = 44.0;
const ROW_HEIGHT: f64 = 36.0;
/// Jarak isi baris dari tepi kartunya, ke samping dan ke atas.
const PADDING: NSSize = NSSize::new(12.0, 8.0);
const TITLE_GAP: f64 = 6.0;
const GROUP_GAP: f64 = 20.0;
const CORNER_RADIUS: f64 = 8.0;
/// Prioritas nama pengaturan, supaya dilipat sebelum kontrolnya terpotong.
const YIELDING: f32 = 250.0;
/// Prioritas kelompok kontrol yang tidak boleh melebar melebihi isinya.
const SNUG: f32 = 750.0;

/// Kontrol yang isinya mengikuti pengaturan selama jendelanya terbuka.
enum Control {
    Toggle(Toggle, Retained<NSSwitch>),
    Choice(Choice, Retained<NSPopUpButton>),
    /// Slider dan tulisan nilainya.
    Number(Number, Retained<NSSlider>, Retained<NSTextField>),
}

pub struct Linked {
    control: Control,
    /// Nama pengaturannya, yang ikut redup selama tidak ada pengaruhnya.
    title: Retained<NSTextField>,
}

impl Linked {
    /// Menyamakan kontrol dengan pengaturan.
    pub fn refresh(&self, settings: &Settings) {
        let mut values = settings.clone();
        let applies = match &self.control {
            Control::Toggle(toggle, switch) => {
                switch.setState(state(*toggle.of(&mut values)));
                toggle.applies(settings)
            }
            Control::Choice(choice, popup) => {
                popup.selectItemAtIndex(choice.get(settings) as isize);
                choice.applies(settings)
            }
            Control::Number(number, slider, label) => {
                let value = *number.of(&mut values);
                slider.setDoubleValue(value);
                label.setStringValue(&NSString::from_str(&number.describe(value)));
                number.applies(settings)
            }
        };
        let control: &NSControl = match &self.control {
            Control::Toggle(_, switch) => switch,
            Control::Choice(_, popup) => popup,
            Control::Number(_, slider, _) => slider,
        };
        control.setEnabled(applies);
        let color = if applies {
            NSColor::labelColor()
        } else {
            NSColor::tertiaryLabelColor()
        };
        self.title.setTextColor(Some(&color));
    }
}

pub struct Form<'a> {
    pub mtm: MainThreadMarker,
    /// Menerima semua action.
    pub target: &'a AnyObject,
    pub text: &'static Strings,
    pub settings: Settings,
    pub linked: Vec<Linked>,
    /// Semua kelompok, dari atas ke bawah.
    pub groups: Retained<NSStackView>,
    /// Judul kelompok yang belum punya baris. Kelompok kosong tidak pernah tampil.
    title: Option<String>,
    /// Baris-baris kelompok terakhir.
    rows: Option<Retained<NSStackView>>,
}

impl<'a> Form<'a> {
    pub fn new(mtm: MainThreadMarker, target: &'a AnyObject, settings: &Settings) -> Self {
        let groups = column(mtm);
        groups.setSpacing(TITLE_GAP);
        Self {
            mtm,
            target,
            text: settings.language.strings(),
            settings: settings.clone(),
            linked: Vec::new(),
            groups,
            title: None,
            rows: None,
        }
    }

    /// Baris-baris berikutnya masuk ke kelompok ini.
    pub fn group(&mut self, title: &str) {
        self.title = Some(title.into());
        self.rows = None;
    }

    pub fn toggle(&mut self, toggle: Toggle) {
        let on = *toggle.of(&mut self.settings);
        let title = self.text.toggles[toggle as usize];
        let action = sel!(toggleSetting:);
        let (switch, title) = self.switch(title, toggle as isize, on, action);
        let control = Control::Toggle(toggle, switch);
        self.linked.push(Linked { control, title });
    }

    pub fn option(&mut self, choice: Choice, choices: &[&str]) {
        let title = self.text.choices[choice as usize];
        let selected = choice.get(&self.settings);
        let action = sel!(chooseOption:);
        let (popup, title) = self.choice(title, choices, selected, action);
        popup.setTag(choice as isize);
        let control = Control::Choice(choice, popup);
        self.linked.push(Linked { control, title });
    }

    pub fn number(&mut self, number: Number) {
        let (min, max, _) = number.range();
        // SAFETY: `target` punya action ini.
        let slider = unsafe {
            NSSlider::sliderWithValue_minValue_maxValue_target_action(
                min,
                min,
                max,
                Some(self.target),
                Some(sel!(changeNumber:)),
                self.mtm,
            )
        };
        slider.setTag(number as isize);
        set_width(&slider, SLIDER_WIDTH);
        let value = NSTextField::labelWithString(&NSString::new(), self.mtm);
        value.setAlignment(NSTextAlignment::Right);
        value.setTextColor(Some(&NSColor::secondaryLabelColor()));
        set_width(&value, VALUE_WIDTH);
        let both = NSStackView::new(self.mtm);
        both.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        both.addArrangedSubview(&slider);
        both.addArrangedSubview(&value);
        // Selebar isinya, supaya slidernya tetap rata kanan.
        let axis = NSLayoutConstraintOrientation::Horizontal;
        both.setHuggingPriority_forOrientation(SNUG, axis);
        let title = self.text.numbers[number as usize];
        slider.setAccessibilityLabel(Some(&NSString::from_str(title)));
        let title = self.row(title, &both);
        let control = Control::Number(number, slider, value);
        self.linked.push(Linked { control, title });
    }

    /// Mengembalikan juga nama pengaturannya, sama seperti fungsi-fungsi di bawahnya.
    pub fn switch(
        &mut self,
        title: &str,
        tag: isize,
        on: bool,
        action: Sel,
    ) -> (Retained<NSSwitch>, Retained<NSTextField>) {
        let switch = NSSwitch::new(self.mtm);
        switch.setControlSize(NSControlSize::Small);
        switch.setTag(tag);
        switch.setState(state(on));
        let title = self.add(title, &switch, Some(action));
        (switch, title)
    }

    pub fn choice(
        &mut self,
        title: &str,
        choices: &[&str],
        selected: usize,
        action: Sel,
    ) -> (Retained<NSPopUpButton>, Retained<NSTextField>) {
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(self.mtm),
            NSRect::ZERO,
            false,
        );
        for choice in choices {
            popup.addItemWithTitle(&NSString::from_str(choice));
        }
        popup.selectItemAtIndex(selected as isize);
        set_width(&popup, CONTROL_WIDTH);
        let title = self.add(title, &popup, Some(action));
        (popup, title)
    }

    pub fn color(&mut self, title: &str, color: Color, action: Sel) {
        let well = NSColorWell::colorWellWithStyle(NSColorWellStyle::Default, self.mtm);
        well.setSupportsAlpha(false);
        well.setColor(&color.with_alpha(1.0));
        set_width(&well, COLOR_WIDTH);
        self.add(title, &well, Some(action));
    }

    /// Tombol biasa di samping `title`.
    pub fn button(&mut self, title: &str, label: &str, action: Sel) -> Retained<NSButton> {
        // SAFETY: `target` punya semua action yang dipakai di jendela ini.
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(label),
                Some(self.target),
                Some(action),
                self.mtm,
            )
        };
        self.add(title, &button, None);
        button
    }

    /// Tulisan yang tidak bisa diubah di samping `title`.
    pub fn fact(&mut self, title: &str, value: &str) {
        let value = NSTextField::labelWithString(&NSString::from_str(value), self.mtm);
        value.setTextColor(Some(&NSColor::secondaryLabelColor()));
        self.add(title, &value, None);
    }

    /// Keterangan di bawah baris sebelumnya.
    pub fn hint(&mut self, text: &str) {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        label.setSelectable(false);
        yield_width(&label);
        let row = NSView::new(self.mtm);
        pin(
            &row,
            &label,
            NSSize::new(PADDING.width, 0.0),
            PADDING.height,
        );
        self.push(&row, false);
    }

    /// Kontrol apa pun di samping `title`. Mengembalikan nama pengaturannya.
    pub fn add(
        &mut self,
        title: &str,
        control: &NSControl,
        action: Option<Sel>,
    ) -> Retained<NSTextField> {
        if let Some(action) = action {
            // SAFETY: `target` punya semua action yang dipakai di jendela ini.
            unsafe {
                control.setTarget(Some(self.target));
                control.setAction(Some(action));
            }
        }
        control.setAccessibilityLabel(Some(&NSString::from_str(title)));
        self.row(title, control)
    }

    fn row(&mut self, title: &str, control: &NSView) -> Retained<NSTextField> {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(title), self.mtm);
        label.setSelectable(false);
        yield_width(&label);
        let row = NSView::new(self.mtm);
        for view in [&**label, control] {
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            row.addSubview(view);
        }
        let NSSize { width, height } = PADDING;
        let (top, left) = (row.topAnchor(), row.leadingAnchor());
        for constraint in [
            label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&left, width),
            label
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&control.leadingAnchor(), -width),
            control
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&row.trailingAnchor(), -width),
            label
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            control
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            label
                .topAnchor()
                .constraintGreaterThanOrEqualToAnchor_constant(&top, height),
            row.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(ROW_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        self.push(&row, true);
        label
    }

    /// Menambahkan baris ke kelompok terakhir, dengan garis pemisah di atasnya.
    pub fn push(&mut self, row: &NSView, separated: bool) {
        let rows = match &self.rows {
            Some(rows) => rows.clone(),
            None => self.start_card(),
        };
        if separated && rows.arrangedSubviews().count() > 0 {
            let line = NSBox::new(self.mtm);
            line.setBoxType(NSBoxType::Separator);
            line.heightAnchor()
                .constraintEqualToConstant(1.0)
                .setActive(true);
            stretch(&rows, &line, PADDING.width);
        }
        stretch(&rows, row, 0.0);
    }

    fn start_card(&mut self) -> Retained<NSStackView> {
        if let Some(title) = self.title.take() {
            let label = NSTextField::labelWithString(&NSString::from_str(&title), self.mtm);
            // SAFETY: konstanta AppKit.
            let bold = unsafe { NSFontWeightSemibold };
            label.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, bold)));
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            stretch(&self.groups, &label, 0.0);
        }
        let card = NSBox::new(self.mtm);
        card.setBoxType(NSBoxType::Custom);
        card.setTitlePosition(NSTitlePosition::NoTitle);
        card.setCornerRadius(CORNER_RADIUS);
        card.setBorderWidth(1.0);
        card.setBorderColor(&NSColor::separatorColor());
        card.setFillColor(&NSColor::quaternarySystemFillColor());
        card.setContentViewMargins(NSSize::ZERO);
        let rows = column(self.mtm);
        rows.setSpacing(0.0);
        card.setContentView(Some(&rows));
        stretch(&self.groups, &card, 0.0);
        self.groups.setCustomSpacing_afterView(GROUP_GAP, &card);
        self.rows = Some(rows.clone());
        rows
    }
}

fn state(on: bool) -> isize {
    if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}

fn column(mtm: MainThreadMarker) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::CenterX);
    stack
}

/// Menambahkan view selebar `stack`, dikurangi `inset` di kiri dan kanannya.
fn stretch(stack: &NSStackView, view: &NSView, inset: f64) {
    stack.addArrangedSubview(view);
    view.widthAnchor()
        .constraintEqualToAnchor_constant(&stack.widthAnchor(), -2.0 * inset)
        .setActive(true);
}

/// Memasang `child` seluas `parent`, dengan jarak ke samping dan ke atas, dan jarak ke bawah sendiri.
pub fn pin(parent: &NSView, child: &NSView, inset: NSSize, bottom: f64) {
    child.setTranslatesAutoresizingMaskIntoConstraints(false);
    parent.addSubview(child);
    let NSSize { width, height } = inset;
    for constraint in [
        child
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&parent.leadingAnchor(), width),
        child
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&parent.trailingAnchor(), -width),
        child
            .topAnchor()
            .constraintEqualToAnchor_constant(&parent.topAnchor(), height),
        child
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&parent.bottomAnchor(), -bottom),
    ] {
        constraint.setActive(true);
    }
}

pub fn set_width(view: &NSView, width: f64) {
    view.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
}

/// Teksnya dilipat bila jendelanya sempit, bukan menggeser kontrolnya.
fn yield_width(label: &NSTextField) {
    let axis = NSLayoutConstraintOrientation::Horizontal;
    label.setContentCompressionResistancePriority_forOrientation(YIELDING, axis);
    label.setContentHuggingPriority_forOrientation(YIELDING, axis);
}
