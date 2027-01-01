//! Pencarian lirik di semua layanan, dan pemilihan hasil yang cocok dengan lagunya.

pub mod kugou;
pub mod lrclib;
pub mod netease;
pub mod qq_music;
mod video;

use std::fmt;
use std::thread;
use std::time::Duration;

use crate::features::lyrics::lrc;
use crate::features::lyrics::pinyin;
use crate::features::lyrics::search::video::Video;
use crate::features::music::Track;

/// Lirik dengan selisih lebih jauh dari ini biasanya untuk versi lain, jadi waktunya tidak cocok.
const MAX_DURATION_DIFF_MS: i64 = 3_000;
/// Hasil yang dicoba sebelum menyerah.
const MAX_DOWNLOADS: usize = 6;
/// "Musik murni": pengganti lirik untuk lagu instrumental di layanan Tiongkok.
const INSTRUMENTAL: &str = "纯音乐";

/// Urutannya dari yang paling diutamakan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Service {
    Lrclib,
    NetEase,
    QqMusic,
    Kugou,
}

impl Service {
    pub const ALL: [Self; 4] = [Self::Lrclib, Self::NetEase, Self::QqMusic, Self::Kugou];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lrclib => "LRCLIB",
            Self::NetEase => "NetEase",
            Self::QqMusic => "QQ Music",
            Self::Kugou => "Kugou",
        }
    }

    pub fn search(self, query: &str) -> Result<Vec<Candidate>, ureq::Error> {
        let agent = agent();
        match self {
            Self::Lrclib => lrclib::search(&agent, query),
            Self::NetEase => netease::search(&agent, query),
            Self::QqMusic => qq_music::search(&agent, query),
            Self::Kugou => kugou::search(&agent, query),
        }
    }
}

impl fmt::Display for Service {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Satu hasil pencarian.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub service: Service,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Sudah ikut di hasil pencarian.
    Text(String),
    /// Diambil dengan ID ini.
    Id(String),
}

impl Candidate {
    /// `Ok(None)` bila layanannya punya lagunya tetapi tidak punya liriknya.
    pub fn download(&self) -> Result<Option<String>, ureq::Error> {
        let agent = agent();
        let text = match (&self.body, self.service) {
            (Body::Text(text), _) => Some(text.clone()),
            (Body::Id(id), Service::NetEase) => netease::lyric(&agent, id)?,
            (Body::Id(id), Service::QqMusic) => qq_music::lyric(&agent, id)?,
            (Body::Id(id), Service::Kugou) => kugou::lyric(&agent, id)?,
            (Body::Id(_), Service::Lrclib) => None,
        };
        Ok(text.filter(|text| !text.trim().is_empty() && !text.contains(INSTRUMENTAL)))
    }

