//! Lirik dari NetEase Cloud Music. API ini tidak resmi dan tidak butuh akun.

use serde::Deserialize;

use crate::features::lyrics::search::{Body, Candidate, Service};

#[derive(Deserialize)]
struct SearchResponse {
    result: Option<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Vec<Song>,
}

#[derive(Deserialize)]
struct Song {
    id: u64,
    name: String,
    artists: Vec<Artist>,
    /// Milidetik.
    duration: i64,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}

#[derive(Deserialize)]
struct LyricResponse {
    lrc: Option<Lrc>,
}

#[derive(Deserialize)]
struct Lrc {
    lyric: Option<String>,
}

pub fn search(agent: &ureq::Agent, query: &str) -> Result<Vec<Candidate>, ureq::Error> {
    let response: SearchResponse = agent
        .get("https://music.163.com/api/search/get")
        .query("type", "1")
        .query("limit", "30")
        .query("s", query)
        .call()?
        .body_mut()
        .read_json()?;
    let songs = response.result.map_or(Vec::new(), |result| result.songs);
    let candidate = |song: Song| {
        let artists: Vec<_> = song.artists.into_iter().map(|artist| artist.name).collect();
        Candidate {
            service: Service::NetEase,
            title: song.name,
            artist: artists.join(", "),
            duration_ms: song.duration,
            body: Body::Id(song.id.to_string()),
        }
    };
    Ok(songs.into_iter().map(candidate).collect())
}

pub fn lyric(agent: &ureq::Agent, id: &str) -> Result<Option<String>, ureq::Error> {
    let response: LyricResponse = agent
        .get("https://music.163.com/api/song/lyric")
        .query("id", id)
        .query("lv", "1")
        .call()?
        .body_mut()
        .read_json()?;
    Ok(response.lrc.and_then(|lrc| lrc.lyric))
}
