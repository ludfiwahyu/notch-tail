//! Membaca status baterai, dan gambarnya.

use notch_tail_core::notch::geometry::{Point, Rect, Segment, Size};
use windows::Win32::System::Power::{
    CallNtPowerInformation, GetSystemPowerStatus, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS,
    SystemBatteryState,
};
use windows::core::Result;

use crate::utils::drawing::{Canvas, Font, Paint, WHITE, Writer};

pub use notch_tail_core::features::battery::*;

const DIGITS: Font = Font::Regular(12.0);
/// Badan baterai dan kutub di kanannya.
const BODY: Size = Size::new(26.0, 13.0);
const POLE: Size = Size::new(1.5, 5.0);
/// Jarak isi dari tepi badannya.
const INSET: f64 = 2.5;
const GAP: f64 = 6.0;
/// Isi tersempit yang masih terlihat, dalam persen.
const LEAST: i32 = 4;
/// Nilai dari Windows bila tidak diketahui.
const UNKNOWN: u8 = 255;
const NO_BATTERY: u8 = 128;
const CHARGING: u8 = 8;

/// `None` di komputer tanpa baterai.
pub fn read() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    let mut state = SYSTEM_BATTERY_STATE::default();
    // SAFETY: keduanya hidup selama ditulis, dan ukurannya ikut dikirim.
    unsafe {
        GetSystemPowerStatus(&mut status).ok()?;
        // Hanya untuk perkiraan waktunya. Bila gagal, isinya tetap nol.
        let _ = CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<SYSTEM_BATTERY_STATE>() as u32,
        );
    }
    battery(status, state)
}

fn battery(status: SYSTEM_POWER_STATUS, state: SYSTEM_BATTERY_STATE) -> Option<Battery> {
    let (flag, level) = (status.BatteryFlag, status.BatteryLifePercent);
    if flag == UNKNOWN || flag & NO_BATTERY != 0 || level == UNKNOWN {
        return None;
    }
    let charging = flag & CHARGING != 0;
    Some(Battery {
        level: i32::from(level).min(100),
        charging,
        plugged_in: status.ACLineStatus == 1,
        low_power: status.SystemStatusFlag == 1,
        minutes_to_full: minutes_to_full(state).filter(|_| charging),
    })
}

/// Windows hanya memberi kecepatan pengisiannya, dalam miliwatt.
fn minutes_to_full(state: SYSTEM_BATTERY_STATE) -> Option<i32> {
    let rate = state.Rate as i32;
    let missing = state.MaxCapacity.checked_sub(state.RemainingCapacity)?;
    if rate <= 0 || missing == 0 {
        return None;
    }
    let minutes = f64::from(missing) / f64::from(rate) * 60.0;
    // Kecepatan yang baru mulai terukur menghasilkan perkiraan yang tidak masuk akal.
    (minutes < 24.0 * 60.0).then_some(minutes.ceil() as i32)
}

/// Persentase dan baterai.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub battery: Battery,
    pub percentage: bool,
    /// Petir atau colokan di dalamnya selama mengisi.
    pub icons: bool,
}

impl Picture {
    /// Digambar rata kanan di `area`. Mengembalikan tempat yang terpakai.
    pub fn draw(self, canvas: &Canvas, writer: &Writer, area: Rect, opacity: f64) -> Result<()> {
        let white = WHITE.faded(opacity);
        let middle = area.y + area.height / 2.0;
        let right = area.x + area.width;
        let pole = Rect::new(
            right - POLE.width,
            middle - POLE.height / 2.0,
            POLE.width,
            POLE.height,
        );
        let body = Rect::new(
            pole.x - 1.0 - BODY.width,
            middle - BODY.height / 2.0,
            BODY.width,
            BODY.height,
        );
        let faint = white.faded(0.5);
        canvas.bordered(body, 4.0, 1.0, faint);
        canvas.rounded(pole, POLE.width / 2.0, faint);
        let room = body.width - 2.0 * INSET;
        let level = f64::from(self.battery.level.clamp(LEAST, 100)) / 100.0;
        let filled = Rect::new(
            body.x + INSET,
            body.y + INSET,
            room * level,
            body.height - 2.0 * INSET,
        );
        canvas.rounded(filled, 2.0, paint(self.battery.tone()).faded(opacity));
        match self.battery.sign().filter(|_| self.icons) {
            Some(Sign::Charging) => bolt(canvas, body, white)?,
            Some(_) => plug(canvas, body, white),
            None => {}
        }
        if self.percentage {
            let text = writer.line(&format!("{}%", self.battery.level), DIGITS)?;
            let at = Point::new(
                body.x - GAP - text.size.width,
                middle - text.size.height / 2.0,
            );
            canvas.write(&text, at, white);
        }
        Ok(())
    }
}

