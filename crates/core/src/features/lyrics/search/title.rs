//! Tokenizer judul video: memecah judul menjadi nama-nama, dan membuang keterangannya.
//!
//! "[Engsub + Vietsub] Let's meet earlier || Kiếp sau gặp nhau (下辈子早点相遇)" menjadi tiga nama.
//! "Engsub + Vietsub" bukan nama, tetapi menandakan bahwa videonya lagu berbahasa asing.

use crate::features::lyrics::pinyin;
use crate::features::lyrics::search::key;

/// Keterangan video. Satu saja sudah cukup untuk mengenali bagian yang bukan nama lagu.
const LABELS: [&str; 41] = [
    "official",
    "mv",
    "lyric",
    "lyrics",
    "lirik",
    "audio",
    "clip",
    "klip",
    "visualizer",
    "visualiser",
    "karaoke",
    "hd",
    "hq",
    "4k",
    "1080p",
    "remaster",
    "remastered",
    "performance",
    "teaser",
    "trailer",
    "60fps",
    "uhd",
    "vevo",
    "pinyin",
    "hanzi",
    "romaji",
    "romanized",
    "romanization",
    "sub",
    "subs",
    "subtitle",
    "subtitles",
    "subtitled",
    "translation",
    "translate",
    "translated",
    "terjemahan",
    "terjemah",
    "douyin",
    "tiktok",
    "cover",
];
/// Kata yang sering menemani keterangan di atas, tetapi juga bisa menjadi judul lagu.
const FILLERS: [&str; 57] = [
    "music",
    "musik",
    "video",
    "live",
    "version",
    "ver",
    "versi",
    "full",
    "original",
    "new",
    "the",
    "with",
    "and",
    "dan",
    "by",
    "english",
    "resmi",
    "eng",
    "chi",
    "indo",
    "viet",
    "multi",
    "chinese",
    "mandarin",
    "indonesia",
    "indonesian",
    "bahasa",
    "japanese",
    "korean",
    "vietnamese",
    "thai",
    "myanmar",
    "simplified",
    "traditional",
    "easy",
    "detailed",
    "included",
    "song",
    "songs",
    "lagu",
    "terbaru",
    "terpopuler",
    "populer",
    "viral",
    "hot",
    "trending",
    "pop",
    "ost",
    "nhạc",
    "bản",
    "nam",
    "nữ",
    "hợp",
    "xướng",
    "hán",
    "việt",
    "tái",
];
/// Keterangan dalam aksara lain, yang ditulis tanpa spasi. Yang panjang harus lebih dulu.
const NATIVE_LABELS: [&str; 52] = [
    "動態歌詞",
    "动态歌词",
    "動態字幕",
    "动态字幕",
    "中英字幕",
    "中文字幕",
    "歌詞字幕",
    "歌词字幕",
    "歌詞版",
    "歌词版",
    "歌詞",
    "歌词",
    "高音質",
    "高音质",
    "音質",
    "音质",
    "無損",
    "无损",
    "官方版",
    "官方",
    "完整版",
    "正式版",
    "新版",
    "男版",
    "女版",
    "合唱版",
    "現場版",
    "现场版",
    "高清",
    "字幕",
    "公式",
    "中字",
    "拼音",
    "翻譯",
    "翻译",
    "英文",
    "中文",
    "原唱",
    "翻唱",
    "單曲",
    "单曲",
    "抖音",
    "熱歌",
    "热歌",
    "歌ってみた",
    "가사",
    "자막",
    "공식",
    "뮤직비디오",
    "커버",
    "완전체",
    "라이브",
];
/// Keterangan yang hanya ada pada lagu.
const MUSIC: [&str; 14] = [
    "lyric", "lyrics", "lirik", "mv", "karaoke", "pinyin", "cover", "ost", "remix", "song", "lagu",
    "music", "musik", "nhạc",
];
/// Keterangan lagu yang judul aslinya ditulis dalam aksara lain.
const FOREIGN: [&str; 9] = [
    "pinyin",
    "hanzi",
    "romaji",
    "romanized",
    "translation",
    "terjemahan",
    "terjemah",
    "chinese",
    "mandarin",
];
/// Keterangan yang juga sering ditulis di depan judulnya, misalnya "Lirik Lagu Bertaut".
const LEADING: [&str; 6] = ["lirik", "lyric", "lyrics", "karaoke", "mv", "pinyin"];
/// Artis tamu ditulis setelah kata ini.
const GUESTS: [&str; 3] = ["feat", "ft", "featuring"];

