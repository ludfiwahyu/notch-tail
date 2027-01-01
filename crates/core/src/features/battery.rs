//! Status baterai: kabar yang ditampilkan di notch, rinciannya, serta warna dan tanda di gambarnya.

use std::time::{Duration, Instant};

use crate::strings::Strings;

/// Lama keterangannya tampil di notch yang tertutup.
pub const NOTICE_DURATION: Duration = Duration::from_secs(3);
/// Jarak antar pembacaan.
const INTERVAL: Duration = Duration::from_secs(1);
const LOW: i32 = 20;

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

/// Gambar kecil di baterai dan rinciannya. Setiap platform punya gambarnya sendiri.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    LowPower,
    Charging,
    PluggedIn,
    OnBattery,
    UntilFull,
}

/// Warna isi gambar baterainya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Yellow,
    Green,
    Red,
    White,
}

impl Battery {
    /// Keterangan bila pengisi daya, pengisian, atau mode hemat daya baru saja berubah.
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

    pub fn title(self, text: &Strings) -> String {
        format!("{} {}%", text.battery, self.level)
    }

    /// Baris-baris di jendela kecil yang muncul saat baterainya diklik.
    pub fn details(self, text: &Strings) -> Vec<(Sign, String)> {
        let mut rows = Vec::new();
        if self.low_power {
            rows.push((Sign::LowPower, text.low_power[1].to_string()));
        }
        rows.push(if self.charging {
            (Sign::Charging, text.charging.to_string())
        } else if self.plugged_in {
            (Sign::PluggedIn, text.plugged[1].to_string())
        } else {
            (Sign::OnBattery, text.on_battery.to_string())
        });
        if let Some(minutes) = self.minutes_to_full {
            let (hours, minutes) = (minutes / 60, minutes % 60);
            let time = format!("{}: {hours}:{minutes:02}", text.until_full);
            rows.push((Sign::UntilFull, time));
        }
        rows
    }

    pub fn tone(self) -> Tone {
        if self.low_power {
            Tone::Yellow
        } else if self.charging || self.plugged_in || self.level == 100 {
            Tone::Green
        } else if self.level <= LOW {
            Tone::Red
        } else {
            Tone::White
        }
    }

    /// Petir atau colokan di tengah gambarnya, selama pengisi dayanya terpasang.
    pub fn sign(self) -> Option<Sign> {
        if self.charging {
            Some(Sign::Charging)
        } else {
            self.plugged_in.then_some(Sign::PluggedIn)
        }
    }
}

/// Baterai yang dibaca berkala.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    battery: Option<Battery>,
    read_at: Option<Instant>,
}

impl Watch {
    /// `None` di komputer tanpa baterai.
    pub fn new(battery: Option<Battery>) -> Self {
        Self {
            battery,
            read_at: None,
        }
    }

    pub fn battery(self) -> Option<Battery> {
        self.battery
    }

    /// Dipanggil tiap tick. Mengembalikan keterangan bila ada yang baru saja berubah.
    pub fn update(
        &mut self,
        read: impl FnOnce() -> Option<Battery>,
        text: &Strings,
        now: Instant,
    ) -> Option<&'static str> {
        if self.read_at.is_some_and(|at| now - at < INTERVAL) {
            return None;
        }
        self.read_at = Some(now);
        let new = read();
        let old = std::mem::replace(&mut self.battery, new)?;
        new?.news(old, text)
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

    #[test]
    fn the_color_and_sign_follow_the_power() {
        assert_eq!((IDLE.tone(), IDLE.sign()), (Tone::White, None));
        assert_eq!(Battery { level: 20, ..IDLE }.tone(), Tone::Red);
        let plugged = Battery {
            level: 20,
            plugged_in: true,
            ..IDLE
        };
        let look = (plugged.tone(), plugged.sign());
        assert_eq!(look, (Tone::Green, Some(Sign::PluggedIn)));
        let saving = Battery {
            low_power: true,
            charging: true,
            ..plugged
        };
        let look = (saving.tone(), saving.sign());
        assert_eq!(look, (Tone::Yellow, Some(Sign::Charging)));
    }

    #[test]
    fn the_battery_is_read_once_per_second() {
        let text = Language::English.strings();
        let start = Instant::now();
        let plugged = Battery {
            plugged_in: true,
            ..IDLE
        };
        let mut watch = Watch::new(Some(IDLE));
        assert_eq!(watch.update(|| Some(IDLE), text, start), None);
        let soon = start + INTERVAL / 2;
        assert_eq!(watch.update(|| panic!("terlalu cepat"), text, soon), None);
        let later = start + INTERVAL;
        let news = watch.update(|| Some(plugged), text, later);
        assert_eq!(news, Some(text.plugged[1]));
        assert_eq!(watch.battery(), Some(plugged));
        // Baterainya dilepas, atau memang tidak ada.
        assert_eq!(watch.update(|| None, text, later + INTERVAL), None);
        assert_eq!(watch.battery(), None);
    }
}
