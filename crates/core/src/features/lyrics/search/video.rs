//! Lagu di dalam judul video, misalnya "Hindia - Secukupnya (Official Music Video)".
//!
//! Browser hanya melaporkan judul video dan nama kanalnya. `title.rs` memecah judul itu menjadi
//! nama-nama yang mungkin nama lagu atau artis. Di sini semuanya dicari, lalu setiap hasil dinilai
//! dengan semua nama itu. Dengan begitu urutan artis dan lagunya tidak perlu ditebak.

use crate::features::lyrics::pinyin;
use crate::features::lyrics::search::title::{
    Mark, Name, Title, is_latin, one_script, without_guest, without_labels, words,
};
use crate::features::lyrics::search::{Candidate, base_title, key, without_artist};
use crate::features::music::Track;

/// Pencarian paling banyak untuk satu video.
const MAX_QUERIES: usize = 6;
/// Judul yang beda sedikit dianggap sama bila kemiripannya paling sedikit segini, dan hanya bila
/// judulnya cukup panjang.
const MIN_LIKENESS: f64 = 0.8;
const MIN_LIKE_LENGTH: usize = 5;
/// Judul yang cukup khas untuk dipercaya tanpa nama artisnya: jumlah huruf di aksara tanpa spasi,
/// atau jumlah kata dan huruf Latin.
const TELLING_NATIVE: usize = 4;
const TELLING_LATIN: (usize, usize) = (4, 16);
/// Huruf pinyin paling sedikit untuk dikenali di tengah teks lain.
const MIN_SPELLED: usize = 8;
/// Kata yang dipakai banyak kanal dan artis, jadi tidak membedakan siapa pun.
const COMMON_NAMES: [&str; 6] = ["channel", "music", "official", "topic", "records", "studio"];
/// Versi yang temponya lain, jadi waktu liriknya tidak cocok kecuali judul videonya menyebutnya.
const OTHER_TAKES: [&str; 13] = [
    "live",
    "remix",
    "dj",
    "instrumental",
    "karaoke",
    "slowed",
    "acoustic",
    "piano",
    "现场",
    "伴奏",
    "加速",
    "慢速",
    "纯音乐",
];

/// Seberapa cocok sebuah lagu dengan videonya. Yang lebih kecil lebih cocok.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fit {
    /// Artisnya tidak disebut di judul maupun nama kanalnya.
    is_unnamed: bool,
    /// Judulnya beda sedikit.
    is_close: bool,
    /// Versi yang tidak disebut di judul videonya.
    is_other_version: bool,
}

impl Fit {
    /// Judul dan artisnya sama persis, jadi pasti lagunya.
    pub fn is_certain(self) -> bool {
        !self.is_unnamed && !self.is_close && !self.is_other_version
    }

    pub fn is_named(self) -> bool {
        !self.is_unnamed
    }
}

#[derive(Debug, PartialEq)]
pub struct Video {
    title: String,
    channel: String,
    read: Title,
}

impl Video {
    /// `None` bila judulnya sudah berupa nama lagu saja. Pemutar musik selalu mengisi albumnya.
    pub fn new(track: &Track) -> Option<Self> {
        if !track.album.is_empty() {
            return None;
        }
        let read = Title::new(&track.name);
        let is_plain = match read.names.as_slice() {
            [] => true,
            [name] => {
                key(&name.text) == key(&track.name) && one_script(&name.text, true) == name.text
            }
            _ => false,
        };
        (!is_plain).then(|| Self {
            title: track.name.clone(),
            channel: track.artist.clone(),
            read,
        })
    }

