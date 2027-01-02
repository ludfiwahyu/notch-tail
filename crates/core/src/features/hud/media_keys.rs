//! Yang dilakukan tombol volume, kecerahan, dan lampu keyboard selama HUD-nya tampil di notch.

use super::Kind;
use crate::settings::OptionKey;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    VolumeUp,
    VolumeDown,
    Mute,
    BrightnessUp,
    BrightnessDown,
    KeyboardUp,
    KeyboardDown,
}

/// Besar perubahan sekali tekan, antara 0 dan 1.
#[derive(Clone, Copy, Debug)]
pub struct Steps {
    pub usual: f32,
    /// Selama Option atau Alt ditekan bersama Shift.
    pub fine: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Change(Kind, f32),
    Mute,
    /// Hanya menampilkan HUD.
    Show(Kind),
    OpenSettings(Kind),
    Nothing,
}

/// `held` berarti Option atau Alt, Shift, dan Command sedang ditekan.
pub fn action(key: Key, held: [bool; 3], option_key: OptionKey, steps: Steps) -> Action {
    let [option, shift, command] = held;
    // Command mengalihkan tombol kecerahan ke lampu keyboard.
    let screen = if command {
        Kind::Keyboard
    } else {
        Kind::Brightness
    };
    let (kind, direction) = match key {
        Key::VolumeUp => (Kind::Volume, 1.0),
        Key::VolumeDown => (Kind::Volume, -1.0),
        Key::Mute => (Kind::Volume, 0.0),
        Key::BrightnessUp => (screen, 1.0),
        Key::BrightnessDown => (screen, -1.0),
        Key::KeyboardUp => (Kind::Keyboard, 1.0),
        Key::KeyboardDown => (Kind::Keyboard, -1.0),
    };
    if option && !shift {
        match option_key {
            OptionKey::OpenSettings => Action::OpenSettings(kind),
            OptionKey::ShowHud => Action::Show(kind),
            OptionKey::Nothing => Action::Nothing,
        }
    } else if key == Key::Mute {
        Action::Mute
    } else {
        let step = if option { steps.fine } else { steps.usual };
        Action::Change(kind, direction * step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [bool; 3] = [false; 3];
    const STEPS: Steps = Steps {
        usual: 0.1,
        fine: 0.02,
    };

    #[test]
    fn keys_change_the_right_level() {
        let act = |key, held| action(key, held, OptionKey::OpenSettings, STEPS);
        assert_eq!(act(Key::VolumeUp, NONE), Action::Change(Kind::Volume, 0.1));
        let dimmer = Action::Change(Kind::Brightness, -0.1);
        assert_eq!(act(Key::BrightnessDown, NONE), dimmer);
        let darker = Action::Change(Kind::Keyboard, -0.1);
        assert_eq!(act(Key::KeyboardDown, NONE), darker);
        assert_eq!(act(Key::Mute, NONE), Action::Mute);
        let command = [false, false, true];
        let brighter = Action::Change(Kind::Keyboard, 0.1);
        assert_eq!(act(Key::BrightnessUp, command), brighter);
        let fine = [true, true, false];
        assert_eq!(act(Key::VolumeUp, fine), Action::Change(Kind::Volume, 0.02));
    }

    #[test]
    fn the_option_key_follows_the_setting() {
        let option = [true, false, false];
        for (setting, expected) in [
            (OptionKey::OpenSettings, Action::OpenSettings(Kind::Volume)),
            (OptionKey::ShowHud, Action::Show(Kind::Volume)),
            (OptionKey::Nothing, Action::Nothing),
        ] {
            for key in [Key::VolumeDown, Key::Mute] {
                assert_eq!(action(key, option, setting, STEPS), expected);
            }
        }
    }
}
