//! Lagu di dalam judul video, misalnya "Hindia - Secukupnya (Official Music Video)".
//!
//! Browser hanya melaporkan judul video dan nama kanalnya. Judul itu dipecah menjadi bagian-bagian
//! yang mungkin nama lagu atau artis, lalu hasil pencarian dicocokkan dengan semuanya. Dengan begitu
//! urutan artis dan lagunya tidak perlu ditebak.

use crate::features::lyrics::pinyin;
use crate::features::lyrics::search::{Candidate, base_title, key, without_artist};
use crate::features::music::Track;

/// Keterangan video. Satu saja sudah cukup untuk mengenali bagian yang bukan nama lagu.
const LABELS: [&str; 23] = [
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
];
/// Kata yang sering menemani keterangan di atas, tetapi juga bisa menjadi judul lagu.
const FILLERS: [&str; 16] = [
    "music", "musik", "video", "live", "version", "ver", "versi", "full", "original", "new", "the",
    "with", "and", "english", "sub", "resmi",
];
/// Keterangan dalam bahasa Mandarin dan Jepang, yang ditulis tanpa spasi.
const HAN_LABELS: [&str; 17] = [
    "動態歌詞",
    "动态歌词",
    "歌詞版",
    "歌词版",
    "歌詞",
    "歌词",
    "高音質",
    "高音质",
    "無損",
    "无损",
    "官方版",
    "官方",
    "完整版",
    "高清",
    "字幕",
    "公式",
    "中字",
];
/// Artis tamu ditulis setelah kata ini.
const GUESTS: [&str; 3] = ["feat", "ft", "featuring"];

#[derive(Debug, PartialEq)]
pub struct Video {
    title: String,
    channel: String,
    /// Bagian utama judulnya, dari depan.
    names: Vec<String>,
    /// Isi kurung biasa, biasanya nama lain atau keterangan.
    asides: Vec<String>,
}

impl Video {
    /// `None` bila judulnya sudah berupa nama lagu saja. Pemutar musik selalu mengisi albumnya.
    pub fn new(track: &Track) -> Option<Self> {
        if !track.album.is_empty() {
            return None;
        }
        let (mut names, mut asides) = (Vec::new(), Vec::new());
        for (part, is_aside) in split(&track.name) {
            let (name, guest) = without_guest(&part);
            let name = without_labels(name);
            let list = if is_aside { &mut asides } else { &mut names };
            list.extend([name].into_iter().filter(|name| !key(name).is_empty()));
            asides.extend(guest.map(str::to_string));
        }
        let is_plain = names.len() == 1 && key(&names[0]) == key(&track.name);
        (!names.is_empty() && !is_plain).then(|| Self {
            title: track.name.clone(),
            channel: track.artist.clone(),
            names,
            asides,
        })
    }

    /// Nama lagu dan artis biasanya ada di dua bagian pertama. Bagian yang ditulis dalam dua aksara
    /// dicari satu per satu, karena layanannya hanya mengenal salah satunya.
    pub fn queries(&self) -> Vec<String> {
        let channel = without_labels(&self.channel);
        let mut parts: Vec<&str> = self.names.iter().take(2).map(String::as_str).collect();
        if parts.len() == 1 {
            parts.push(&channel);
        }
        let join = |form: fn(&str) -> String| {
            let forms: Vec<_> = parts.iter().map(|part| form(part)).collect();
            forms.join(" ").trim().to_string()
        };
        let mut queries = vec![
            join(str::to_string),
            join(|part| one_script(part, true)),
            join(|part| one_script(part, false)),
        ];
        let mut seen = Vec::new();
        queries.retain(|query| {
            let key = key(query);
            let is_new = !key.is_empty() && !seen.contains(&key);
            seen.push(key);
            is_new
        });
        queries
    }