    /// Dari yang paling mungkin menemukan lagunya. Nama lagu dan artis biasanya ada di dua bagian
    /// pertama. Nama dalam dua aksara dicari satu per satu, karena layanannya hanya mengenal salah
    /// satunya. Judul Latin dari lagu yang diterjemahkan sering tidak ada di layanan mana pun, jadi
    /// nama aslinya dicari lebih dulu.
    pub fn queries(&self) -> Vec<String> {
        let names = &self.read.names;
        let channel = artist_name(&self.channel);
        let main = names.iter().filter(|name| name.mark < Mark::Aside);
        let mut parts: Vec<&str> = main.take(2).map(|name| name.text.as_str()).collect();
        if parts.is_empty() {
            parts.extend(names.iter().take(2).map(|name| name.text.as_str()));
        }
        if parts.len() == 1 {
            parts.push(&channel);
        }
        let natives = self.natives();
        let whole = join(parts.iter().map(|part| part.to_string()));
        let latin = join(parts.iter().map(|part| one_script(part, true)));
        let pair = self.native_pair(&natives, &channel);
        let mut alone: Vec<&(String, Mark)> = natives.iter().collect();
        // Judul lagu biasanya lebih panjang daripada nama artis.
        alone.sort_by_key(|(text, mark)| {
            let length = std::cmp::Reverse(key(text).chars().count());
            (*mark != Mark::Title, *mark == Mark::Quote, length)
        });
        let mut alone = alone.into_iter().map(|(text, _)| text.clone());
        let mut queries = if self.read.is_foreign && !natives.is_empty() {
            let mut queries = vec![pair];
            queries.extend(alone.next());
            queries.push(whole);
            queries.push(latin);
            queries
        } else {
            vec![whole, latin, pair]
        };
        queries.extend(alone);
        if natives.is_empty() {
            queries.extend(names.iter().map(|name| name.text.clone()));
        }
        let mut seen = Vec::new();
        queries.retain(|query| {
            let key = key(query);
            let is_new = !key.is_empty() && !seen.contains(&key);
            seen.push(key);
            is_new
        });
        queries.truncate(MAX_QUERIES);
        queries
    }

    /// Nama dalam aksara selain Latin, tanpa yang berulang.
    fn natives(&self) -> Vec<(String, Mark)> {
        let mut natives: Vec<(String, Mark)> = Vec::new();
        for name in &self.read.names {
            if let Some(text) = name.native()
                && natives.iter().all(|(other, _)| key(other) != key(&text))
            {
                natives.push((text, name.mark));
            }
        }
        natives
    }

    /// Dua nama yang paling mungkin menjadi judul dan artisnya, dengan urutan seperti di judulnya.
    fn native_pair(&self, natives: &[(String, Mark)], channel: &str) -> String {
        let mut order: Vec<usize> = (0..natives.len()).collect();
        order.sort_by_key(|&index| natives[index].1);
        order.truncate(2);
        order.sort_unstable();
        let pair = order.into_iter().map(|index| natives[index].0.clone());
        if natives.len() == 1 && self.read.names.len() == 1 {
            return join(pair.chain([one_script(channel, false)]));
        }
        join(pair)
    }

    /// Judul lagunya harus sama dengan salah satu nama, dan artisnya harus disebut di judul video
    /// atau nama kanalnya. Tanpa artis, judulnya harus khas dan videonya harus jelas sebuah lagu.
    /// Tanpa itu, video biasa bisa mendapat lirik lagu yang judulnya kebetulan sama.
    pub fn fit(&self, candidate: &Candidate) -> Option<Fit> {
        let title = without_artist(&candidate.title, &candidate.artist);
        let base = base_title(title);
        let song = key(base);
        if song.is_empty() {
            return None;
        }
        let version = &title[base.len()..];
        let is_other_version = !key(&self.title).contains(&key(version));
        if is_other_version && is_other_take(version) {
            return None;
        }
        let spelled = spelled(base);
        let names = || self.read.names.iter();
        let is_same = |name: &Name| forms(&name.text).contains(&song);
        let is_close = |name: &Name| {
            name.native()
                .is_some_and(|name| is_like(&key(&name), &song))
        };
        let is_spelled = || {
            let spelled = spelled.as_deref();
            spelled.is_some_and(|spelled| names().any(|name| spells(&name.text, spelled)))
        };
        // Nama lagunya sendiri tidak dihitung, misalnya artis "月亮" di "月亮代表我的心".
        let rest = words(&self.title).replace(&words(base), " ");
        let is_named = || {
            artists(&candidate.artist).iter().any(|artist| {
                key(artist) != song && self.names(artist, &rest)
                    || mentions(&self.channel, artist)
                    || is_handle(&self.channel, artist)
            })
        };
        let same = names().any(is_same);
        let close = !same && names().any(is_close);
        if same || close || is_spelled() {
            if is_named() {
                return Some(Fit {
                    is_unnamed: false,
                    is_close: close,
                    is_other_version,
                });
            }
            // Potongan lirik di dalam kutipan sering sama dengan judul lagu lain.
            // Nama Latin di samping nama aslinya hanya terjemahan, yang bisa menjadi judul lagu lain.
            let is_translation = |name: &Name| {
                self.read.is_foreign
                    && name.native().is_none()
                    && names().any(|name| name.native().is_some())
            };
            let is_alone = names()
                .filter(|name| name.mark != Mark::Quote && !is_translation(name))
                .any(|name| is_same(name) || is_close(name));
            if is_alone && self.read.is_music && is_telling(base) {
                return Some(Fit {
                    is_unnamed: true,
                    is_close: close,
                    is_other_version,
                });
            }
        }
        None
    }

