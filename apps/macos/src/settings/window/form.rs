//! Menggambar isi jendela pengaturan dengan kontrol AppKit: kelompok berjudul yang berisi baris, dengan
//! nama pengaturan di kiri dan kontrolnya di kanan. Baris-barisnya sendiri ada di `settings/page.rs`
//! di `core`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBox, NSBoxType, NSButton, NSColor, NSColorSpace, NSColorWell,
    NSColorWellStyle, NSControl, NSControlSize, NSControlStateValueOff, NSControlStateValueOn,
    NSFont, NSFontAttributeName, NSFontWeightSemibold, NSImageScaling, NSImageView,
    NSLayoutAttribute, NSLayoutConstraintOrientation, NSMenuItem, NSPopUpButton, NSSlider,
    NSStackView, NSSwitch, NSTextAlignment, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSAttributedString, NSDictionary, NSRect, NSSize, NSString};

use super::board::Pad;
use crate::settings::page::{Control, Form, Item, Request, Row};
use crate::settings::shortcuts::{Recorded, Recorder};
use crate::settings::{Color, Number, WithAlpha};
use crate::utils::drawing::font;
use notch_tail_core::strings::Strings;

/// Lebar popup dan tombol perekam pintasan.
const CONTROL_WIDTH: f64 = 200.0;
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
const APP_ICON: f64 = 72.0;
/// `tag` judul kelompok di popup, yang tidak bisa dipilih.
const HEADING: isize = -1;

/// Kontrol di sebuah baris.
enum View {
    Switch(Retained<NSSwitch>),
    Popup(Retained<NSPopUpButton>),
    /// Slider dan tulisan nilainya.
    Slider(Retained<NSSlider>, Retained<NSTextField>),
    Board(Retained<Pad>),
    Color(Retained<NSColorWell>),
    Shortcut(Retained<Recorder>),
    /// Isinya tidak berubah selama barisnya ada.
    Fixed,
}

/// Baris yang isinya mengikuti pengaturan selama jendelanya terbuka.
pub struct Linked {
    view: View,
    /// Nama pengaturannya, yang ikut redup selama tidak ada pengaruhnya.
    title: Option<Retained<NSTextField>>,
}

impl Linked {
    /// Menyamakan kontrol dengan barisnya.
    pub fn refresh(&self, row: &Row) {
        match (&self.view, &row.control) {
            (View::Switch(switch), Control::Switch(on, _) | Control::Login(on)) => {
                switch.setState(state(*on));
            }
            (View::Popup(popup), Control::Popup { selected, .. }) => {
                popup.selectItemWithTag(*selected as isize);
            }
            (View::Slider(slider, label), Control::Slider(number, value)) => {
                slider.setDoubleValue(*value);
                label.setStringValue(&NSString::from_str(&number.describe(*value)));
            }
            (View::Board(pad), Control::Board(sizes)) => pad.show(*sizes),
            // Warna yang sama tidak dipasang lagi, supaya panel warnanya tidak bergeser sendiri.
            (View::Color(well), Control::Color(color, _)) if rgb(&well.color()) != *color => {
                well.setColor(&color.with_alpha(1.0));
            }
            (View::Shortcut(recorder), Control::Shortcut(_, name) | Control::Chord(name)) => {
                recorder.set_name(name);
            }
            _ => {}
        }
        let control: &NSControl = match &self.view {
            View::Switch(switch) => switch,
            View::Popup(popup) => popup,
            View::Slider(slider, _) => slider,
            View::Board(pad) => pad,
            View::Color(well) => well,
            View::Shortcut(recorder) => recorder,
            View::Fixed => return,
        };
        control.setEnabled(row.applies);
        if let Some(title) = &self.title {
            let color = if row.applies {
                NSColor::labelColor()
            } else {
                NSColor::tertiaryLabelColor()
            };
            title.setTextColor(Some(&color));
        }
    }

    /// Yang diminta pengguna lewat kontrol ini.
    pub fn request(&self, row: &Row) -> Option<Request> {
        match &self.view {
            View::Switch(_) | View::Fixed => row.pressed(),
            View::Popup(popup) => row.chosen(usize::try_from(popup.selectedTag()).ok()?),
            View::Slider(slider, _) => row.slid(slider.doubleValue()),
            View::Board(pad) => row.sized(pad.take()?),
            View::Color(well) => row.colored(rgb(&well.color())),
            View::Shortcut(recorder) => match recorder.take()? {
                Recorded::Shortcut(shortcut) => row.recorded(shortcut),
                Recorded::Chord(chord) => row.held(chord),
            },
        }
    }
}