/// Petir di tengah `area`.
fn bolt(canvas: &Canvas, area: Rect, paint: Paint) -> Result<()> {
    let (x, y) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
    let points = [
        (1.3, -5.3),
        (-3.3, 0.9),
        (-0.4, 0.9),
        (-1.3, 5.3),
        (3.3, -0.9),
        (0.4, -0.9),
    ];
    let [start, rest @ ..] = points.map(|(dx, dy)| Point::new(x + dx, y + dy));
    let lines = rest.map(Segment::Line);
    let outline: Vec<_> = [Segment::Move(start)].into_iter().chain(lines).collect();
    canvas.fill(&canvas.path(&outline)?, paint);
    Ok(())
}

/// Colokan di tengah `area`: dua pin, kepala, dan kabelnya.
fn plug(canvas: &Canvas, area: Rect, paint: Paint) {
    let (x, y) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
    for (left, top, width, height, radius) in [
        (-2.3, -4.5, 1.3, 3.0, 0.6),
        (1.0, -4.5, 1.3, 3.0, 0.6),
        (-3.5, -2.0, 7.0, 4.0, 1.5),
        (-0.65, 1.5, 1.3, 3.0, 0.6),
    ] {
        canvas.rounded(Rect::new(x + left, y + top, width, height), radius, paint);
    }
}

fn paint(tone: Tone) -> Paint {
    match tone {
        Tone::Yellow => Paint::new([1.0, 0.84, 0.04], 1.0),
        Tone::Green => Paint::new([0.19, 0.82, 0.35], 1.0),
        Tone::Red => Paint::new([1.0, 0.27, 0.23], 1.0),
        Tone::White => WHITE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_without_a_battery_has_none() {
        for (flag, level) in [(NO_BATTERY, UNKNOWN), (UNKNOWN, UNKNOWN), (0, UNKNOWN)] {
            let status = SYSTEM_POWER_STATUS {
                BatteryFlag: flag,
                BatteryLifePercent: level,
                ..Default::default()
            };
            assert_eq!(battery(status, SYSTEM_BATTERY_STATE::default()), None);
        }
    }

    #[test]
    fn charging_is_read_with_the_time_until_full() {
        let status = SYSTEM_POWER_STATUS {
            ACLineStatus: 1,
            BatteryFlag: CHARGING | 1,
            BatteryLifePercent: 70,
            SystemStatusFlag: 0,
            ..Default::default()
        };
        let state = SYSTEM_BATTERY_STATE {
            MaxCapacity: 50_000,
            RemainingCapacity: 35_000,
            Rate: 30_000,
            ..Default::default()
        };
        let expected = Battery {
            level: 70,
            charging: true,
            plugged_in: true,
            low_power: false,
            minutes_to_full: Some(30),
        };
        assert_eq!(battery(status, state), Some(expected));
        // Selama dipakai, kecepatannya negatif.
        let used = SYSTEM_BATTERY_STATE {
            Rate: -12_000_i32 as u32,
            ..state
        };
        assert_eq!(minutes_to_full(used), None);
        let status = SYSTEM_POWER_STATUS {
            ACLineStatus: 0,
            BatteryFlag: 0,
            SystemStatusFlag: 1,
            ..status
        };
        let saving = battery(status, used).unwrap();
        assert!(saving.low_power && !saving.charging && !saving.plugged_in);
    }

    /// `cargo test -p notch-tail-windows print_battery -- --ignored --nocapture`
    #[test]
    #[ignore = "bergantung pada komputernya"]
    fn print_battery() {
        println!("{:?}", read());
    }
}
