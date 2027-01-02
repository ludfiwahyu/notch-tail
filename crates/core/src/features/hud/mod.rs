//! HUD volume, kecerahan layar, dan lampu keyboard: yang diubah, lama tampilnya, ikon, dan tulisannya.

pub mod media_keys;

use std::time::Duration;

use crate::strings::Strings;

/// Volume contoh saat tampilan HUD-nya diatur.
pub const SAMPLE_LEVEL: f32 = 0.6;
/// Lama HUD tampil setelah nilainya berubah.
pub const DURATION: Duration = Duration::from_millis(1500);

/// Urutannya sama dengan `Strings::levels`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Volume,
    Brightness,
    Keyboard,
}

/// Gambar di kiri HUD. Setiap platform punya gambarnya sendiri.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Muted,
    Quiet,
    Medium,
    Loud,
    Dim,
    Bright,
    KeysDim,
    KeysBright,
}

/// `percent` antara 0 dan 100.
pub fn volume_icon(percent: i64) -> Icon {
    match percent {
        ..=0 => Icon::Muted,
        1..33 => Icon::Quiet,
        33..66 => Icon::Medium,
        _ => Icon::Loud,
    }
}

pub fn icon(kind: Kind, percent: i64) -> Icon {
    match kind {
        Kind::Volume => volume_icon(percent),
        Kind::Brightness if percent < 60 => Icon::Dim,
        Kind::Brightness => Icon::Bright,
        Kind::Keyboard if percent > 50 => Icon::KeysBright,
        Kind::Keyboard => Icon::KeysDim,
    }
}

/// Tulisan di kanan HUD. `named` berarti namanya ikut tampil, jadi tempatnya cukup untuk sebuah kata.
pub fn value(kind: Kind, percent: i64, named: bool, text: &Strings) -> String {
    if kind == Kind::Volume && percent == 0 && named {
        text.muted.to_string()
    } else {
        format!("{percent}%")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language;

    #[test]
    fn the_icon_follows_the_level() {
        let volumes = [0, 1, 32, 33, 65, 66, 100].map(volume_icon);
        let [muted, quiet, medium, loud] = [Icon::Muted, Icon::Quiet, Icon::Medium, Icon::Loud];
        assert_eq!(volumes, [muted, quiet, quiet, medium, medium, loud, loud]);
        assert_eq!(icon(Kind::Brightness, 59), Icon::Dim);
        assert_eq!(icon(Kind::Brightness, 60), Icon::Bright);
        assert_eq!(icon(Kind::Keyboard, 51), Icon::KeysBright);
    }

    #[test]
    fn a_silent_volume_says_so_when_there_is_room() {
        let text = Language::English.strings();
        assert_eq!(value(Kind::Volume, 0, true, text), text.muted);
        assert_eq!(value(Kind::Volume, 0, false, text), "0%");
        assert_eq!(value(Kind::Brightness, 0, true, text), "0%");
        assert_eq!(value(Kind::Volume, 40, true, text), "40%");
    }
}