/// Semua kelompok di `form`, dari atas ke bawah, dan kontrol di setiap barisnya. `target` menerima
/// action-nya, dengan `tag` berupa letak barisnya.
pub fn build(
    mtm: MainThreadMarker,
    target: &AnyObject,
    text: &'static Strings,
    form: &Form,
) -> (Retained<NSStackView>, Vec<Linked>) {
    let groups = column(mtm);
    groups.setSpacing(TITLE_GAP);
    let mut linked: Vec<Linked> = Vec::new();
    for (title, rows) in &form.groups {
        let card = start_card(mtm, &groups, title);
        for row in rows {
            let builder = Builder {
                mtm,
                target,
                text,
                card: &card,
                tag: linked.len() as isize,
            };
            let added = builder.add(row);
            added.refresh(row);
            linked.push(added);
        }
    }
    (groups, linked)
}

/// Membuat satu baris.
struct Builder<'a> {
    mtm: MainThreadMarker,
    target: &'a AnyObject,
    text: &'static Strings,
    /// Baris-baris kelompoknya.
    card: &'a NSStackView,
    tag: isize,
}

impl Builder<'_> {
    fn add(&self, row: &Row) -> Linked {
        let title = row.title.as_str();
        match &row.control {
            Control::Switch(..) | Control::Login(_) => {
                let switch = NSSwitch::new(self.mtm);
                switch.setControlSize(NSControlSize::Small);
                let title = self.control(title, &switch);
                Linked {
                    view: View::Switch(switch),
                    title: Some(title),
                }
            }
            Control::Popup { items, .. } => {
                let popup = self.popup(items);
                set_width(&popup, CONTROL_WIDTH);
                let title = self.control(title, &popup);
                Linked {
                    view: View::Popup(popup),
                    title: Some(title),
                }
            }
            Control::Slider(number, _) => self.slider(title, *number),
            Control::Board(sizes) => {
                let pad = Pad::new(self.mtm, *sizes, self.target, sel!(changeRow:));
                pad.setTag(self.tag);
                let title = self.below(title, &pad);
                Linked {
                    view: View::Board(pad),
                    title: Some(title),
                }
            }
            Control::Color(..) => {
                let well = NSColorWell::colorWellWithStyle(NSColorWellStyle::Default, self.mtm);
                well.setSupportsAlpha(false);
                set_width(&well, COLOR_WIDTH);
                let title = self.control(title, &well);
                Linked {
                    view: View::Color(well),
                    title: Some(title),
                }
            }
            Control::Shortcut(_, name) | Control::Chord(name) => {
                let action = sel!(recordShortcut:);
                let collects = matches!(row.control, Control::Chord(_));
                let (target, text) = (self.target, self.text);
                let recorder = Recorder::new(self.mtm, name, collects, target, action, text);
                recorder.setTag(self.tag);
                recorder.setAccessibilityLabel(Some(&NSString::from_str(title)));
                set_width(&recorder, CONTROL_WIDTH);
                let title = self.row(title, &recorder);
                Linked {
                    view: View::Shortcut(recorder),
                    title: Some(title),
                }
            }
            Control::Permit(_, label) => self.fixed(title, &self.button(label)),
            Control::Link(address) => {
                let link = self.button(address.trim_start_matches("https://"));
                link.setBordered(false);
                link.setContentTintColor(Some(&NSColor::linkColor()));
                link.setToolTip(Some(&NSString::from_str(address)));
                self.fixed(title, &link)
            }
            Control::Fact(value) => {
                let value = NSTextField::labelWithString(&NSString::from_str(value), self.mtm);
                value.setTextColor(Some(&NSColor::secondaryLabelColor()));
                value.setAccessibilityLabel(Some(&NSString::from_str(title)));
                self.fixed(title, &value)
            }
            Control::Hint => {
                self.hint(title);
                Linked {
                    view: View::Fixed,
                    title: None,
                }
            }
            Control::Icon => {
                self.icon();
                Linked {
                    view: View::Fixed,
                    title: None,
                }
            }
        }
    }

    fn fixed(&self, title: &str, view: &NSView) -> Linked {
        Linked {
            view: View::Fixed,
            title: Some(self.row(title, view)),
        }
    }

    /// Memasang action-nya, lalu menaruhnya di samping `title`. Mengembalikan nama pengaturannya.
    fn control(&self, title: &str, control: &NSControl) -> Retained<NSTextField> {
        // SAFETY: `target` punya action ini.
        unsafe {
            control.setTarget(Some(self.target));
            control.setAction(Some(sel!(changeRow:)));
        }
        control.setTag(self.tag);
        control.setAccessibilityLabel(Some(&NSString::from_str(title)));
        self.row(title, control)
    }

    /// `tag` setiap pilihannya adalah letaknya di `items`, karena judul kelompok juga terhitung.
    fn popup(&self, items: &[Item]) -> Retained<NSPopUpButton> {
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(self.mtm),
            NSRect::ZERO,
            false,
        );
        let Some(menu) = popup.menu() else {
            return popup;
        };
        for (index, item) in items.iter().enumerate() {
            if let Some(heading) = item.heading {
                let heading = NSString::from_str(heading);
                let heading = NSMenuItem::sectionHeaderWithTitle(&heading, self.mtm);
                heading.setTag(HEADING);
                menu.addItem(&heading);
            }
            let title = NSString::from_str(&item.title);
            let entry = NSMenuItem::new(self.mtm);
            entry.setTitle(&title);
            entry.setTag(index as isize);
            if item.typeface.family.is_some() {
                let font = font(&item.typeface, NSFont::systemFontSize());
                // SAFETY: konstanta AppKit, dan nilainya memang NSFont.
                let title = unsafe {
                    let attributes =
                        NSDictionary::from_slices(&[NSFontAttributeName], &[&*font as &AnyObject]);
                    NSAttributedString::new_with_attributes(&title, &attributes)
                };
                entry.setAttributedTitle(Some(&title));
            }
            menu.addItem(&entry);
        }
        popup
    }

    fn slider(&self, title: &str, number: Number) -> Linked {
        let (min, max, _) = number.range();
        let slider = NSSlider::new(self.mtm);
        slider.setMinValue(min);
        slider.setMaxValue(max);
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
        // SAFETY: `target` punya action ini.
        unsafe {
            slider.setTarget(Some(self.target));
            slider.setAction(Some(sel!(changeRow:)));
        }
        slider.setTag(self.tag);
        slider.setAccessibilityLabel(Some(&NSString::from_str(title)));
        let title = self.row(title, &both);
        Linked {
            view: View::Slider(slider, value),
            title: Some(title),
        }
    }

    fn button(&self, label: &str) -> Retained<NSButton> {
        // SAFETY: `target` punya action ini.
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(label),
                Some(self.target),
                Some(sel!(changeRow:)),
                self.mtm,
            )
        };
        button.setTag(self.tag);
        button
    }

    fn icon(&self) {
        let app = NSApplication::sharedApplication(self.mtm);
        let Some(icon) = app.applicationIconImage() else {
            return;
        };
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

    /// Keterangan di bawah baris sebelumnya.
    fn hint(&self, text: &str) {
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

    /// Kontrol yang memenuhi lebar barisnya, di bawah `title`.
    fn below(&self, title: &str, control: &NSView) -> Retained<NSTextField> {
        let label = self.title(title);
        let NSSize { width, height } = PADDING;
        let top = NSView::new(self.mtm);
        pin(&top, &label, NSSize::new(width - height, 0.0), height);
        let both = column(self.mtm);
        both.setSpacing(0.0);
        stretch(&both, &top, 0.0);
        stretch(&both, control, 0.0);
        let row = NSView::new(self.mtm);
        pin(&row, &both, NSSize::new(height, height), height);
        self.push(&row, true);
        label
    }

    fn title(&self, title: &str) -> Retained<NSTextField> {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(title), self.mtm);
        label.setSelectable(false);
        yield_width(&label);
        label
    }

    fn row(&self, title: &str, control: &NSView) -> Retained<NSTextField> {
        let label = self.title(title);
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

    /// Menambahkan baris ke kelompoknya, dengan garis pemisah di atasnya.
    fn push(&self, row: &NSView, separated: bool) {
        if separated && self.card.arrangedSubviews().count() > 0 {
            let line = NSBox::new(self.mtm);
            line.setBoxType(NSBoxType::Separator);
            line.heightAnchor()
                .constraintEqualToConstant(1.0)
                .setActive(true);
            stretch(self.card, &line, PADDING.width);
        }
        stretch(self.card, row, 0.0);
    }
}

/// Kartu baru di bawah kelompok terakhir, dengan judul di atasnya. Mengembalikan tempat barisnya.
fn start_card(mtm: MainThreadMarker, groups: &NSStackView, title: &str) -> Retained<NSStackView> {
    if !title.is_empty() {
        let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        // SAFETY: konstanta AppKit.
        let bold = unsafe { NSFontWeightSemibold };
        label.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, bold)));
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        stretch(groups, &label, 0.0);
    }
    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Custom);
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setCornerRadius(CORNER_RADIUS);
    card.setBorderWidth(1.0);
    card.setBorderColor(&NSColor::separatorColor());
    card.setFillColor(&NSColor::quaternarySystemFillColor());
    card.setContentViewMargins(NSSize::ZERO);
    let rows = column(mtm);
    rows.setSpacing(0.0);
    card.setContentView(Some(&rows));
    stretch(groups, &card, 0.0);
    groups.setCustomSpacing_afterView(GROUP_GAP, &card);
    rows
}

/// Merah, hijau, dan birunya.
pub fn rgb(color: &NSColor) -> Color {
    let (mut red, mut green, mut blue, mut alpha) = (0.0, 0.0, 0.0, 0.0);
    let color = color
        .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
        .expect("warna dari color well dan warna aksen bisa diubah ke sRGB");
    // SAFETY: keempat pointer menunjuk variabel lokal.
    unsafe { color.getRed_green_blue_alpha(&mut red, &mut green, &mut blue, &mut alpha) };
    let [red, green, blue] = [red, green, blue].map(|value| (value * 255.0).round() as u8);
    Color(red, green, blue)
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

fn set_width(view: &NSView, width: f64) {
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
