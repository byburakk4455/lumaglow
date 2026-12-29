use crate::models::{Palette, Source, Track};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ItunesResponse {
    results: Vec<ItunesItem>,
}

#[derive(Debug, Deserialize)]
struct ItunesItem {
    #[serde(rename = "trackId")]
    track_id: Option<u64>,
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
    #[serde(rename = "collectionName")]
    collection_name: Option<String>,
    #[serde(rename = "trackTimeMillis")]
    track_time_millis: Option<u64>,
    #[serde(rename = "previewUrl")]
    preview_url: Option<String>,
    #[serde(rename = "artworkUrl100")]
    artwork_url: Option<String>,
}

/// Free, zero-setup music catalog search via iTunes Search API.
/// Requires no API key, no login, and no external binaries like `yt-dlp`.
pub fn search_public_catalog(query: &str, limit: usize) -> Result<Vec<Track>, String> {
    let url = format!(
        "https://itunes.apple.com/search?media=music&entity=song&limit={limit}&term={}",
        urlencoding::encode(query)
    );
    let resp = ureq::get(&url)
        .set("User-Agent", "Lumaglow/0.1 (open-source Rust music player)")
        .timeout(std::time::Duration::from_secs(7))
        .call()
        .map_err(|e| format!("Catalog search failed: {e}"))?;

    let data: ItunesResponse = resp
        .into_json()
        .map_err(|e| format!("Invalid catalog JSON: {e}"))?;

    let tracks = data
        .results
        .into_iter()
        .filter_map(|item| {
            let title = item.track_name?;
            let artist = item.artist_name.unwrap_or_else(|| "Unknown Artist".to_string());
            let album = item.collection_name.unwrap_or_else(|| "Single".to_string());
            let tid = item.track_id.map(|i| i.to_string()).unwrap_or_else(|| title.clone());
            let id = format!("catalog:{tid}");
            Some(Track {
                palette: Palette::from_seed(&format!("{title}{artist}")),
                id,
                title,
                artist,
                album,
                duration_secs: item.track_time_millis.unwrap_or(180_000) as f32 / 1000.0,
                source: Source::Spotify,
                bpm: None,
                local_path: None,
                uri: item.preview_url,
                cover_url: item.artwork_url,
                liked: false,
                demo_lyrics: Vec::new(),
            })
        })
        .collect();

    Ok(tracks)
}
