//! Dialog pilihan format gambar.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSButton, NSControl,
    NSControlStateValueOn, NSPopUpButton, NSSlider, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};

use crate::features::shelf::images::{Conversion, Format};
use notch_tail_core::strings::Strings;

const FORM: NSSize = NSSize::new(360.0, 154.0);
const LABEL_WIDTH: f64 = 100.0;
const VALUE_WIDTH: f64 = 60.0;
const ROW: f64 = 32.0;
const QUALITY: f64 = 0.85;
/// Sisi terpanjang untuk pilihan besar, sedang, dan kecil.
const SIZES: [f64; 3] = [1280.0, 640.0, 320.0];

pub struct Controls {
    format: Retained<NSPopUpButton>,
    size: Retained<NSPopUpButton>,
    custom: Retained<NSTextField>,
    metadata: Retained<NSButton>,
    quality: Retained<NSSlider>,
    percent: Retained<NSTextField>,
}

define_class!(
    // SAFETY: NSObject boleh di-subclass, dan Form tidak mengimplementasikan Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Controls]
    struct Form;

    unsafe impl NSObjectProtocol for Form {}

    impl Form {
        #[unsafe(method(changeConversion:))]
        fn change(&self, _sender: &AnyObject) {
            self.refresh();
        }
    }
);

impl Form {
    fn refresh(&self) {
        let controls = self.ivars();
        let lossy = self.format().is_lossy();
        controls.quality.setEnabled(lossy);
        let percent = if lossy {
            format!("{:.0}%", controls.quality.doubleValue() * 100.0)
        } else {
            String::new()
        };
        controls
            .percent
            .setStringValue(&NSString::from_str(&percent));
        controls.custom.setEnabled(self.is_custom());
    }

    fn format(&self) -> Format {
        Format::ALL[self.ivars().format.indexOfSelectedItem() as usize]
    }

    /// Pilihan terakhir berarti ukurannya diketik sendiri.
    fn is_custom(&self) -> bool {
        self.ivars().size.indexOfSelectedItem() as usize == SIZES.len() + 1
    }

    fn conversion(&self) -> Conversion {
        let controls = self.ivars();
        let max_size = if self.is_custom() {
            let typed = controls.custom.stringValue().to_string();
            typed.trim().parse().ok().filter(|size| *size >= 1.0)
        } else {
            let index = controls.size.indexOfSelectedItem() as usize;
            index.checked_sub(1).map(|index| SIZES[index])
        };
        Conversion {
            format: self.format(),
            quality: controls.quality.doubleValue(),
            max_size,
            keep_metadata: controls.metadata.state() == NSControlStateValueOn,
        }
    }
}

/// `None` bila dibatalkan.
pub fn ask(mtm: MainThreadMarker, text: &Strings) -> Option<Conversion> {
    let view = NSView::new(mtm);
    view.setFrameSize(FORM);
    let place = |control: &NSControl, row: usize, x: f64, width: f64| {
        control.sizeToFit();
        let height = control.frame().size.height;
        let middle = FORM.height - (row as f64 + 0.5) * ROW;
        control.setFrame(NSRect::new(
            NSPoint::new(x, middle - height / 2.0),
            NSSize::new(width, height),
        ));
        control.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
        view.addSubview(control);
    };
    let popup = |choices: &[&str]| {
        let popup =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        for choice in choices {
            popup.addItemWithTitle(&NSString::from_str(choice));
        }
        popup
    };
    let room = FORM.width - LABEL_WIDTH;
    for (row, title) in [(0, text.format), (1, text.image_size), (3, text.quality)] {
        let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        place(&label, row, 0.0, LABEL_WIDTH);
    }
    let format = popup(&Format::ALL.map(Format::name));
    place(&format, 0, LABEL_WIDTH, room);
    let size = popup(&text.image_sizes);
    place(&size, 1, LABEL_WIDTH, room - VALUE_WIDTH - 8.0);
    let custom = NSTextField::textFieldWithString(ns_string!(""), mtm);
    custom.setPlaceholderString(Some(ns_string!("1920")));
    place(&custom, 1, FORM.width - VALUE_WIDTH, VALUE_WIDTH);
    // SAFETY: tanpa target dan action.
    let metadata = unsafe {
        let title = NSString::from_str(text.keep_metadata);
        NSButton::checkboxWithTitle_target_action(&title, None, None, mtm)
    };
    metadata.setState(NSControlStateValueOn);
    place(&metadata, 2, LABEL_WIDTH, room);
    // SAFETY: tanpa target dan action.
    let quality = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(
            QUALITY, 0.0, 1.0, None, None, mtm,
        )
    };
    place(&quality, 3, LABEL_WIDTH, room - VALUE_WIDTH);
    let percent = NSTextField::labelWithString(ns_string!("100%"), mtm);
    percent.setAlignment(NSTextAlignment::Right);
    place(&percent, 3, FORM.width - VALUE_WIDTH, VALUE_WIDTH);

    let form = Form::alloc(mtm).set_ivars(Controls {
        format,
        size,
        custom,
        metadata,
        quality,
        percent,
    });
    // SAFETY: signature init milik NSObject.
    let form: Retained<Form> = unsafe { msg_send![super(form), init] };
    let controls = form.ivars();
    let changing: [&NSControl; 3] = [&controls.format, &controls.size, &controls.quality];
    for control in changing {
        // SAFETY: `form` punya action ini dan hidup sampai dialognya ditutup.
        unsafe {
            control.setTarget(Some(&form));
            control.setAction(Some(sel!(changeConversion:)));
        }
    }
    form.refresh();

    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text.convert_title));
    alert.addButtonWithTitle(&NSString::from_str(text.convert));
    alert.addButtonWithTitle(&NSString::from_str(text.cancel));
    alert.setAccessoryView(Some(&view));
    (alert.runModal() == NSAlertFirstButtonReturn).then(|| form.conversion())
}
