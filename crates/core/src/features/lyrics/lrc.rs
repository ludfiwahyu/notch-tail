//! Lirik sinkron: cache di disk, parser LRC, dan perubahan dari editor lirik.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::features::lyrics::pinyin::is_han;
use crate::features::lyrics::search::Service;
use crate::features::music::Track;

/// Pengganti nama layanan untuk lirik yang diedit pengguna.
const EDITED: &str = "Notch Tail";

/// LRC untuk `track`, dari cache bila ada. `Ok(None)` berarti liriknya memang tidak ada, sedangkan
/// teks kosong berarti pengguna menandai lagunya tanpa lirik.
/// Hanya lirik yang ditemukan yang disimpan ke cache.
pub fn load<E>(
    track: &Track,
    cache_dir: &Path,
    fetch: impl FnOnce(&Track) -> Result<Option<String>, E>,
) -> Result<Option<String>, E> {
    if let Some(lrc) = saved(cache_dir, &track.id) {
        return Ok(Some(lrc));
    }
    let Some(lrc) = fetch(track)? else {
        return Ok(None);
    };
    // Pengguna mungkin menyimpan lirik lewat editor selama pencarian tadi.
    if let Some(lrc) = saved(cache_dir, &track.id) {
        return Ok(Some(lrc));
    }
    if let Err(error) = save(cache_dir, &track.id, &lrc) {
        eprintln!("gagal menyimpan lirik \"{}\": {error}", track.name);
    }
    Ok(Some(lrc))
}

pub fn saved(cache_dir: &Path, track_id: &str) -> Option<String> {
    fs::read_to_string(saved_path(cache_dir, track_id, "lrc")).ok()
}

pub fn save(cache_dir: &Path, track_id: &str, lrc: &str) -> io::Result<()> {
    fs::create_dir_all(cache_dir)?;
    fs::write(saved_path(cache_dir, track_id, "lrc"), lrc)
}