    /// Ada liriknya, tetapi tanpa waktu.
    pub fn is_unsynced(&self) -> bool {
        matches!(&self.body, Body::Text(text) if lrc::parse(text).is_empty())
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("Mozilla/5.0")
        .build()
        .into()
}

/// LRC yang paling cocok untuk `track`. `Ok(None)` berarti tidak ada di layanan mana pun.
pub fn best(track: &Track) -> Result<Option<String>, ureq::Error> {
    match lrclib::exact(&agent(), track) {
        Ok(lrclib::Exact::Found(lrc)) => {
            return Ok(Some(lrc::tagged(Some(Service::Lrclib), &lrc)));
        }
        Ok(lrclib::Exact::Instrumental) => return Ok(None),
        Ok(lrclib::Exact::Missing) => {}
        // Layanan lain mungkin masih bisa dihubungi.
        Err(error) => eprintln!("LRCLIB gagal: {error}"),
    }

    let video = Video::new(track);
    let queries = queries(track, video.as_ref());
    let results: Vec<_> = thread::scope(|scope| {
        let searches = Service::ALL.into_iter().flat_map(|service| {
            let queries = queries.iter();
            queries.map(move |query| (service, scope.spawn(move || service.search(query))))
        });
        // Semuanya harus sudah berjalan sebelum yang pertama ditunggu.
        let searches: Vec<_> = searches.collect();
        let finish = |(service, search): (_, thread::ScopedJoinHandle<_>)| {
            (service, search.join().expect("pencarian tidak panik"))
        };
        searches.into_iter().map(finish).collect()
    });
    let mut found = Vec::new();
    let mut failure = None;
    for (service, result) in results {
        match result {
            Ok(candidates) => found.extend(candidates),
            Err(error) => {
                eprintln!("{service} gagal: {error}");
                // Hanya LRCLIB yang resmi, jadi hanya kegagalannya yang layak dicoba lagi.
                if service == Service::Lrclib {
                    failure = Some(error);
                }
            }
        }
    }
    let matching = matches(found, track, video.as_ref());
    for candidate in matching.iter().take(MAX_DOWNLOADS) {
        match candidate.download() {
            Ok(Some(lrc)) if !lrc::parse(&lrc).is_empty() => {
                return Ok(Some(lrc::tagged(Some(candidate.service), &lrc)));
            }
            Ok(_) => {}
            Err(error) => eprintln!("{} gagal: {error}", candidate.service),
        }
    }
    failure.map_or(Ok(None), Err)
}

/// Judul dan artis cukup untuk hampir semua lagu. Keterangan versi malah menyulitkan pencarian.
pub fn query(track: &Track) -> String {
    queries(track, Video::new(track).as_ref()).swap_remove(0)
}

/// Paling sedikit satu, dari yang paling utama.
fn queries(track: &Track, video: Option<&Video>) -> Vec<String> {
    let title = base_title(&track.name).trim();
    let usual = || vec![format!("{title} {}", track.artist).trim().to_string()];
    video.map_or_else(usual, Video::queries)
}

/// Lagu yang judul dan durasinya sama, dengan artis yang sama lebih dulu. Hasil pencarian juga
/// berisi lagu lain dan versi live yang durasinya kebetulan mirip, jadi keterangan versi seperti
/// "(Live)" harus ada juga di judul lagunya. Untuk video, artisnya juga harus sama.
fn matches(mut candidates: Vec<Candidate>, track: &Track, video: Option<&Video>) -> Vec<Candidate> {
    candidates.retain(|candidate| {
        is_song(candidate, track, video)
            && distance(candidate, track) <= MAX_DURATION_DIFF_MS
            && !candidate.is_unsynced()
    });
    candidates.sort_by_key(|candidate| {
        let distance = distance(candidate, track);
        (
            !has_same_artist(candidate, track),
            candidate.service,
            distance,
        )
    });
    candidates
}

/// Untuk dipilih pengguna: semua hasil, dari yang paling mirip.
pub fn rank(candidates: &mut [Candidate], track: &Track) {
    let video = Video::new(track);
    candidates.sort_by_cached_key(|candidate| {
        (
            !is_song(candidate, track, video.as_ref()),
            !has_same_artist(candidate, track),
            candidate.is_unsynced(),
            distance(candidate, track),
            candidate.service,
        )
    });
}

fn distance(candidate: &Candidate, track: &Track) -> i64 {
    (candidate.duration_ms - track.duration_ms).abs()
}

fn is_song(candidate: &Candidate, track: &Track, video: Option<&Video>) -> bool {
    match video {
        Some(video) => video.contains(candidate),
        None => has_same_title(candidate, track),
    }
}

fn has_same_title(candidate: &Candidate, track: &Track) -> bool {
    let title = without_artist(&candidate.title, &candidate.artist);
    let base = base_title(title);
    let version = key(&title[base.len()..]);
    key(base) == key(base_title(&track.name)) && key(&track.name).contains(&version)
}

fn has_same_artist(candidate: &Candidate, track: &Track) -> bool {
    let (name, artist) = (key(&candidate.artist), key(&track.artist));
    !name.is_empty() && !artist.is_empty() && (name.contains(&artist) || artist.contains(&name))
}

/// Judul di LRCLIB kadang diawali atau diakhiri nama artisnya, misalnya "Hindia - Secukupnya".
fn without_artist<'a>(title: &'a str, artist: &str) -> &'a str {
    let artist = key(artist);
    match title.split_once(" - ") {
        Some((name, rest)) if key(name) == artist => rest,
        Some((rest, name)) if key(name) == artist => rest,
        _ => title,
    }
}

