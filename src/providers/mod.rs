pub mod catalog;
pub mod local;
pub mod spotify;
pub mod spotify_desktop;
pub mod ytdlp;

use crate::models::Source;

/// Detect if the user pasted a Spotify, YouTube Music, or SoundCloud URL in the search bar.
pub fn detect_link_source(input: &str) -> Option<Source> {
    let lower = input.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    if lower.contains("open.spotify.com") || lower.starts_with("spotify:") {
        Some(Source::Spotify)
    } else if lower.contains("music.youtube.com")
        || lower.contains("youtube.com")
        || lower.contains("youtu.be")
    {
        Some(Source::YouTubeMusic)
    } else if lower.contains("soundcloud.com") {
        Some(Source::SoundCloud)
    } else {
        None
    }
}