/// Cara sebuah nama ditulis di judulnya, dari yang paling mungkin menjadi judul lagu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    /// Di antara 《》, yang hanya dipakai untuk judul.
    Title,
    Plain,
    /// Di dalam kurung biasa, biasanya nama lain. Tagar juga.
    Aside,
    /// Di antara 「」 atau 『』: judul di Jepang, tetapi potongan lirik di Tiongkok.
    Quote,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub text: String,
    pub mark: Mark,
}

/// Judul yang sudah dipecah.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    pub names: Vec<Name>,
    pub guests: Vec<String>,
    /// Ada keterangan yang hanya dipakai untuk lagu.
    pub is_music: bool,
    /// Ada keterangan bahwa liriknya diterjemahkan, jadi nama Latinnya sering hanya terjemahan.
    pub is_foreign: bool,
}

impl Title {
    pub fn new(title: &str) -> Self {
        let all = spaced(title);
        let has = |list: &[&str]| pieces(&all).any(|piece| is(list, piece) || is_subtitle(piece));
        let mut read = Self {
            is_music: has(&MUSIC),
            is_foreign: has(&FOREIGN),
            ..Self::default()
        };
        for (part, mark) in split(title) {
            let (name, guest) = without_guest(&part);
            let text = without_labels(name);
            if !key(&text).is_empty() {
                read.names.push(Name { text, mark });
            }
            read.guests.extend(guest.map(str::to_string));
        }
        read
    }
}

impl Name {
    /// Hanya huruf selain Latin. `None` bila tidak ada.
    pub fn native(&self) -> Option<String> {
        let has = self.text.chars().any(|c| c.is_alphabetic() && !is_latin(c));
        has.then(|| one_script(&self.text, false))
    }
}

/// Bagian-bagian judul, dan cara penulisannya.
fn split(title: &str) -> Vec<(String, Mark)> {
    let title = title.replace("M/V", "MV").replace("m/v", "mv");
    let chars: Vec<char> = title.chars().collect();
    let at = |index: usize| chars.get(index).copied().unwrap_or(' ');
    let before = |index: usize| index.checked_sub(1).map_or(' ', at);
    let is_native = |c: char| c.is_alphanumeric() && !is_latin(c);
    // Apostrof di tengah atau akhir kata bukan tanda kutip, misalnya "Knockin' on Heaven's Door".
    let opens = |index: usize| {
        matches!(at(index), '\'' | '’' | '‘')
            && !before(index).is_alphanumeric()
            && at(index + 1).is_alphanumeric()
    };
    let closes = |index: usize| {
        matches!(at(index), '\'' | '’')
            && !before(index).is_whitespace()
            && !at(index + 1).is_alphanumeric()
    };
    let mut parts = vec![(String::new(), Mark::Plain)];
    let mut open: Vec<Mark> = Vec::new();
    let mut closing_quote = None;
    for index in 0..chars.len() {
        let character = chars[index];
        let is_between = before(index).is_whitespace() || at(index + 1).is_whitespace();
        let mut mark = None;
        let is_separator = match character {
            '(' | '（' | '[' | '［' | '《' | '〈' | '「' | '『' => {
                open.push(bracket(character));
                true
            }
            ')' | '）' | ']' | '］' | '》' | '〉' | '」' | '』' => {
                let own = bracket(character);
                if let Some(last) = open.iter().rposition(|&other| other == own) {
                    open.remove(last);
                }
                true
            }
            '\'' | '’' | '‘' if closing_quote == Some(index) => {
                closing_quote = None;
                true
            }
            '\'' | '’' | '‘' if closing_quote.is_none() && opens(index) => {
                closing_quote = (index + 3..chars.len()).find(|&index| closes(index));
                closing_quote.is_some()
            }
            '\'' | '’' | '‘' => false,
            // Di antara aksara tanpa spasi, tandanya juga ditulis tanpa spasi: "戴羽彤-我们俩".
            '-' | '/' => {
                is_between
                    || [before(index), at(index + 1)]
                        .iter()
                        .any(|&c| c == character || is_native(c))
            }
            '_' | '~' => is_between,
            '#' => {
                mark = Some(Mark::Aside);
                true
            }
            '|' | '"' => true,
            '…' | '·' | '•' | '，' | '、' | '＆' => false,
            // Kurung Tiongkok lainnya, garis panjang, bintang, not balok, dan emoji.
            _ => {
                !character.is_ascii() && !character.is_alphanumeric() && !character.is_whitespace()
            }
        };
        if is_separator {
            let inside = open.iter().min().copied().unwrap_or(Mark::Plain);
            parts.push((String::new(), mark.unwrap_or(inside)));
        } else if let Some((part, _)) = parts.last_mut() {
            part.push(character);
        }
    }
    let trimmed = parts.into_iter().map(|(part, mark)| {
        let words: Vec<_> = part.split_whitespace().collect();
        let text = words.join(" ");
        (text.trim_start_matches(['.', ',', ' ']).to_string(), mark)
    });
    trimmed.filter(|(part, _)| !part.is_empty()).collect()
}

