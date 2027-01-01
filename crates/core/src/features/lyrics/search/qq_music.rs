//! Lirik dari QQ Music. API ini tidak resmi dan tidak butuh akun.

use serde::Deserialize;

use crate::features::lyrics::search::{Body, Candidate, Service};

/// Permintaan tanpa alamat asal ini ditolak.
const REFERER: &str = "https://y.qq.com/";

#[derive(Deserialize)]
struct SearchResponse {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    song: Songs,
}

#[derive(Deserialize)]
struct Songs {
    #[serde(default)]
    list: Vec<Song>,
}

#[derive(Deserialize)]
struct Song {
    songmid: String,
    songname: String,
    singer: Vec<Singer>,
    /// Detik.
    interval: i64,
}

#[derive(Deserialize)]
struct Singer {
    name: String,
}

#[derive(Deserialize)]
struct LyricResponse {
    lyric: Option<String>,
}

pub fn search(agent: &ureq::Agent, query: &str) -> Result<Vec<Candidate>, ureq::Error> {
    let response: SearchResponse = agent
        .get("https://shc.y.qq.com/soso/fcgi-bin/search_for_qq_cp")
        .header("Referer", REFERER)
        .query("format", "json")
        .query("p", "1")
        .query("n", "20")
        .query("w", query)
        .call()?
        .body_mut()
        .read_json()?;
    let songs = response.data.map_or(Vec::new(), |data| data.song.list);
    let candidate = |song: Song| {
        let singers: Vec<_> = song.singer.into_iter().map(|singer| singer.name).collect();
        Candidate {
            service: Service::QqMusic,
            title: unescape(&song.songname),
            artist: unescape(&singers.join(", ")),
            duration_ms: song.interval * 1000,
            body: Body::Id(song.songmid),
        }
    };
    Ok(songs.into_iter().map(candidate).collect())
}

pub fn lyric(agent: &ureq::Agent, id: &str) -> Result<Option<String>, ureq::Error> {
    let response: LyricResponse = agent
        .get("https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg")
        .header("Referer", REFERER)
        .query("format", "json")
        .query("nobase64", "1")
        .query("songmid", id)
        .call()?
        .body_mut()
        .read_json()?;
    Ok(response.lyric.map(|lyric| unescape(&lyric)))
}

/// Tanda baca di jawabannya kadang ditulis sebagai entitas HTML.
fn unescape(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest.split_once(';').and_then(|(name, after)| {
            let character = match &name[1..] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                code => char::from_u32(code.strip_prefix('#')?.parse().ok()?)?,
            };
            Some((character, after))
        });
        match entity {
            Some((character, after)) => {
                output.push(character);
                rest = after;
            }
            None => {
                output.push('&');
                rest = &rest[1..];
            }
        }
    }
    output + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_html_entities() {
        assert_eq!(unescape("I&#39;m &amp; you&apos;re"), "I'm & you're");
        assert_eq!(unescape("[00&#58;01&#46;50]a&#10;"), "[00:01.50]a\n");
        assert_eq!(unescape("R&B; Tom & Jerry &"), "R&B; Tom & Jerry &");
    }
}
