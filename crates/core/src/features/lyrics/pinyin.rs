//! Pinyin untuk lirik Mandarin.

use std::sync::LazyLock;

use ferrous_opencc::OpenCC;
use ferrous_opencc::config::BuiltinConfig;
use jieba_rs::Jieba;
use pinyin_pro::options::{PinyinOptions, PinyinOutput, TypeMode};
use pinyin_pro::pinyin;

use crate::features::lyrics::Line;

static T2S: LazyLock<OpenCC> =
    LazyLock::new(|| OpenCC::from_config(BuiltinConfig::T2s).expect("kamus bawaan valid"));
static JIEBA: LazyLock<Jieba> = LazyLock::new(Jieba::new);

/// Menambahkan pinyin ke setiap baris beraksara Han bila lagunya Mandarin.
pub fn annotate(lines: Vec<(i64, String)>) -> Vec<(i64, Line)> {
    let mandarin = is_mandarin(&lines);
    lines
        .into_iter()
        .map(|(time, text)| {
            let pinyin = (mandarin && text.contains(is_han)).then(|| to_pinyin(&text));
            let line = Line {
                text,
                pinyin,
                meaning: None,
            };
            (time, line)
        })
        .collect()
}

/// Lagu berkana dianggap Jepang, dan lagu yang lebih banyak berhangul dianggap Korea.
/// Baris kredit seperti "作曲 : 中島みゆき" dilewati karena bisa ada di lagu Mandarin.
fn is_mandarin(lines: &[(i64, String)]) -> bool {
    let count = |script: fn(char) -> bool| {
        lines
            .iter()
            .filter(|(_, text)| !text.contains([':', '：']) && text.contains(script))
            .count()
    };
    count(is_kana) == 0 && count(is_han) > count(is_hangul)
}

/// Aksara Tradisional menjadi Sederhana.
pub fn simplify(text: &str) -> String {
    T2S.convert(text)
}

fn to_pinyin(text: &str) -> String {
    // OpenCC tidak mengubah 妳, akibatnya terbaca "nǎi".
    let simplified = simplify(text).replace('妳', "你");
    // HMM dimatikan karena menghasilkan potongan salah, misalnya 立清宵 jadi satu kata.
    let tokens = JIEBA.cut(&simplified, false);
    let words: Vec<&str> = tokens
        .iter()
        .map(|token| {
            if token.word == "著" {
                "着"
            } else {
                token.word
            }
        })
        .collect();
    let options = PinyinOptions {
        type_mode: TypeMode::Array,
        tone_sandhi: false,
        ..Default::default()
    };
    // Seluruh baris sekaligus, supaya karakter dengan banyak bacaan dibaca sesuai konteks.
    let PinyinOutput::Arr(syllables) = pinyin(&words.concat(), options) else {
        unreachable!("TypeMode::Array selalu menghasilkan Arr");
    };
    debug_assert_eq!(
        syllables.len(),
        simplified.chars().count(),
        "satu elemen per karakter"
    );

    let mut syllables = syllables.into_iter();
    let mut output = String::new();
    let mut after_han = false;
    for word in words {
        let han = word.contains(is_han);
        let mut reading: String = syllables.by_ref().take(word.chars().count()).collect();
        if han && !output.contains(char::is_alphabetic) {
            reading = capitalize(&reading);
        }
        if (han || after_han)
            && output.ends_with(char::is_alphanumeric)
            && reading.starts_with(char::is_alphanumeric)
        {
            output.push(' ');
        }
        output.push_str(&reading);
        after_han = han;
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Pinyin tanpa nada, spasi, dan huruf besar, untuk membandingkan nama.
pub fn plain(text: &str) -> String {
    let reading = without_tones(&to_pinyin(text));
    let letters = reading.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Huruf bernada pinyin menjadi huruf biasa.
pub fn without_tones(text: &str) -> String {
    const TONES: [(&str, char); 6] = [
        ("āáǎà", 'a'),
        ("ēéěè", 'e'),
        ("īíǐì", 'i'),
        ("ōóǒò", 'o'),
        ("ūúǔù", 'u'),
        ("ǖǘǚǜü", 'u'),
    ];
    let plain = |c: char| {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let found = TONES.iter().find(|(toned, _)| toned.contains(lower));
        found.map_or(c, |&(_, letter)| letter)
    };
    text.chars().map(plain).collect()
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

pub fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Hiragana dan katakana. Titik tengah "・" tidak dihitung karena juga dipakai di teks Mandarin.
fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{30fc}'..='\u{30ff}' | '\u{ff66}'..='\u{ff9f}')
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7a3}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_pinyin(text: &str, expected: &str) {
        assert_eq!(to_pinyin(text).to_lowercase(), expected.to_lowercase());
    }

    fn song(lines: &[&str]) -> Vec<Line> {
        let lines = lines.iter().map(|text| (0, text.to_string())).collect();
        annotate(lines).into_iter().map(|(_, line)| line).collect()
    }

    fn has_pinyin(lines: &[&str]) -> bool {
        song(lines).iter().any(|line| line.pinyin.is_some())
    }

    #[test]
    fn joins_syllables_per_word() {
        assert_pinyin("立清宵 月华洒空阶", "lì qīng xiāo yuèhuá sǎ kōngjiē");
    }

    #[test]
    fn reads_polyphonic_words() {
        assert_pinyin("银行", "yínháng");
        assert_pinyin("音乐", "yīnyuè");
        assert_pinyin("了解", "liǎojiě");
        assert_pinyin("著名", "zhùmíng");
    }

    #[test]
    fn reads_traditional_text() {
        assert_pinyin("為妳翹課", "wèi nǐ qiào kè");
        assert_pinyin("握著妳手", "wò zhe nǐ shǒu");
    }

    #[test]
    fn leaves_latin_text_intact() {
        assert_eq!(to_pinyin("Re So So 我"), "Re So So wǒ");
        assert_eq!(to_pinyin("don't走café"), "don't zǒu café");
        assert_eq!(to_pinyin("我爱你baby 123"), "Wǒàinǐ baby 123");
    }

    #[test]
    fn capitalizes_the_start_of_the_line() {
        assert_eq!(
            to_pinyin("立清宵 月华洒空阶"),
            "Lì qīng xiāo yuèhuá sǎ kōngjiē"
        );
        assert_eq!(to_pinyin("「愛」"), "「Ài」");
    }

    #[test]
    fn annotates_only_lines_with_han_and_keeps_the_original_text() {
        let lines = song(&["為妳翹課", "Oh baby", ""]);
        assert_eq!(lines[0].text, "為妳翹課");
        assert_eq!(lines[0].pinyin.as_deref(), Some("Wèi nǐ qiào kè"));
        assert_eq!(lines[1].pinyin, None);
        assert_eq!(lines[2].pinyin, None);
    }

    #[test]
    fn only_mandarin_songs_get_pinyin() {
        assert!(!has_pinyin(&["夢ならばどれほどよかったでしょう", "未来"]));
        assert!(!has_pinyin(&["사랑해요", "그대를", "愛"]));
        assert!(!has_pinyin(&["Hello from the other side"]));
        assert!(has_pinyin(&["作曲 : 中島みゆき", "離開真的殘酷嗎"]));
    }
}