fn bracket(character: char) -> Mark {
    match character {
        '《' | '》' | '〈' | '〉' => Mark::Title,
        '「' | '」' | '『' | '』' => Mark::Quote,
        _ => Mark::Aside,
    }
}

/// Nama sebelum "feat." atau "cover by", dan artis sesudahnya.
pub fn without_guest(part: &str) -> (&str, Option<&str>) {
    let mut start = 0;
    let mut covers = None;
    for word in part.split_inclusive(' ') {
        let end = start + word.len();
        let plain = key(word);
        // "Qing Fei De Yi Ost.Meteor Garden"
        let is_soundtrack = start > 0 && word.to_lowercase().starts_with("ost") && {
            let rest = &word[3..];
            !rest.starts_with(char::is_alphanumeric)
        };
        let found = if GUESTS.contains(&plain.as_str()) || is_soundtrack {
            Some(start)
        } else {
            covers.filter(|_| plain == "by")
        };
        if let Some(name) = found {
            let guest = part[end..].trim();
            let guest = Some(guest).filter(|guest| !guest.is_empty());
            return (part[..name].trim(), guest);
        }
        covers = (plain == "cover").then_some(start);
        start = end;
    }
    (part, None)
}

/// Keterangan dalam aksara lain diganti dengan kata yang dikenal, supaya cukup diperiksa dengan satu
/// cara.
fn spaced(part: &str) -> String {
    NATIVE_LABELS.iter().fold(part.to_string(), |part, label| {
        part.replace(label, " lyrics ")
    })
}

/// Membuang keterangan di akhir, misalnya "Jatuh Suka Official Music Video", dan di awal, misalnya
/// "Lirik Lagu Bertaut". Kosong bila isinya hanya keterangan.
pub fn without_labels(part: &str) -> String {
    let spaced = spaced(part);
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let all = |word: &str, test: &dyn Fn(&str) -> bool| pieces(word).all(test);
    let is_label = |word: &str| all(word, &|piece| is(&LABELS, piece) || is_subtitle(piece));
    let is_known = |word: &str| {
        all(word, &|piece| {
            is(&LABELS, piece) || is_subtitle(piece) || is(&FILLERS, piece) || is_year(piece)
        })
    };
    let count = words.iter().rev().take_while(|word| is_known(word)).count();
    let (mut name, labels) = words.split_at(words.len() - count);
    let mut is_cut = labels.len() > 1 || labels.iter().any(|word| is_label(word));
    if !is_cut {
        name = &words;
    }
    let leads = |word: &str| all(word, &|piece| is(&LEADING, piece) || is_subtitle(piece));
    if name.first().is_some_and(|word| leads(word)) {
        let count = name.iter().take_while(|word| is_known(word)).count();
        name = &name[count..];
        is_cut = true;
    }
    if is_cut {
        name.join(" ")
    } else {
        part.trim().to_string()
    }
}

/// Kata tanpa tanda bacanya, misalnya "Hanzi/Pinyin".
fn pieces(word: &str) -> impl Iterator<Item = &str> {
    word.split(|c: char| !c.is_alphanumeric())
        .filter(|piece| !piece.is_empty())
}

fn is(list: &[&str], piece: &str) -> bool {
    list.contains(&piece.to_lowercase().as_str())
}

/// Bahasa yang ditempel ke "sub", misalnya "Vietsub", "Engsub", dan "SubIndo".
fn is_subtitle(piece: &str) -> bool {
    let piece = piece.to_lowercase();
    let language = piece
        .strip_suffix("sub")
        .or_else(|| piece.strip_suffix("subs"))
        .or_else(|| piece.strip_prefix("sub"));
    language.is_some_and(|language| {
        ["eng", "viet", "indo", "thai", "chi", "multi", "esp", "rom"].contains(&language)
    })
}

fn is_year(piece: &str) -> bool {
    piece.len() == 4
        && (piece.starts_with("19") || piece.starts_with("20"))
        && piece.chars().all(|c| c.is_ascii_digit())
}

