//! Lirik dari Kugou. API ini tidak resmi dan tidak butuh akun.

use base64::Engine;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::{alphabet, engine::DecodePaddingMode};
use serde::Deserialize;

use crate::features::lyrics::search::{Body, Candidate, Service};

#[derive(Deserialize)]
struct SearchResponse {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default)]
    info: Vec<Song>,
}

#[derive(Deserialize)]
struct Song {
    hash: String,
    songname: String,
    singername: String,
    /// Detik.
    duration: i64,
}

#[derive(Deserialize)]
struct Files {
    #[serde(default)]
    candidates: Vec<File>,
}

#[derive(Deserialize)]
struct File {
    id: String,
    accesskey: String,
}

#[derive(Deserialize)]
struct Download {
    content: Option<String>,
}

pub fn search(agent: &ureq::Agent, query: &str) -> Result<Vec<Candidate>, ureq::Error> {
    let response: SearchResponse = agent
        .get("https://mobileservice.kugou.com/api/v3/search/song")
        .query("format", "json")
        .query("page", "1")
        .query("pagesize", "20")
        .query("keyword", query)
        .call()?
        .body_mut()
        .read_json()?;
    let songs = response.data.map_or(Vec::new(), |data| data.info);
    let candidate = |song: Song| Candidate {
        service: Service::Kugou,
        title: song.songname,
        artist: song.singername.replace('、', ", "),
        duration_ms: song.duration * 1000,
        body: Body::Id(song.hash),
    };
    Ok(songs.into_iter().map(candidate).collect())
}

/// `hash` milik rekamannya. Dari situ Kugou memberi daftar file lirik, yang pertama paling cocok.
pub fn lyric(agent: &ureq::Agent, hash: &str) -> Result<Option<String>, ureq::Error> {
    let files: Files = agent
        .get("https://krcs.kugou.com/search")
        .query("ver", "1")
        .query("man", "yes")
        .query("client", "mobi")
        .query("hash", hash)
        .call()?
        .body_mut()
        .read_json()?;
    let Some(file) = files.candidates.first() else {
        return Ok(None);
    };
    let download: Download = agent
        .get("https://lyrics.kugou.com/download")
        .query("ver", "1")
        .query("client", "pc")
        .query("fmt", "lrc")
        .query("charset", "utf8")
        .query("id", &file.id)
        .query("accesskey", &file.accesskey)
        .call()?
        .body_mut()
        .read_json()?;
    Ok(download.content.as_deref().and_then(decode))
}

/// Karakter di luar base64, misalnya pergantian baris, dilewati.
fn decode(content: &str) -> Option<String> {
    const BASE64: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let known = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/');
    let content: String = content.chars().filter(known).collect();
    let text = String::from_utf8(BASE64.decode(content).ok()?).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_lyric_file() {
        assert_eq!(decode("77u/WzAwOjAxXWE=").as_deref(), Some("[00:01]a"));
        assert_eq!(decode("77u/WzAw\nOjAxXWE=").as_deref(), Some("[00:01]a"));
        assert_eq!(decode("/w=="), None, "bukan UTF-8");
    }
}
