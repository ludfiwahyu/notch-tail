//! Status baterai dan gambarnya.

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
use notch_tail_core::strings::Strings;

const LOW: i32 = 20;
/// Lebar gambar baterai.
const WIDTH: f64 = 30.0;
const HEIGHT: f64 = 17.0;
const GAP: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// Persen.
    pub level: i32,
    pub charging: bool,
    pub plugged_in: bool,
    pub low_power: bool,
    /// Menit sampai penuh. `None` bila tidak diisi atau belum bisa diperkirakan.
    pub minutes_to_full: Option<i32>,
}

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

impl Battery {
    /// Keterangan bila pengisi daya, pengisian, atau Low Power Mode baru saja berubah.
    pub fn news(self, old: Self, text: &Strings) -> Option<&'static str> {
        if self.plugged_in != old.plugged_in {
            Some(text.plugged[usize::from(self.plugged_in)])
        } else if self.low_power != old.low_power {
            Some(text.low_power[usize::from(self.low_power)])
        } else if self.charging != old.charging {
            Some(if self.charging {
                text.charging
            } else if self.level < 100 {
                text.not_charging
            } else {
                text.fully_charged
            })
        } else {
            None
        }
    }

    /// Baris-baris di jendela kecil yang muncul saat baterainya diklik.
    pub fn details(self, text: &Strings) -> Vec<(&'static str, String)> {
        let mut rows = Vec::new();
        if self.low_power {
            rows.push(("bolt.circle", text.low_power[1].to_string()));
        }
        rows.push(if self.charging {
            ("bolt.fill", text.charging.to_string())
        } else if self.plugged_in {
            ("powerplug.fill", text.plugged[1].to_string())
        } else {
            ("battery.100", text.on_battery.to_string())
        });
        if let Some(minutes) = self.minutes_to_full {
            let (hours, minutes) = (minutes / 60, minutes % 60);
            rows.push((
                "clock",
                format!("{}: {hours}:{minutes:02}", text.until_full),
            ));
        }
        rows
    }

    fn color(self) -> Retained<NSColor> {
        if self.low_power {
            NSColor::systemYellowColor()
        } else if self.charging || self.plugged_in || self.level == 100 {
            NSColor::systemGreenColor()
        } else if self.level <= LOW {
            NSColor::systemRedColor()
        } else {
            NSColor::whiteColor()
        }
    }

    /// Persentase dan baterai, rata kanan. `icons` menambahkan petir atau colokan selama mengisi.
    pub fn image(self, percentage: bool, icons: bool) -> Retained<NSImage> {
        // SAFETY: konstanta AppKit.
        let (regular, thin) = unsafe { (NSFontWeightRegular, NSFontWeightThin) };
        let font = NSFont::monospacedDigitSystemFontOfSize_weight(12.0, regular);
        let label = if percentage {
            format!("{}%", self.level)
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
            let filled = inner.width * f64::from(self.level.clamp(4, 100)) / 100.0;
            self.color().setFill();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                NSRect::new(
                    NSPoint::new(left + 3.0, bottom + 3.0),
                    NSSize::new(filled, inner.height),
                ),
                2.0,
                2.0,
            )
            .fill();

            let icon = if !icons {
                return;
            } else if self.charging {
                "bolt.fill"
            } else if self.plugged_in {
                "powerplug.fill"
            } else {
                return;
            };
            let icon = symbol(icon, 10.0, regular, &white);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language;

    const IDLE: Battery = Battery {
        level: 80,
        charging: false,
        plugged_in: false,
        low_power: false,
        minutes_to_full: None,
    };

    #[test]
    fn only_important_changes_are_news() {
        let text = Language::English.strings();
        let news = |new: Battery, old| new.news(old, text);
        assert_eq!(news(IDLE, IDLE), None);
        assert_eq!(news(Battery { level: 79, ..IDLE }, IDLE), None);
        let plugged = Battery {
            plugged_in: true,
            ..IDLE
        };
        assert_eq!(news(plugged, IDLE), Some(text.plugged[1]));
        assert_eq!(news(IDLE, plugged), Some(text.plugged[0]));
        let charging = Battery {
            charging: true,
            ..plugged
        };
        assert_eq!(news(charging, plugged), Some(text.charging));
        assert_eq!(news(plugged, charging), Some(text.not_charging));
        let full = Battery {
            level: 100,
            ..plugged
        };
        assert_eq!(news(full, charging), Some(text.fully_charged));
    }

    #[test]
    fn details_show_the_time_until_full() {
        let text = Language::English.strings();
        let charging = Battery {
            charging: true,
            plugged_in: true,
            minutes_to_full: Some(65),
            ..IDLE
        };
        let rows = charging.details(text);
        assert_eq!(rows[0].1, text.charging);
        assert!(rows[1].1.ends_with("1:05"));
        assert_eq!(IDLE.details(text)[0].1, text.on_battery);
    }

    /// `cargo test print_battery -- --ignored --nocapture`
    #[test]
    #[ignore = "bergantung pada Mac-nya"]
    fn print_battery() {
        println!("{:?}", read());
    }
}
