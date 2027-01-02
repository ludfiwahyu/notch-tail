//! Membaca status baterai, dan gambarnya.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2_app_kit::{
    NSBezierPath, NSColor, NSFont, NSFontWeightRegular, NSFontWeightThin, NSImage,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::{NSPoint, NSProcessInfo, NSRect, NSSize};
use objc2_io_kit::{
    IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription,
};

use crate::utils::drawing::{draw_text, symbol, text_size};

pub use notch_tail_core::features::battery::*;

/// Lebar gambar baterai.
const WIDTH: f64 = 30.0;
const HEIGHT: f64 = 17.0;
const GAP: f64 = 6.0;

/// `None` di Mac tanpa baterai.
pub fn read() -> Option<Battery> {
    let info = IOPSCopyPowerSourcesInfo()?;
    // SAFETY: `info` berasal dari IOPSCopyPowerSourcesInfo, dan isi daftarnya dari daftar yang sama.
    let source = unsafe {
        let sources = IOPSCopyPowerSourcesList(Some(&info))?;
        if sources.is_empty() {
            return None;
        }
        let first = NonNull::new(sources.value_at_index(0) as *mut c_void)?;
        IOPSGetPowerSourceDescription(Some(&info), Some(first.cast::<CFType>().as_ref()))?
    };
    let number = |key| value::<CFNumber>(&source, key)?.as_i32();
    let level = number("Current Capacity")?;
    let state = value::<CFString>(&source, "Power Source State")?;
    let charging = value::<CFBoolean>(&source, "Is Charging")?.as_bool();
    Some(Battery {
        level: level * 100 / number("Max Capacity")?.max(1),
        charging,
        plugged_in: state.to_string() == "AC Power",
        low_power: NSProcessInfo::processInfo().isLowPowerModeEnabled(),
        minutes_to_full: number("Time to Full Charge").filter(|&minutes| charging && minutes > 0),
    })
}

fn value<T: objc2_core_foundation::ConcreteType>(
    source: &CFDictionary,
    key: &str,
) -> Option<CFRetained<T>> {
    let key = CFString::from_str(key);
    // SAFETY: isi kamus ini semuanya objek Core Foundation, dan tipenya diperiksa sebelum dipakai.
    unsafe {
        let value = source.value((&raw const *key).cast());
        let value = NonNull::new(value as *mut CFType)?;
        CFRetained::retain(value).downcast::<T>().ok()
    }
}

fn color(tone: Tone) -> Retained<NSColor> {
    match tone {
        Tone::Yellow => NSColor::systemYellowColor(),
        Tone::Green => NSColor::systemGreenColor(),
        Tone::Red => NSColor::systemRedColor(),
        Tone::White => NSColor::whiteColor(),
    }
}

/// Nama gambarnya di SF Symbols.
pub fn symbol_name(sign: Sign) -> &'static str {
    match sign {
        Sign::LowPower => "bolt.circle",
        Sign::Charging => "bolt.fill",
        Sign::PluggedIn => "powerplug.fill",
        Sign::OnBattery => "battery.100",
        Sign::UntilFull => "clock",
    }
}

/// Persentase dan baterai, rata kanan. `icons` menambahkan petir atau colokan selama mengisi.
pub fn image(battery: Battery, percentage: bool, icons: bool) -> Retained<NSImage> {
    // SAFETY: konstanta AppKit.
    let (regular, thin) = unsafe { (NSFontWeightRegular, NSFontWeightThin) };
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(12.0, regular);
    let label = if percentage {
        format!("{}%", battery.level)
    } else {
        String::new()
    };
    let text = text_size(&label, &font);
    let left = if percentage { text.width + GAP } else { 0.0 };
    crate::utils::drawing::image(NSSize::new(left + WIDTH, HEIGHT), || {
        let white = NSColor::whiteColor();
        draw_text(
            &label,
            &font,
            &white,
            NSPoint::new(0.0, (HEIGHT - text.height) / 2.0),
        );

        let faint = NSColor::colorWithWhite_alpha(1.0, 0.5);
        let outline = symbol("battery.0", 20.0, thin, &faint);
        let ratio = outline.size().height / outline.size().width;
        let height = WIDTH * ratio;
        let bottom = (HEIGHT - height) / 2.0;
        outline.drawInRect(NSRect::new(
            NSPoint::new(left, bottom),
            NSSize::new(WIDTH, height),
        ));

        // Bagian dalam gambar baterai, tanpa kutubnya.
        let inner = NSSize::new(WIDTH - 8.0, height - 6.0);
        let filled = inner.width * f64::from(battery.level.clamp(4, 100)) / 100.0;
        color(battery.tone()).setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            NSRect::new(
                NSPoint::new(left + 3.0, bottom + 3.0),
                NSSize::new(filled, inner.height),
            ),
            2.0,
            2.0,
        )
        .fill();

        let Some(sign) = battery.sign().filter(|_| icons) else {
            return;
        };
        let icon = symbol(symbol_name(sign), 10.0, regular, &white);
        let size = icon.size();
        icon.drawInRect(NSRect::new(
            NSPoint::new(
                left + 3.0 + (inner.width - size.width) / 2.0,
                (HEIGHT - size.height) / 2.0,
            ),
            size,
        ));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `cargo test print_battery -- --ignored --nocapture`
    #[test]
    #[ignore = "bergantung pada Mac-nya"]
    fn print_battery() {
        println!("{:?}", read());
    }
}