    /// Judul lagunya harus sama dengan salah satu bagian, dan artisnya harus disebut di judul video
    /// atau nama kanalnya. Tanpa itu, video biasa bisa mendapat lirik lagu yang judulnya kebetulan
    /// sama.
    pub fn contains(&self, candidate: &Candidate) -> bool {
        let title = without_artist(&candidate.title, &candidate.artist);
        let base = base_title(title);
        let version = key(&title[base.len()..]);
        let song = key(base);
        let is_song = |name: &String| {
            let other = one_script(name, false);
            // Judul Mandarin sering hanya dipisah spasi dari artisnya, misalnya "晴天 周杰倫".
            let mut words = other.split_whitespace().filter(|word| !word.is_ascii());
            [name, &one_script(name, true), &other]
                .iter()
                .any(|form| key(form) == song)
                || words.any(|word| key(word) == song)
        };
        !song.is_empty()
            && self.names.iter().chain(&self.asides).any(is_song)
            && key(&self.title).contains(&version)
            && artists(&candidate.artist).iter().any(|artist| {
                let is_named = key(artist) != song && mentions(&self.title, artist);
                is_named || mentions(&self.channel, artist) || is_handle(&self.channel, artist)
            })
    }
}

/// Bagian-bagian judul, dan apakah letaknya di dalam kurung biasa.
fn split(title: &str) -> Vec<(String, bool)> {
    let title = title.replace("M/V", "MV").replace("m/v", "mv");
    let chars: Vec<char> = title.chars().collect();
    let at = |index: usize| chars.get(index).copied().unwrap_or(' ');
    let before = |index: usize| index.checked_sub(1).map_or(' ', at);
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
    let mut parts = vec![(String::new(), false)];
    let mut depth = 0_usize;
    let mut closing_quote = None;
    for index in 0..chars.len() {
        let character = chars[index];
        let is_between = before(index).is_whitespace() || at(index + 1).is_whitespace();
        let is_separator = match character {
            '(' | '（' | '[' | '［' => {
                depth += 1;
                true
            }
            ')' | '）' | ']' | '］' => {
                depth = depth.saturating_sub(1);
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
            '-' | '/' | '_' | '~' => is_between,
            '|' | '#' | '"' => true,
            '…' | '·' | '•' => false,
            // Kurung Tiongkok, garis panjang, bintang, not balok, dan emoji.
            _ => {
                !character.is_ascii() && !character.is_alphanumeric() && !character.is_whitespace()
            }
        };
        if is_separator {
            parts.push((String::new(), depth > 0));
        } else if let Some((part, _)) = parts.last_mut() {
            part.push(character);
        }
    }
    let trimmed = parts.into_iter().map(|(part, is_aside)| {
        let words: Vec<_> = part.split_whitespace().collect();
        (words.join(" "), is_aside)
    });
    trimmed.filter(|(part, _)| !part.is_empty()).collect()
}

/// Nama sebelum "feat.", dan artis tamu sesudahnya.
fn without_guest(part: &str) -> (&str, Option<&str>) {
    let mut start = 0;
    for word in part.split_inclusive(' ') {
        if GUESTS.contains(&key(word).as_str()) {
            let guest = part[start + word.len()..].trim();
            return (
                part[..start].trim(),
                Some(guest).filter(|guest| !guest.is_empty()),
            );
        }
        start += word.len();
    }
    (part, None)
}

/// Membuang keterangan di akhir, misalnya "Jatuh Suka Official Music Video". Kosong bila isinya
/// hanya keterangan.
fn without_labels(part: &str) -> String {
    // Keterangan Mandarin diganti dengan kata yang dikenal, supaya cukup diperiksa dengan satu cara.
    let spaced = HAN_LABELS.iter().fold(part.to_string(), |part, label| {
        part.replace(label, " lyrics ")
    });
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let is = |list: &[&str], word: &str| {
        let mut pieces = word
            .split(|c: char| !c.is_alphanumeric())
            .filter(|piece| !piece.is_empty());
        pieces.all(|piece| list.contains(&piece.to_lowercase().as_str()))
    };
    let known = |word: &&&str| is(&LABELS, word) || is(&FILLERS, word);
    let count = words.iter().rev().take_while(known).count();
    let (name, labels) = words.split_at(words.len() - count);
    if labels.len() > 1 || labels.iter().any(|word| is(&LABELS, word)) {
        return name.join(" ");
    }
    part.trim().to_string()
}

/// Hanya huruf Latin dan angkanya, atau hanya aksara lainnya. Sama dengan `name` bila salah satunya
/// tidak ada.
fn one_script(name: &str, latin: bool) -> String {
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

fn is_latin(c: char) -> bool {
    c.is_numeric() || c.is_lowercase() || c.is_uppercase()
}

/// Nama-nama di kolom artis, misalnya "冯沁苑(买辣椒也用券)" atau "Jay Chou 周杰伦, 袁咏琳".
fn artists(field: &str) -> Vec<String> {
    let names = field.split([',', '、', '/', '&', ';', '(', ')', '（', '）']);
    let names = names.flat_map(|name| {
        let (name, guest) = without_guest(name.trim());
        [Some(name), guest].into_iter().flatten()
    });
    let forms = names.flat_map(|name| [one_script(name, true), one_script(name, false)]);
    forms.filter(|name| key(name).chars().count() > 1).collect()
}

/// Apakah `name` ada di dalam `text` sebagai kata utuh, jadi "En" tidak ditemukan di "Queen".
fn mentions(text: &str, name: &str) -> bool {
    words(text).contains(&words(name))
}

/// Setiap kata diapit spasi. Aksara tanpa spasi, seperti Mandarin, dipisah per huruf.
fn words(text: &str) -> String {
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

/// Kanal sering menulis nama artisnya tanpa spasi, misalnya "TheWeekndVEVO".
fn is_handle(channel: &str, artist: &str) -> bool {
    let artist = key(artist);
    artist.chars().count() > 3 && key(channel).contains(&artist)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::lyrics::search::{Body, Service};

    fn track(title: &str, channel: &str) -> Track {
        Track {
            id: String::new(),
            name: title.into(),
            artist: channel.into(),
            album: String::new(),
            duration_ms: 200_000,
            artwork_url: String::new(),
        }
    }

    fn video(title: &str, channel: &str) -> Video {
        Video::new(&track(title, channel)).expect(title)
    }

    fn is_found(video: &Video, title: &str, artist: &str) -> bool {
        video.contains(&Candidate {
            service: Service::NetEase,
            title: title.into(),
            artist: artist.into(),
            duration_ms: 200_000,
            body: Body::Id("1".into()),
        })
    }

    /// Judul dan kanal dari YouTube, lalu pencariannya.
    #[test]
    fn real_titles_become_short_queries() {
        let titles = [
            (
                "TULUS - Jatuh Suka (Official Music Video)",
                "Tulus",
                "TULUS Jatuh Suka",
            ),
            (
                "ARMADA - Harusnya Aku (Music Video)",
                "MV Crash",
                "ARMADA Harusnya Aku",
            ),
            (
                "Kahitna Feat. Monita Tahalea - Titik Nadir (Official Music Video)",
                "Musica Studios",
                "Kahitna Titik Nadir",
            ),
            (
                "Fifth Harmony - Work from Home (Official Video) ft. Ty Dolla $ign",
                "Fifth Harmony",
                "Fifth Harmony Work from Home",
            ),
            (
                "ILLIT (아일릿) ‘It’s Me’ Official MV",
                "HYBE LABELS",
                "ILLIT It’s Me",
            ),
            (
                "BABYMONSTER - 'DESERVE' M/V",
                "BABYMONSTER",
                "BABYMONSTER DESERVE",
            ),
            ("【imase】NIGHT DANCER（MV）", "imase", "imase NIGHT DANCER"),
            (
                "小阿七《从前说》【高音质 动态歌词Lyrics】",
                "音樂品味頻道",
                "小阿七 从前说",
            ),
            (
                "司南 - 冬眠『你听啊 秋末的落叶』【動態歌詞/Lyrics Video】",
                "WCY Music Studio",
                "司南 冬眠",
            ),
            (
                "Secukupnya (Official Lyric Video)",
                "Hindia",
                "Secukupnya Hindia",
            ),
        ];
        for (title, channel, query) in titles {
            assert_eq!(video(title, channel).queries(), [query]);
        }
    }

    #[test]
    fn names_in_two_scripts_are_searched_separately() {
        let video = video(
            "周杰倫 Jay Chou【晴天 Sunny Day】-Official Music Video",
            "周杰倫 Jay Chou",
        );
        assert_eq!(
            video.queries(),
            [
                "周杰倫 Jay Chou 晴天 Sunny Day",
                "Jay Chou Sunny Day",
                "周杰倫 晴天"
            ]
        );
        assert!(is_found(&video, "晴天", "周杰伦"));
        assert!(is_found(&video, "Sunny Day", "Jay Chou"));
        assert!(!is_found(&video, "晴天", "刘瑞琦"));
    }

    #[test]
    fn the_song_may_come_before_the_artist() {
        let video = video(
            "SALAH APA - Dara Ayu | Goyang Awe Awe (Official Music Video)",
            "BAJOL",
        );
        assert!(is_found(&video, "Salah Apa", "Dara Ayu"));
        let video = self::video("晴天 周杰倫 動態歌詞", "Music");
        assert!(is_found(&video, "晴天", "周杰伦"));
    }

    #[test]
    fn the_artist_may_only_be_named_by_the_channel() {
        let video = video("Blinding Lights (Official Audio)", "TheWeekndVEVO");
        assert!(is_found(&video, "Blinding Lights", "The Weeknd"));
        assert!(!is_found(&video, "Blinding Lights", "Teddy Swims"));
    }

    #[test]
    fn a_song_needs_its_whole_title_and_an_artist() {
        let video = video("TULUS - Jatuh Suka (Official Music Video)", "Tulus");
        assert!(is_found(&video, "Jatuh Suka", "Tulus"));
        assert!(
            !is_found(&video, "Tulus", "The Chapters"),
            "nama artisnya saja"
        );
        assert!(!is_found(&video, "Jatuh", "Tulus"), "judul sebagian");
        assert!(
            !is_found(&video, "Jatuh Suka (Live)", "Tulus"),
            "versi lain"
        );
        let queen = self::video("Queen - Radio Ga Ga (Official Video)", "Queen Official");
        assert!(
            !is_found(&queen, "Radio Ga Ga", "En"),
            "nama di tengah kata"
        );
    }

    #[test]
    fn every_guest_is_an_artist() {
        let video = video(
            "Megan Thee Stallion - Mamushi (feat. Yuki Chiba) [Official Video]",
            "88",
        );
        assert!(is_found(
            &video,
            "Mamushi (feat. Yuki Chiba)",
            "Megan Thee Stallion"
        ));
        assert!(is_found(&video, "Mamushi", "Yuki Chiba、Megan"));
    }

    #[test]
    fn titles_that_look_like_labels_or_quotes_are_kept() {
        let names = |title| video(title, "").names;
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
    }

    #[test]
    fn music_players_and_plain_titles_are_not_videos() {
        let mut song = track("Lemon - Remastered", "米津玄師");
        song.album = "STRAY SHEEP".into();
        assert_eq!(Video::new(&song), None);
        assert_eq!(Video::new(&track("Secukupnya", "Hindia")), None);
        assert_eq!(Video::new(&track("(Official Video)", "Hindia")), None);
    }

    #[test]
    fn other_videos_get_no_lyrics() {
        let video = video("Jalan Kaki di London | Vlog #3", "Edward Halim");
        assert!(!is_found(&video, "Vlog", "Zivilia"));
        assert!(!is_found(&video, "Jalan Kaki di London", "Nama Lain"));
    }
}