/// Hanya huruf Latin dan angkanya, atau hanya aksara lainnya. Sama dengan `name` bila salah satunya
/// tidak ada.
pub fn one_script(name: &str, latin: bool) -> String {
    let kept: String = name
        .chars()
        .map(|c| {
            if is_latin(c) == latin || !c.is_alphanumeric() {
                c
            } else {
                ' '
            }
        })
        .collect();
    if key(&kept).is_empty() {
        return name.to_string();
    }
    let words = kept.split_whitespace().filter(|word| !key(word).is_empty());
    let words = words.collect::<Vec<_>>().join(" ");
    words
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_string()
}

pub fn is_latin(c: char) -> bool {
    c.is_numeric() || c.is_lowercase() || c.is_uppercase()
}

/// Setiap kata diapit spasi. Aksara tanpa spasi, seperti Mandarin, dipisah per huruf.
pub fn words(text: &str) -> String {
    let mut words = String::from(" ");
    for c in pinyin::simplify(text).chars() {
        if c.is_alphanumeric() && is_latin(c) {
            words.extend(c.to_lowercase());
        } else if c.is_alphanumeric() {
            words.extend([' ', c, ' ']);
        } else if !matches!(c, '.' | '\'' | '’') {
            words.push(' ');
        }
    }
    format!(
        " {} ",
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(title: &str) -> Vec<String> {
        let names = Title::new(title).names.into_iter();
        names.map(|name| name.text).collect()
    }

    #[test]
    fn a_title_is_split_into_names_without_its_labels() {
        for (title, expected) in [
            (
                "[Engsub + Vietsub] Let’s meet earlier in the next life || Kiếp sau hãy gặp nhau sớm (下辈子让我们早点相遇)",
                vec![
                    "Let’s meet earlier in the next life",
                    "Kiếp sau hãy gặp nhau sớm",
                    "下辈子让我们早点相遇",
                ],
            ),
            (
                "【Eng sub/Pinyin】戴羽彤-我们俩/wo men liang (Two of us)【動態歌詞】",
                vec!["戴羽彤", "我们俩", "wo men liang", "Two of us"],
            ),
            (
                "《明天，你好》牛奶咖啡 (Cover by T-Kong Music)",
                vec!["明天，你好", "牛奶咖啡"],
            ),
            (
                "如愿--As wished--王菲--Pinyin Lyrics",
                vec!["如愿", "As wished", "王菲"],
            ),
            (
                "下辈子让我们早点相遇 with pinyin lyrics and Myanmar translation",
                vec!["下辈子让我们早点相遇"],
            ),
            (
                "Harlem Yu - Qing Fei De Yi Ost.Meteor Garden (Lirik & Terjemahan)",
                vec!["Harlem Yu", "Qing Fei De Yi"],
            ),
            (
                "Lirik Lagu Bertaut - Nadin Amizah",
                vec!["Bertaut", "Nadin Amizah"],
            ),
        ] {
            assert_eq!(names(title), expected, "{title}");
        }
    }

    #[test]
    fn the_way_a_name_is_written_is_kept() {
        let title = Title::new("小燦 -《下輩子》(男版 Xiao Can)「你正逢嫁人」#nhactrung");
        let marks: Vec<_> = title.names.iter().map(|name| name.mark).collect();
        let quoted = [Mark::Quote, Mark::Aside];
        assert_eq!(marks[..3], [Mark::Plain, Mark::Title, Mark::Aside]);
        assert_eq!(marks[3..], quoted);
    }

    #[test]
    fn labels_tell_what_kind_of_video_it_is() {
        let kind = |title| {
            let title = Title::new(title);
            (title.is_music, title.is_foreign)
        };
        assert_eq!(kind("[Vietsub] Kiếp sau (下辈子)"), (true, true));
        assert_eq!(
            kind("TULUS - Jatuh Suka (Official Music Video)"),
            (true, false)
        );
        assert_eq!(kind("Jalan Kaki di London | Vlog"), (false, false));
    }

    #[test]
    fn titles_that_look_like_labels_or_quotes_are_kept() {
        assert_eq!(
            names("Madonna - Music (Official Video)"),
            ["Madonna", "Music"]
        );
        assert_eq!(
            names("Lana Del Rey - Video Games"),
            ["Lana Del Rey", "Video Games"]
        );
        assert_eq!(
            names("Guns N' Roses - Knockin' On Heaven's Door"),
            ["Guns N' Roses", "Knockin' On Heaven's Door"]
        );
        assert_eq!(
            names("Led Zeppelin - Rock 'n' Roll"),
            ["Led Zeppelin", "Rock 'n' Roll"]
        );
        assert_eq!(
            names("Bruce Springsteen - Cover Me"),
            ["Bruce Springsteen", "Cover Me"]
        );
    }
}