/// Supaya liriknya dicari lagi. Artinya tetap disimpan, karena berlaku per baris.
pub fn forget(cache_dir: &Path, track_id: &str) -> io::Result<()> {
    match fs::remove_file(saved_path(cache_dir, track_id, "lrc")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// File milik satu lagu di folder cache.
pub fn saved_path(cache_dir: &Path, track_id: &str, extension: &str) -> PathBuf {
    let name = track_id.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    cache_dir.join(format!("{name}.{extension}"))
}

/// Mencatat asal lirik di baris pertama. Tag `re` di format LRC memang berisi nama pembuatnya.
/// `None` berarti hasil edit pengguna.
pub fn tagged(service: Option<Service>, lrc: &str) -> String {
    format!("[re:{}]\n{lrc}", service.map_or(EDITED, Service::name))
}

/// Layanan asal sebuah LRC, atau `None` bila sudah diedit pengguna.
pub fn origin(lrc: &str) -> Option<Service> {
    let tag = lrc.lines().next().and_then(|line| {
        let name = line.trim().strip_prefix("[re:")?.strip_suffix(']')?;
        let service = Service::ALL
            .into_iter()
            .find(|service| service.name() == name);
        (service.is_some() || name == EDITED).then_some(service)
    });
    // Dulu lirik dari LRCLIB disimpan tanpa tag.
    tag.unwrap_or(Some(Service::Lrclib))
}

/// Baris LRC sebagai (milidetik, teks), terurut menurut waktu. Teks kosong berarti jeda.
pub fn parse(lrc: &str) -> Vec<(i64, String)> {
    let mut lines: Vec<(i64, String)> = split(lrc)
        .into_iter()
        .filter_map(|(time, text)| Some((time?, text)))
        .collect();
    lines.sort_by_key(|&(time, _)| time);
    let mut lines = without_credits(lines);
    // Timestamp kembar biasanya berisi terjemahan setelah baris asli; pakai yang asli.
    lines.dedup_by_key(|&mut (time, _)| time);
    lines
}

/// Setiap baris dan waktunya, dengan `[offset:]` sudah dihitung. Tag keterangan seperti `[ar:]`
/// dibuang, dan baris dengan beberapa waktu diulang untuk setiap waktunya.
fn split(lrc: &str) -> Vec<(Option<i64>, String)> {
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in lrc.lines() {
        let mut text = line.trim();
        let mut times = Vec::new();
        let mut is_metadata = false;
        while let Some((tag, rest)) = text.strip_prefix('[').and_then(|t| t.split_once(']')) {
            let Some((key, value)) = tag.split_once(':') else {
                break;
            };
            if let Some(time) = parse_time(key, value) {
                times.push(time);
            } else if times.is_empty() && rest.is_empty() {
                if key.trim().eq_ignore_ascii_case("offset") {
                    offset = value.trim().parse().unwrap_or(0);
                }
                is_metadata = true;
                break;
            } else {
                break;
            }
            text = rest.trim_start();
        }
        let text = without_word_times(text);
        if times.is_empty() && !is_metadata {
            lines.push((None, text.clone()));
        }
        lines.extend(times.into_iter().map(|time| (Some(time), text.clone())));
    }
    // Konvensi LRC: offset positif membuat lirik muncul lebih cepat.
    for (time, _) in &mut lines {
        *time = time.map(|time| time - offset);
    }
    lines
}

/// Membuang waktu setiap kata, misalnya `<00:12.34>`, yang ditulis sebagian layanan di dalam barisnya.
fn without_word_times(text: &str) -> String {
    let mut output = String::new();
    let (mut rest, mut has_times) = (text, false);
    while let Some((before, after)) = rest.split_once('<') {
        output.push_str(before);
        let time = after.split_once('>').filter(|(tag, _)| {
            let parts = tag.split_once(':');
            parts.is_some_and(|(minutes, seconds)| parse_time(minutes, seconds).is_some())
        });
        rest = time.map_or(after, |(_, after)| after);
        if time.is_some() {
            has_times = true;
        } else {
            output.push('<');
        }
    }
    output.push_str(rest);
    if !has_times {
        return output;
    }
    // Spasi di kedua sisi waktunya menjadi satu.
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Isi editor lirik: satu waktu di setiap baris, dan baris yang belum punya waktu tetap ada.
pub fn editable(lrc: &str) -> String {
    let mut lines = split(lrc);
    // Baris yang diulang harus pindah ke tempatnya masing-masing.
    let timed = lines.iter().filter(|(time, _)| time.is_some()).count();
    if timed > lrc.lines().filter(|line| time_of(line).is_some()).count() {
        lines.sort_by_key(|(time, _)| time.unwrap_or(i64::MAX));
    }
    let lines: Vec<_> = lines
        .into_iter()
        .map(|(time, text)| match time {
            Some(time) => format_time(time) + &text,
            None => text,
        })
        .collect();
    lines.join("\n").trim().to_string()
}

/// Waktu di awal sebuah baris.
pub fn time_of(line: &str) -> Option<i64> {
    split(line).first()?.0
}

/// Memberi baris ini waktu baru.
pub fn stamp(line: &str, time_ms: i64) -> String {
    let text = split(line).into_iter().next().map(|(_, text)| text);
    format_time(time_ms) + &text.unwrap_or_default()
}

/// Menggeser semua waktu. Nilai negatif membuat lirik muncul lebih cepat.
pub fn shift(text: &str, change_ms: i64) -> String {
    let shifted = text.split('\n').map(|line| match time_of(line) {
        Some(time) => stamp(line, time + change_ms),
        None => line.to_string(),
    });
    shifted.collect::<Vec<_>>().join("\n")
}

/// Jumlah baris yang berisi teks, dan yang belum punya waktu.
pub fn count(text: &str) -> (usize, usize) {
    let lines = split(text);
    let filled = || lines.iter().filter(|(_, text)| !text.is_empty());
    let untimed = filled().filter(|(time, _)| time.is_none()).count();
    (filled().count(), untimed)
}

fn format_time(time_ms: i64) -> String {
    let centiseconds = (time_ms.max(0) + 5) / 10;
    let (minutes, rest) = (centiseconds / 6000, centiseconds % 6000);
    format!("[{minutes:02}:{:02}.{:02}]", rest / 100, rest % 100)
}

/// Membuang kredit seperti "作词 : 方文山" di awal dan akhir lagu, serta penanda penyanyi seperti
/// "女：" di sela-sela lirik.
fn without_credits(lines: Vec<(i64, String)>) -> Vec<(i64, String)> {
    let filled: Vec<&(i64, String)> = lines.iter().filter(|(_, text)| !text.is_empty()).collect();
    // Judul lagu bisa terselip di antara kredit, jadi lirik dimulai di baris yang tidak diikuti
    // kredit lagi.
    let first = filled
        .windows(2)
        .find(|pair| !pair.iter().any(|(_, text)| is_credit(text)));
    let last = filled.iter().rfind(|(_, text)| !is_credit(text));
    let (Some(first), Some(last)) = (first, last) else {
        return lines;
    };
    let sung = first[0].0..=last.0;
    lines
        .into_iter()
        .filter(|(time, text)| {
            text.is_empty() || (sung.contains(time) && !text.ends_with([':', '：']))
        })
        .collect()
}

fn is_credit(text: &str) -> bool {
    text.split_once([':', '：'])
        .is_some_and(|(key, _)| key.contains(is_han) && !["男", "女", "合"].contains(&key.trim()))
}

fn parse_time(minutes: &str, seconds: &str) -> Option<i64> {
    let minutes: u32 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().parse().ok()?;
    (0.0..100.0)
        .contains(&seconds)
        .then(|| i64::from(minutes) * 60_000 + (seconds * 1000.0).round() as i64)
}

/// Indeks baris yang sedang dinyanyikan, atau `None` sebelum baris pertama.
pub fn index_at<T>(lines: &[(i64, T)], position_ms: i64) -> Option<usize> {
    lines
        .partition_point(|&(time, _)| time <= position_ms)
        .checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(lrc: &str) -> Vec<(i64, String)> {
        parse(lrc)
    }

    fn lines(expected: &[(i64, &str)]) -> Vec<(i64, String)> {
        expected.iter().map(|&(t, s)| (t, s.to_string())).collect()
    }

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            name: "晴天".into(),
            artist: "周杰伦".into(),
            album: "叶惠美".into(),
            duration_ms: 269_000,
            artwork_url: String::new(),
        }
    }

    #[test]
    fn parses_timestamps_and_skips_metadata() {
        assert_eq!(
            parsed("[ar:Someone]\n[00:12.34]satu\r\n[01:02.5] dua\n[100:00]tiga\ntanpa waktu\n"),
            lines(&[(12_340, "satu"), (62_500, "dua"), (6_000_000, "tiga")])
        );
    }

    #[test]
    fn repeats_a_line_for_each_of_its_timestamps() {
        assert_eq!(
            parsed("[00:10.00][00:30.00]reff\n[00:20.00]bait"),
            lines(&[(10_000, "reff"), (20_000, "bait"), (30_000, "reff")])
        );
    }

    #[test]
    fn positive_offset_shows_lyrics_sooner() {
        assert_eq!(parsed("[offset:+500]\n[00:10.00]a"), lines(&[(9_500, "a")]));
        assert_eq!(
            parsed("[offset: -500]\n[00:10.00]a"),
            lines(&[(10_500, "a")])
        );
    }

    #[test]
    fn keeps_blank_lines_as_gaps() {
        assert_eq!(
            parsed("[00:10.00]a\n[00:15.00]\n[00:40.00]b"),
            lines(&[(10_000, "a"), (15_000, ""), (40_000, "b")])
        );
    }

    #[test]
    fn keeps_the_original_when_a_translation_shares_its_timestamp() {
        assert_eq!(
            parsed("[00:10.00]夢ならば\n[00:10.00]Kalau ini mimpi"),
            lines(&[(10_000, "夢ならば")])
        );
    }

    #[test]
    fn keeps_brackets_that_are_part_of_the_text() {
        assert_eq!(
            parsed("[00:10.00][Chorus] la la"),
            lines(&[(10_000, "[Chorus] la la")])
        );
    }

    /// Sebagian lirik di LRCLIB mencatat waktu setiap katanya.
    #[test]
    fn drops_the_times_of_single_words() {
        let lrc = "[00:00.28]<00:00.280>词<00:00.303> <00:00.326>Lyrics<00:00.349>：<00:00.372>祝\n\
                   [00:10.14]<00:10.140>一<00:10.155>笑<00:10.170> <00:10.185>江<00:10.200>湖\n\
                   [00:20.00] <00:20.00> When <00:20.50> the <00:21.00> truth\n\
                   [00:30.00]a <3 b <c> <1:2:3>";
        assert_eq!(
            parsed(lrc),
            lines(&[
                (10_140, "一笑 江湖"),
                (20_000, "When the truth"),
                (30_000, "a <3 b <c> <1:2:3>"),
            ])
        );
        let first = editable(lrc);
        let first = first.lines().next().unwrap();
        assert_eq!(first, "[00:00.28]词 Lyrics：祝");
    }

    #[test]
    fn drops_credits_around_the_lyrics() {
        let lrc = "[00:00.00] 作词 : A\n[00:01.00]晴天 - 周杰伦\n[00:02.00]曲：B\n[00:03.00]\n\
                   [00:10.00]男：\n[00:11.00]女：故事的小黄花\n[00:15.00]她说：你好\n[00:20.00]结束\n\
                   [00:30.00] 吉他 : C\n[00:31.00] 鼓 : D";
        assert_eq!(
            parsed(lrc),
            lines(&[
                (3_000, ""),
                (11_000, "女：故事的小黄花"),
                (15_000, "她说：你好"),
                (20_000, "结束"),
            ])
        );
        let duet = "[00:10.00]Dia: halo\n[00:12.00]Aku: hai";
        assert_eq!(
            parsed(duet),
            lines(&[(10_000, "Dia: halo"), (12_000, "Aku: hai")])
        );
    }

    #[test]
    fn selects_the_line_for_a_position() {
        let lines = parsed("[00:10.00]a\n[00:20.00]b\n[00:30.00]c");
        let at = |position| index_at(&lines, position).map(|index| lines[index].1.as_str());
        assert_eq!(at(0), None, "sebelum baris pertama");
        assert_eq!(at(9_999), None);
        assert_eq!(at(10_000), Some("a"), "tepat di timestamp");
        assert_eq!(at(19_999), Some("a"));
        assert_eq!(at(25_000), Some("b"));
        assert_eq!(at(12_000), Some("a"), "setelah seek mundur");
        assert_eq!(at(3_000), None, "seek mundur ke sebelum baris pertama");
        assert_eq!(at(999_000), Some("c"), "setelah baris terakhir");
        assert_eq!(index_at::<String>(&[], 5_000), None);
    }

    #[test]
    fn caches_only_lyrics_that_were_found() {
        let dir = std::env::temp_dir().join(format!("notch-tail-test-{}", std::process::id()));
        let track = track("spotify:track:abc123");
        let offline = |_: &Track| Err(());

        assert!(load(&track, &dir, offline).is_err());
        assert!(load(&track, &dir, |_| Ok::<_, ()>(None)).unwrap().is_none());
        assert!(
            load(&track, &dir, offline).is_err(),
            "kegagalan tidak di-cache"
        );

        let found = load(&track, &dir, |_| Ok::<_, ()>(Some("[00:01.00]a".into()))).unwrap();
        assert_eq!(found.as_deref(), Some("[00:01.00]a"));
        let cached = load(&track, &dir, offline).unwrap();
        assert_eq!(cached, found, "lagu yang sama tidak diambil ulang");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lyrics_saved_during_a_search_are_kept() {
        let dir = std::env::temp_dir().join(format!("notch-tail-edit-{}", std::process::id()));
        let track = track("spotify:track:abc123");
        let offline = |_: &Track| Err(());
        let lrc = load(&track, &dir, |track| {
            save(&dir, &track.id, "[00:01.00]hasil edit").unwrap();
            Ok::<_, ()>(Some("[00:01.00]hasil cari".into()))
        });
        assert_eq!(lrc.unwrap().as_deref(), Some("[00:01.00]hasil edit"));
        save(&dir, &track.id, "").unwrap();
        assert_eq!(load(&track, &dir, offline), Ok(Some(String::new())));
        forget(&dir, &track.id).unwrap();
        assert!(load(&track, &dir, offline).is_err(), "dicari lagi");
        forget(&dir, &track.id).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn remembers_where_lyrics_came_from() {
        for service in Service::ALL {
            assert_eq!(origin(&tagged(Some(service), "[00:01]a")), Some(service));
        }
        assert_eq!(origin(&tagged(None, "[00:01]a")), None);
        assert_eq!(origin("[00:01]a"), Some(Service::Lrclib));
        assert_eq!(origin("[re:Seseorang]\n[00:01]a"), Some(Service::Lrclib));
        assert_eq!(parsed(&tagged(None, "[00:01]a")), lines(&[(1_000, "a")]));
    }

    #[test]
    fn the_editor_shows_one_timestamp_per_line() {
        assert_eq!(
            editable("[ar:A]\n[offset:500]\n[00:10.5][00:30]reff\n[00:20]bait\nbaru\n"),
            "[00:10.00]reff\n[00:19.50]bait\n[00:29.50]reff\nbaru"
        );
        let unfinished = "[00:10.00]satu\ndua\n[Reff]\n\n[00:20.00]tiga";
        assert_eq!(editable(unfinished), unfinished);
        assert_eq!(count(unfinished), (4, 2));
        assert_eq!(count(""), (0, 0));
    }

    #[test]
    fn stamps_and_shifts_lines() {
        assert_eq!(stamp("satu", 61_234), "[01:01.23]satu");
        assert_eq!(stamp("[00:10.00]satu", 9_996), "[00:10.00]satu");
        assert_eq!(stamp("", 5_000), "[00:05.00]");
        assert_eq!(time_of("[00:10.50]satu"), Some(10_500));
        assert_eq!(time_of("satu"), None);
        assert_eq!(
            shift("[00:00.20]a\nb\n[00:10.00]c\n", -500),
            "[00:00.00]a\nb\n[00:09.50]c\n"
        );
    }
}
