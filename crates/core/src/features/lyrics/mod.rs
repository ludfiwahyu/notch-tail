//! Lirik: mencari, menyimpan, menerjemahkan, dan memilih baris yang tampil.

pub mod editor;
pub mod layout;
pub mod lrc;
pub mod overlay;
pub mod pinyin;
pub mod search;
pub mod translation;

use std::time::Duration;

use crate::features::music::sync::State;
use crate::settings::{Meaning, Settings};

/// Jeda antar baris yang lebih pendek dari ini tidak menyembunyikan tempat liriknya.
pub const GAP_DELAY: Duration = Duration::from_secs(1);

/// Guliran dimulai lebih awal, supaya baris berganti tepat di timestamp.
pub const ROLL_LEAD_MS: i64 = 150;

/// Lirik contoh, tampil selama jendela pengaturan terbuka dan tidak ada lirik.
const SAMPLE: [(&str, &str); 4] = [
    ("这是一行歌词", "Zhè shì yì háng gēcí"),
    ("这是第二行", "Zhè shì dì èr háng"),
    ("这是第三行", "Zhè shì dì sān háng"),
    ("这是第四行", "Zhè shì dì sì háng"),
];

/// Satu baris lirik yang siap ditampilkan.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub pinyin: Option<String>,
    pub meaning: Option<String>,
}

/// Baris lirik dan tempatnya di notch.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Urutan baris di dalam lagu.
    pub index: usize,
    /// 0 untuk baris yang sedang dinyanyikan, 1 dan seterusnya untuk baris berikutnya.
    pub slot: usize,
    pub line: Line,
}

impl Shown {
    /// Baris ini sama dengan `line` di urutan `index` yang sudah ditulis. Artinya boleh berbeda,
    /// karena bisa datang belakangan.
    pub fn is_written(&self, index: usize, line: &Line) -> bool {
        self.index == index && self.line.text == line.text && self.line.pinyin == line.pinyin
    }
}

/// Lirik yang tampil. `pinyin` dan `meaning` menyediakan tempat selama satu lagu, supaya baris
/// tidak bergeser saat salah satunya tidak punya pinyin atau artinya belum selesai diterjemahkan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub lines: Vec<Shown>,
    pub pinyin: bool,
    pub meaning: bool,
}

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

/// Baris yang sedang dinyanyikan, dan baris berikutnya sebagai isi tersendiri.
pub fn split(content: Content) -> (Content, Content) {
    let Content {
        lines,
        pinyin,
        meaning,
    } = content;
    let (current, next): (Vec<_>, Vec<_>) = lines.into_iter().partition(|shown| shown.slot == 0);
    let next = next.into_iter().map(|shown| Shown { slot: 0, ..shown });
    let part = |lines| Content {
        lines,
        pinyin,
        meaning,
    };
    (part(current), part(next.collect()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_and_next_line_are_on_different_sides() {
        let content = sample(&Settings::default(), 1);
        let (first, second) = (content.lines[0].clone(), content.lines[1].clone());
        let (current, next) = split(content);
        assert_eq!(current.lines, [first]);
        assert_eq!(next.lines[0].line, second.line);
        assert_eq!(next.lines[0].slot, 0);
        assert!(next.pinyin && next.meaning);
    }
}