    /// Apakah artis itu disebut di `rest`, yaitu sisa judul videonya, atau ditulis dengan pinyin.
    fn names(&self, artist: &str, rest: &str) -> bool {
        let is_spelled = |spelled: String| {
            let mut names = self.read.names.iter().map(|name| name.text.as_str());
            names.any(|name| spells(name, &spelled))
                || self.read.guests.iter().any(|guest| spells(guest, &spelled))
        };
        rest.contains(&words(artist)) || spelled(artist).is_some_and(is_spelled)
    }
}

/// Nama artis di nama kanalnya, misalnya "牛奶咖啡 - Topic".
pub fn artist_name(channel: &str) -> String {
    let channel = channel.trim();
    without_labels(channel.strip_suffix("- Topic").unwrap_or(channel))
}

fn join(parts: impl Iterator<Item = String>) -> String {
    parts.collect::<Vec<_>>().join(" ").trim().to_string()
}

/// Semua cara membaca sebuah nama, dalam bentuk `key`.
fn forms(name: &str) -> Vec<String> {
    let native = one_script(name, false);
    let mut forms = vec![key(name), key(&one_script(name, true)), key(&native)];
    // Judul Mandarin sering hanya dipisah spasi dari artisnya, misalnya "晴天 周杰倫".
    let words = native.split_whitespace().filter(|word| !word.is_ascii());
    forms.extend(words.map(key));
    // "Someone Like You by Adele"
    forms.extend(name.rsplit_once(" by ").map(|(song, _)| key(song)));
    forms
}

fn is_other_take(version: &str) -> bool {
    let words = words(version);
    let mut latin = words.split_whitespace();
    latin.any(|word| OTHER_TAKES.contains(&word) || word.starts_with("dj"))
        || OTHER_TAKES
            .iter()
            .any(|take| !take.is_ascii() && key(version).contains(take))
}

/// Judul yang jarang dipakai dua lagu.
fn is_telling(title: &str) -> bool {
    let (latin, native): (Vec<char>, Vec<char>) = key(title).chars().partition(|&c| is_latin(c));
    let (words, letters) = TELLING_LATIN;
    native.len() >= TELLING_NATIVE
        || native.is_empty() && latin.len() >= letters && title.split_whitespace().count() >= words
}

/// Dua judul yang hanya beda beberapa huruf, misalnya "下辈子让我们早点相遇" dan "下辈子早点相遇".
fn is_like(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().min(b.len()) < MIN_LIKE_LENGTH || b.iter().any(|&c| is_latin(c)) {
        return false;
    }
    // Panjang deretan huruf yang sama, dengan urutan yang sama.
    let mut row = vec![0; b.len() + 1];
    for &left in &a {
        let mut corner = 0;
        for (index, &right) in b.iter().enumerate() {
            let above = row[index + 1];
            row[index + 1] = if left == right {
                corner + 1
            } else {
                above.max(row[index])
            };
            corner = above;
        }
    }
    let same = row[b.len()] as f64;
    2.0 * same / (a.len() + b.len()) as f64 >= MIN_LIKENESS
}

/// Pinyin tanpa nada dan spasi. `None` bila tidak ada aksara Hannya.
fn spelled(name: &str) -> Option<String> {
    let has_han = name.contains(pinyin::is_han);
    has_han.then(|| pinyin::plain(name))
}

/// Apakah `name` adalah pinyin itu, atau memuatnya sebagai kata-kata utuh yang berurutan.
fn spells(name: &str, spelled: &str) -> bool {
    let name = pinyin::without_tones(&one_script(name, true));
    if key(&name) == spelled {
        return true;
    }
    let words: Vec<String> = name.split_whitespace().map(key).collect();
    spelled.len() >= MIN_SPELLED
        && (0..words.len()).any(|start| {
            let mut rest = spelled;
            words[start..].iter().any(|word| {
                match rest
                    .strip_prefix(word.as_str())
                    .filter(|_| !word.is_empty())
                {
                    Some(left) => rest = left,
                    None => rest = "-",
                }
                rest.is_empty()
            })
        })
}

/// Nama-nama di kolom artis, misalnya "冯沁苑(买辣椒也用券)" atau "Jay Chou 周杰伦, 袁咏琳".
fn artists(field: &str) -> Vec<String> {
    let names = field.split([',', '、', '/', '&', ';', '(', ')', '（', '）']);
    let names = names.flat_map(|name| {
        let (name, guest) = without_guest(name.trim());
        [Some(name), guest].into_iter().flatten()
    });
    let forms = names.flat_map(|name| [one_script(name, true), one_script(name, false)]);
    let is_telling = |name: &String| {
        let key = key(name);
        key.chars().count() > 1 && !COMMON_NAMES.contains(&key.as_str())
    };
    forms.filter(is_telling).collect()
}

