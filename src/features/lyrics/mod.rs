//! Lirik: mencari, menyimpan, menerjemahkan, menampilkan, dan mengeditnya.

pub mod editor;
pub mod lrc;
pub mod overlay;
pub mod pinyin;
pub mod search;
pub mod translation;
pub mod view;

use std::time::Duration;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSMenu;

use crate::components::menu::context_menu;
use crate::features::music::sync::State;
use crate::settings::{Meaning, Settings, Toggle};
use view::{Content, Line, ROLL_LEAD_MS, Shown};

/// Jeda antar baris yang lebih pendek dari ini tidak menyembunyikan tempat liriknya.
pub const GAP_DELAY: Duration = Duration::from_secs(1);

/// Lirik contoh, tampil selama jendela pengaturan terbuka dan tidak ada lirik.
const SAMPLE: [(&str, &str); 4] = [
    ("这是一行歌词", "Zhè shì yì háng gēcí"),
    ("这是第二行", "Zhè shì dì èr háng"),
    ("这是第三行", "Zhè shì dì sān háng"),
    ("这是第四行", "Zhè shì dì sì háng"),
];

/// Baris yang sedang dinyanyikan bersama `next_lines` baris sesudahnya, dan bagian baris itu yang
/// sudah dinyanyikan. `still` berarti barisnya berganti tanpa bergulir.
pub fn now(state: &State, settings: &Settings, next_lines: usize, still: bool) -> (Content, f64) {
    let lead = if still { 0 } else { ROLL_LEAD_MS };
    let offset = settings.offset_ms + lead;
    let content = state.content(offset, next_lines);
    (visible(content, settings), state.progress(offset))
}

/// Lirik contoh untuk melihat hasil pengaturan.
pub fn sample(settings: &Settings, next_lines: usize) -> Content {
    let meaning = match settings.meaning {
        Meaning::Off => None,
        Meaning::Indonesian => Some("Ini satu baris lirik"),
        Meaning::English => Some("This is one line of lyrics"),
    };
    let lines = SAMPLE.iter().take(1 + next_lines).enumerate();
    let lines = lines.map(|(index, (text, pinyin))| Shown {
        index,
        slot: index,
        line: Line {
            text: text.to_string(),
            pinyin: Some(pinyin.to_string()),
            meaning: meaning.map(str::to_string),
        },
    });
    let content = Content {
        lines: lines.collect(),
        pinyin: true,
        meaning: meaning.is_some(),
    };
    visible(content, settings)
}

/// Menu klik kanan di notch dan di lirik yang melayang.
pub fn menu(mtm: MainThreadMarker, settings: &Settings) -> Retained<NSMenu> {
    let text = settings.language.strings();
    let move_lyrics = text.move_lyrics[usize::from(settings.overlay)];
    context_menu(
        mtm,
        &[
            (text.edit_lyrics, sel!(editLyrics:), 0),
            (text.refetch_lyrics, sel!(refetchLyrics:), 0),
            (move_lyrics, sel!(toggleSetting:), Toggle::Overlay as isize),
            (text.settings, sel!(openSettings:), 0),
        ],
    )
}

fn visible(mut content: Content, settings: &Settings) -> Content {
    if !settings.pinyin {
        content.pinyin = false;
        for shown in &mut content.lines {
            shown.line.pinyin = None;
        }
    }
    content
}
