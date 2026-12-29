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
            let artwork = item
                .artwork_url
                .map(|u| u.replace("100x100bb", "300x300bb"));
            Some(Track {
                palette: Palette::from_seed(&format!("{title}{artist}")),
                id,
                title,
                artist,
                album,
                duration_secs: item.track_time_millis.unwrap_or(180_000) as f32 / 1000.0,
                source: Source::Catalog,
                bpm: None,
                local_path: None,
                uri: item.preview_url,
                cover_url: artwork,
                liked: false,
                demo_lyrics: Vec::new(),
            })
        })
        .collect();

    Ok(tracks)
}

/// Download raw bytes (for real album cover images or `.m4a` audio previews).
/// Uses generous connect/read/total timeouts and automatic retries to avoid Windows `os error 10060`.
pub fn download_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(45))
        .build();

    let mut last_err = String::new();
    for attempt in 0..3 {
        let res = agent
            .get(url)
            .set("User-Agent", "Lumaglow/0.1 (open-source Rust music player)")
            .set("Accept", "*/*")
            .call();
        match res {
            Ok(resp) => {
                let mut buf = Vec::new();
                match resp
                    .into_reader()
                    .take(max_bytes as u64)
                    .read_to_end(&mut buf)
                {
                    Ok(_) if !buf.is_empty() => return Ok(buf),
                    Ok(_) => last_err = "Server returned empty audio response".to_string(),
                    Err(e) => last_err = format!("Read failed: {e}"),
                }
            }
            Err(e) => {
                last_err = format!("Download failed: {e}");
            }
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
    }
    Err(last_err)
}

/// Decode a JPEG/PNG cover image and compute a harmonious ambient palette from its pixels.
pub fn decode_cover_and_palette(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>, Palette), String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Cover decode error: {e}"))?
        .into_rgba8();
    let (w, h) = img.dimensions();
    let rgba = img.into_raw();

    // Sample average RGB across image for ambient backdrop + boosted accent
    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let mut count: u64 = 0;
    for chunk in rgba.chunks_exact(16) {
        r_sum += chunk[0] as u64;
        g_sum += chunk[1] as u64;
        b_sum += chunk[2] as u64;
        count += 1;
    }
    let (ar, ag, ab) = if count > 0 {
        ((r_sum / count) as f32, (g_sum / count) as f32, (b_sum / count) as f32)
    } else {
        (52.0, 38.0, 96.0)
    };
    let clamp = |v: f32| v.clamp(12.0, 245.0) as u8;
    let palette = Palette::new(
        [clamp(ar * 0.62), clamp(ag * 0.62), clamp(ab * 0.62)],
        [clamp(ar * 0.25), clamp(ag * 0.25), clamp(ab * 0.28)],
        [clamp(ar * 1.18 + 38.0), clamp(ag * 1.18 + 38.0), clamp(ab * 1.18 + 38.0)],
        [clamp(ar * 1.05 + 24.0), clamp(ag * 1.05 + 24.0), clamp(ab * 1.05 + 24.0)],
    );
    Ok((w as usize, h as usize, rgba, palette))
}
