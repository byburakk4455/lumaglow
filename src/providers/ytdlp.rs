use crate::models::{Palette, Source, Track};
use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Deserialize)]
struct YtDlpEntry {
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f32>,
    webpage_url: Option<String>,
    url: Option<String>,
    thumbnail: Option<String>,
}

/// Verify that `yt-dlp` is installed and accessible (checks WinGet default path on Windows too).
pub fn check_version(ytdlp_path: &str) -> Result<String, String> {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut candidates = vec![ytdlp_path.to_string()];
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(format!("{local}\\Microsoft\\WinGet\\Links\\yt-dlp.exe"));
    }

    let mut last_err = format!("yt-dlp not found ({ytdlp_path})");
    for bin in candidates {
        match Command::new(&bin).arg("--version").output() {
            Ok(output) if output.status.success() => {
                let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok(ver);
            }
            Ok(output) => {
                last_err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            }
            Err(e) => {
                last_err = format!("yt-dlp not found ({bin}): {e}");
            }
        }
    }
    Err(last_err)
}

/// Search YouTube Music or SoundCloud safely via `yt-dlp` (no shell interpolation).
pub fn search(ytdlp_path: &str, source: Source, query: &str, limit: usize) -> Result<Vec<Track>, String> {
    let target = match source {
        Source::YouTubeMusic => format!("ytsearch{limit}:{query}"),
        Source::SoundCloud => format!("scsearch{limit}:{query}"),
        _ => return Err("yt-dlp search only supports YT Music and SoundCloud".to_string()),
    };

    let output = Command::new(ytdlp_path)
        .args(["--dump-json", "--flat-playlist", "--no-warnings", &target])
        .output()
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("yt-dlp search error: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut tracks = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<YtDlpEntry>(line) {
            let title = entry.title.unwrap_or_else(|| "Untitled".to_string());
            let artist = entry
                .uploader
                .or(entry.channel)
                .unwrap_or_else(|| source.label().to_string());
            let raw_id = entry.id.unwrap_or_else(|| title.clone());
            let uri = entry.webpage_url.or(entry.url);
            tracks.push(Track {
                palette: Palette::from_seed(&format!("{}{}", title, artist)),
                id: format!("{}:{}", source.label().to_ascii_lowercase(), raw_id),
                title,
                artist,
                album: source.label().to_string(),
                duration_secs: entry.duration.unwrap_or(180.0),
                source,
                bpm: None,
                local_path: None,
                uri,
                cover_url: entry.thumbnail,
                liked: false,
                demo_lyrics: Vec::new(),
            });
        }
    }

    Ok(tracks)
}

/// Resolve a direct playable audio stream URL for a YouTube Music or SoundCloud track.
pub fn resolve_stream_url(ytdlp_path: &str, page_url: &str) -> Result<String, String> {
    let output = Command::new(ytdlp_path)
        .args(["-f", "bestaudio/best", "-g", "--no-warnings", page_url])
        .output()
        .map_err(|e| format!("Failed to run yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Stream resolve failed: {}", stderr.trim()));
    }

    let url = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    if url.is_empty() {
        Err("yt-dlp returned an empty stream URL".to_string())
    } else {
        Ok(url)
    }
}