/// Apakah `name` ada di dalam `text` sebagai kata utuh, jadi "En" tidak ditemukan di "Queen".
fn mentions(text: &str, name: &str) -> bool {
    words(text).contains(&words(name))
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
        fit(video, title, artist).is_some()
    }

    fn fit(video: &Video, title: &str, artist: &str) -> Option<Fit> {
        video.fit(&Candidate {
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
            assert_eq!(video(title, channel).queries()[0], query);
        }
    }

    #[test]
    fn names_in_two_scripts_are_searched_separately() {
        let video = video(
            "周杰倫 Jay Chou【晴天 Sunny Day】-Official Music Video",
            "周杰倫 Jay Chou",
        );
        assert_eq!(
            video.queries()[..3],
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

    /// Nama aslinya dicari lebih dulu, bukan terjemahannya.
    #[test]
    fn translated_titles_are_searched_by_their_own_name() {
        for (title, query) in [
            (
                "[Engsub + Vietsub] Let’s meet earlier in the next life || Kiếp sau hãy gặp nhau sớm (下辈子让我们早点相遇)",
                "下辈子让我们早点相遇",
            ),
            (
                "[Vietsub + Pinyin] Kiếp Sau Hãy Gặp Nhau Sớm Hơn (Bản Nam) - Tiểu Xán | 下辈子早点相遇 - 小灿",
                "下辈子早点相遇 小灿",
            ),
            (
                "[Vietsub+Pinyin] Xin chào ngày mai 《明天你好》/ Milk@Coffee (牛奶咖啡)",
                "明天你好 牛奶咖啡",
            ),
        ] {
            assert_eq!(video(title, "Mandarin Base").queries()[0], query);
        }
    }

    #[test]
    fn a_telling_title_is_enough_when_no_artist_is_named() {
        let video = video(
            "[Engsub + Vietsub] Let’s meet earlier in the next life || Kiếp sau hãy gặp nhau sớm (下辈子让我们早点相遇)",
            "Mandarin Base",
        );
        let like = fit(&video, "下辈子早点相遇 (男版)", "小灿").expect("beda tiga huruf");
        assert!(!like.is_named() && !like.is_certain());
        let same = fit(&video, "下辈子让我们早点相遇", "吴加疆").unwrap();
        assert!(same < like, "judul yang sama lebih cocok");
        assert!(!is_found(&video, "下辈子", "小灿"), "judul sebagian");
        assert!(
            !is_found(&video, "下辈子早点相遇 (DJ版)", "小灿"),
            "temponya lain"
        );
        let short = self::video("后来 (Hou Lai) - Lirik Terjemahan", "Kanal");
        assert!(!is_found(&short, "后来", "刘若英"), "judul yang umum");
        assert!(is_found(
            &self::video("后来 - 刘若英 | Lirik", "Kanal"),
            "后来",
            "刘若英"
        ));
    }

    #[test]
    fn an_artist_is_not_part_of_the_song_or_a_common_name() {
        let moon = video("月亮代表我的心 The Moon - Pinyin", "Learn Chinese Channel");
        let fit = |artist| fit(&moon, "月亮代表我的心", artist).unwrap();
        assert!(!fit("月亮").is_named() && !fit("小柔Channel").is_named());
        assert!(
            self::fit(
                &video("月亮代表我的心 - 月亮", ""),
                "月亮代表我的心",
                "月亮"
            )
            .unwrap()
            .is_named()
        );
    }

    #[test]
    fn a_translation_is_not_the_song() {
        let video = video("[Vietsub] Nên Viết Thế Nào Về Tôi (该怎么写我)", "Kanal");
        assert!(!is_found(&video, "Nên Viết Thế Nào Về Tôi", "Minh Shay"));
        assert!(is_found(&video, "该怎么写我", "沈才华"));
    }

    #[test]
    fn names_may_be_written_in_pinyin() {
        let video = video(
            "Wo Men Bu Yi Yang - Da Zhuang (Lirik Lagu Terjemahan)",
            "Kanal",
        );
        assert!(is_found(&video, "我们不一样", "大壮"));
        assert!(!is_found(&video, "我们不一样", "小壮"));
        let toned = self::video("Ruò Yuè Liàng Méi Lái - 王宇宙 [Pinyin Lyric]", "Kanal");
        assert!(is_found(&toned, "若月亮没来", "王宇宙"));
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