/// Judul tanpa keterangan versi di dalam kurung atau setelah " - ".
fn base_title(title: &str) -> &str {
    let bracket = title.find(['(', '（', '[', '【', '《']);
    let end = bracket.into_iter().chain(title.find(" - ")).min();
    match end {
        Some(end) if !title[..end].trim().is_empty() => &title[..end],
        _ => title,
    }
}

/// Bentuk untuk membandingkan judul: aksara Sederhana, huruf kecil, tanpa spasi dan tanda baca.
fn key(title: &str) -> String {
    pinyin::simplify(title)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str, artist: &str, duration_ms: i64) -> Track {
        Track {
            id: "spotify:track:abc123".into(),
            name: name.into(),
            artist: artist.into(),
            album: String::new(),
            duration_ms,
            artwork_url: String::new(),
        }
    }

    fn candidate(id: u64, title: &str, artist: &str, duration_ms: i64) -> Candidate {
        Candidate {
            service: Service::NetEase,
            title: title.into(),
            artist: artist.into(),
            duration_ms,
            body: Body::Id(id.to_string()),
        }
    }

    fn matching_ids(songs: &[(u64, &str, &str, i64)], track: &Track) -> Vec<u64> {
        let songs = songs
            .iter()
            .map(|&(id, name, artist, duration)| candidate(id, name, artist, duration));
        ids(&matches(songs.collect(), track, None))
    }

    fn ids(candidates: &[Candidate]) -> Vec<u64> {
        let id = |candidate: &Candidate| match &candidate.body {
            Body::Id(id) => id.parse().unwrap(),
            Body::Text(_) => 0,
        };
        candidates.iter().map(id).collect()
    }

    #[test]
    fn needs_the_same_title_and_duration() {
        let songs = [
            (1, "晴天", "周杰伦", 272_000),
            (2, "晴天", "周杰伦", 269_100),
            (3, "阴天", "周杰伦", 269_000),
            (4, "晴天", "周杰伦", 273_000),
            (5, "晴天 (Live)", "周杰伦", 269_000),
            (6, "晴天 (原唱 周杰伦)", "A", 269_000),
        ];
        let studio = track("晴天", "周杰伦", 269_000);
        assert_eq!(matching_ids(&songs, &studio), [2, 1]);
        let live = track("晴天 - Live", "周杰伦", 269_000);
        assert_eq!(matching_ids(&songs, &live), [5, 2, 1]);
    }

    #[test]
    fn prefers_the_same_artist_over_a_closer_duration() {
        let songs = [
            (1, "起风了", "沙鸥", 325_200),
            (2, "起风了", "冯沁苑(买辣椒也用券)", 325_900),
        ];
        let matching = |artist| matching_ids(&songs, &track("起风了", artist, 325_200));
        assert_eq!(matching("买辣椒也用券"), [2, 1]);
        assert_eq!(matching("Nama Lain"), [1, 2]);
    }

    #[test]
    fn the_same_artist_wins_over_a_preferred_service() {
        let mut other = candidate(1, "Bertaut", "Ray Surajaya", 315_000);
        other.service = Service::Lrclib;
        let mut own = candidate(2, "Bertaut", "Nadin Amizah", 316_000);
        own.service = Service::Kugou;
        let track = track("Bertaut", "Nadin Amizah", 315_000);
        assert_eq!(ids(&matches(vec![other, own], &track, None)), [2, 1]);
    }

    #[test]
    fn ignores_script_case_and_punctuation() {
        let songs = [
            (1, "我们不一样", "A", 200_000),
            (2, "花雨弄（粤语女生版）", "A", 200_000),
            (3, "I Don’t Care", "A", 200_000),
        ];
        let matching = |name| matching_ids(&songs, &track(name, "A", 200_000));
        assert_eq!(matching("我們不一樣"), [1]);
        assert_eq!(matching("花雨弄 (粤语女生版)"), [2]);
        assert_eq!(matching("I don't care"), [3]);
    }

    #[test]
    fn the_artist_may_be_part_of_the_title() {
        let songs = [
            (1, "Hindia - Secukupnya", "Hindia", 206_000),
            (2, "Secukupnya - Hindia", "Hindia", 206_000),
            (3, "Hindia - Rumah ke Rumah", "Hindia", 206_000),
        ];
        let track = track("Secukupnya", "Hindia", 206_000);
        assert_eq!(matching_ids(&songs, &track), [1, 2]);
    }

    #[test]
    fn title_that_starts_with_a_bracket_is_kept_whole() {
        assert_eq!(base_title("(Everything) I Do"), "(Everything) I Do");
        assert_eq!(base_title("Lemon - Remastered (2020)"), "Lemon");
        let track = track("Lemon - Remastered (2020)", "米津玄師", 0);
        assert_eq!(query(&track), "Lemon 米津玄師");
    }

    #[test]
    fn unsynced_lyrics_can_only_be_chosen_by_hand() {
        let track = track("Lagu", "A", 200_000);
        let mut plain = candidate(0, "Lagu", "A", 200_000);
        plain.body = Body::Text("satu\ndua".into());
        let mut all = vec![candidate(1, "Lain", "A", 200_000), plain.clone()];
        all.push(candidate(2, "Lagu", "A", 250_000));
        assert!(matches(vec![plain], &track, None).is_empty());
        rank(&mut all, &track);
        assert_eq!(ids(&all), [2, 0, 1]);
    }

    /// Cek manual ke server asli: `cargo test videos_get -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh jaringan"]
    fn videos_get_the_lyrics_of_their_song() {
        // Durasi videonya dari YouTube. Dua yang terakhir bukan lagu.
        let videos = [
            (
                "TULUS - Jatuh Suka (Official Music Video)",
                "Tulus",
                238,
                true,
            ),
            (
                "周杰倫 Jay Chou【晴天 Sunny Day】-Official Music Video",
                "周杰倫 Jay Chou",
                319,
                true,
            ),
            (
                "Nella Kharisma - Sayang 2 | Dangdut [OFFICIAL]",
                "DD STAR Record",
                264,
                true,
            ),
            (
                "Karir Programmer Stuck?",
                "Programmer Zaman Now",
                353,
                false,
            ),
            ("Jalan Kaki di London | Vlog", "Edward Halim", 240, false),
        ];
        for (title, channel, seconds, is_song) in videos {
            let lrc = best(&track(title, channel, seconds * 1000)).unwrap();
            let lines = lrc::parse(lrc.as_deref().unwrap_or_default());
            println!(
                "{title}: {} baris, {:?}",
                lines.len(),
                lines.get(lines.len() / 2)
            );
            assert_eq!(lines.len() > 10, is_song, "{title}");
        }
    }

    /// Cek manual ke server asli: `cargo test every_service -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh jaringan"]
    fn every_service_answers() {
        let songs = [
            ("晴天", "周杰伦", 269_000),
            ("起风了", "买辣椒也用券", 325_000),
            ("Blinding Lights", "The Weeknd", 200_000),
            ("Secukupnya", "Hindia", 206_000),
            ("Bertaut", "Nadin Amizah", 315_000),
        ];
        let check = |service: Service| {
            let mut found = 0;
            for (name, artist, duration_ms) in songs {
                let track = track(name, artist, duration_ms);
                let candidates = matches(service.search(&query(&track)).unwrap(), &track, None);
                let lrc = candidates
                    .first()
                    .and_then(|first| first.download().unwrap());
                let lines = lrc::parse(lrc.as_deref().unwrap_or_default());
                found += usize::from(lines.len() > 20);
                let line = lines.get(lines.len() / 2);
                println!("{service}, {name}: {} cocok, {line:?}", candidates.len());
            }
            assert!(found > 0, "{service}");
        };
        thread::scope(|scope| {
            for service in Service::ALL {
                scope.spawn(move || check(service));
            }
        });
    }
}
