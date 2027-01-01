//! Lirik dari LRCLIB, layanan terbuka yang isinya dikirim oleh pengguna.

use serde::Deserialize;

use crate::features::lyrics::search::{Body, Candidate, Service};
use crate::features::music::Track;

/// LRCLIB meminta setiap aplikasi menyebut namanya.
const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: Option<bool>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

pub enum Exact {
    Found(String),
    Instrumental,
    Missing,
}

/// Lirik untuk judul, artis, album, dan durasi yang persis sama.
pub fn exact(agent: &ureq::Agent, track: &Track) -> Result<Exact, ureq::Error> {
    let seconds = track.duration_ms as f64 / 1000.0;
    let response = agent
        .get("https://lrclib.net/api/get")
        .header("User-Agent", USER_AGENT)
        .query("track_name", &track.name)
        .query("artist_name", &track.artist)
        .query("album_name", &track.album)
        .query("duration", format!("{seconds:.0}"))
        .call();
    let record: Record = match response {
        Ok(mut response) => response.body_mut().read_json()?,
        // 400 untuk lagu tanpa artis (iklan, file lokal) dan durasi di atas satu jam (podcast).
        Err(ureq::Error::StatusCode(400 | 404)) => return Ok(Exact::Missing),
        Err(error) => return Err(error),
    };
    if record.instrumental == Some(true) {
        return Ok(Exact::Instrumental);
    }
    let lrc = record.synced_lyrics.filter(|lrc| !lrc.is_empty());
    Ok(lrc.map_or(Exact::Missing, Exact::Found))
}

pub fn search(agent: &ureq::Agent, query: &str) -> Result<Vec<Candidate>, ureq::Error> {
    let records: Vec<Record> = agent
        .get("https://lrclib.net/api/search")
        .header("User-Agent", USER_AGENT)
        .query("q", query)
        .call()?
        .body_mut()
        .read_json()?;
    Ok(records.into_iter().filter_map(candidate).collect())
}

/// Lirik tanpa waktu hanya dipakai bila tidak ada yang sinkron.
fn candidate(record: Record) -> Option<Candidate> {
    let mut lyrics = [record.synced_lyrics, record.plain_lyrics]
        .into_iter()
        .flatten();
    Some(Candidate {
        service: Service::Lrclib,
        title: record.track_name?,
        artist: record.artist_name.unwrap_or_default(),
        duration_ms: (record.duration? * 1000.0) as i64,
        body: Body::Text(lyrics.find(|text| !text.trim().is_empty())?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_lyrics_without_timestamps() {
        let body = |synced: &str, plain: &str| {
            let record = Record {
                track_name: Some("Lagu".into()),
                artist_name: None,
                duration: Some(200.5),
                instrumental: Some(false),
                synced_lyrics: Some(synced.into()),
                plain_lyrics: Some(plain.into()),
            };
            candidate(record).map(|candidate| candidate.body)
        };
        assert_eq!(body("[00:01]a", "a"), Some(Body::Text("[00:01]a".into())));
        assert_eq!(body("", "a"), Some(Body::Text("a".into())));
        assert_eq!(body("", " "), None);
    }
}
