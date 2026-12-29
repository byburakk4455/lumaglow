use crate::models::LyricLine;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

/// Fetch synced LRC lyrics from LRCLIB (free, no API key required).
pub fn fetch_lyrics(artist: &str, title: &str) -> Result<Vec<LyricLine>, String> {
    let url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        urlencoding::encode(artist),
        urlencoding::encode(title)
    );

    let resp = ureq::get(&url)
        .set("User-Agent", "Lumaglow/0.1 (open-source Rust music player)")
        .timeout(std::time::Duration::from_secs(6))
        .call()
        .map_err(|e| format!("LRCLIB lookup failed: {e}"))?;

    let data: LrcLibResponse = resp
        .into_json()
        .map_err(|e| format!("Invalid LRCLIB response: {e}"))?;

    if let Some(synced) = data.synced_lyrics {
        let parsed = parse_lrc(&synced);
        if !parsed.is_empty() {
            return Ok(parsed);
        }
    }

    if let Some(plain) = data.plain_lyrics {
        let lines: Vec<LyricLine> = plain
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .enumerate()
            .map(|(i, text)| LyricLine {
                start_secs: i as f32 * 4.5,
                text: text.to_string(),
            })
            .collect();
        if !lines.is_empty() {
            return Ok(lines);
        }
    }

    Err("No lyrics found for this track".to_string())
}

/// Parse standard `[mm:ss.xx] lyric text` lines into `Vec<LyricLine>`.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in lrc.lines() {
        let line = line.trim();
        if !line.starts_with('[') {
            continue;
        }
        let Some(end_bracket) = line.find(']') else {
            continue;
        };
        let ts = &line[1..end_bracket];
        let text = line[end_bracket + 1..].trim();
        if text.is_empty() {
            continue;
        }
        if let Some(secs) = parse_timestamp(ts) {
            out.push(LyricLine {
                start_secs: secs,
                text: text.to_string(),
            });
        }
    }
    out.sort_by(|a, b| a.start_secs.partial_cmp(&b.start_secs).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn parse_timestamp(ts: &str) -> Option<f32> {
    let (mins_s, secs_s) = ts.split_once(':')?;
    let mins: f32 = mins_s.trim().parse().ok()?;
    let secs: f32 = secs_s.trim().parse().ok()?;
    Some(mins * 60.0 + secs)
}

/// Returns `(active_line_index, progress_within_line_0_to_1)` for word-by-word glow highlighting.
pub fn active_lyric_progress(lines: &[LyricLine], elapsed_secs: f32) -> (usize, f32) {
    if lines.is_empty() {
        return (0, 0.0);
    }
    let mut idx = 0usize;
    for (i, line) in lines.iter().enumerate() {
        if line.start_secs <= elapsed_secs {
            idx = i;
        } else {
            break;
        }
    }
    let start = lines[idx].start_secs;
    let end = lines
        .get(idx + 1)
        .map(|l| l.start_secs)
        .unwrap_or(start + 4.5)
        .max(start + 0.5);
    let progress = ((elapsed_secs - start) / (end - start)).clamp(0.0, 1.0);
    (idx, progress)
}
