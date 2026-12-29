use crate::models::{Palette, Playlist, PlaylistKind, Source, Track};
use serde::Deserialize;

const SPOTIFY_API: &str = "https://api.spotify.com/v1";
const SCOPES: &str = "user-read-private user-library-read playlist-read-private user-read-playback-state user-modify-playback-state";

/// Build the Spotify OAuth 2.0 Authorization URL (PKCE recommended for desktop clients).
pub fn build_auth_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    format!(
        "https://accounts.spotify.com/authorize?client_id={}&response_type=code&redirect_uri={}&scope={}&state={}",
        urlencoding::encode(client_id),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(SCOPES),
        urlencoding::encode(state),
    )
}

#[derive(Debug, Deserialize)]
struct MeResponse {
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    tracks: Option<TracksPage>,
}

#[derive(Debug, Deserialize)]
struct TracksPage {
    items: Vec<SpotifyTrackItem>,
}

#[derive(Debug, Deserialize)]
struct SavedTracksResponse {
    items: Vec<SavedTrackWrapper>,
}

#[derive(Debug, Deserialize)]
struct SavedTrackWrapper {
    track: SpotifyTrackItem,
}

#[derive(Debug, Deserialize)]
struct SpotifyTrackItem {
    id: String,
    name: String,
    uri: String,
    duration_ms: u64,
    artists: Vec<SpotifyArtist>,
    album: SpotifyAlbum,
}

#[derive(Debug, Deserialize)]
struct SpotifyArtist {
    name: String,
}

#[derive(Debug, Deserialize)]
struct SpotifyAlbum {
    name: String,
    #[serde(default)]
    images: Vec<SpotifyImage>,
}

#[derive(Debug, Deserialize)]
struct SpotifyImage {
    url: String,
}

#[derive(Debug, Deserialize)]
struct PlaylistsResponse {
    items: Vec<SpotifyPlaylistItem>,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistItem {
    id: String,
    name: String,
    tracks: SpotifyPlaylistTracksMeta,
}

#[derive(Debug, Deserialize)]
struct SpotifyPlaylistTracksMeta {
    total: usize,
}

fn convert_track(item: SpotifyTrackItem, liked: bool) -> Track {
    let artist = if item.artists.is_empty() {
        "Unknown Artist".to_string()
    } else {
        item.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let cover_url = item.album.images.first().map(|i| i.url.clone());
    let id = format!("spotify:{}", item.id);
    Track {
        palette: Palette::from_seed(&format!("{}{}", item.name, artist)),
        id,
        title: item.name,
        artist,
        album: item.album.name,
        duration_secs: (item.duration_ms as f32) / 1000.0,
        source: Source::Spotify,
        bpm: None,
        local_path: None,
        uri: Some(item.uri),
        cover_url,
        liked,
        demo_lyrics: Vec::new(),
    }
}

pub fn fetch_display_name(token: &str) -> Result<String, String> {
    let resp = ureq::get(&format!("{SPOTIFY_API}/me"))
        .set("Authorization", &format!("Bearer {token}"))
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("Spotify /me failed: {e}"))?;
    let me: MeResponse = resp
        .into_json()
        .map_err(|e| format!("Invalid Spotify /me JSON: {e}"))?;
    Ok(me.display_name.unwrap_or_else(|| "Spotify User".to_string()))
}

pub fn search_tracks(token: &str, query: &str) -> Result<Vec<Track>, String> {
    let url = format!(
        "{SPOTIFY_API}/search?type=track&limit=15&q={}",
        urlencoding::encode(query)
    );
    let resp = ureq::get(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .timeout(std::time::Duration::from_secs(8))
        .call()
        .map_err(|e| format!("Spotify search failed: {e}"))?;
    let data: SearchResponse = resp
        .into_json()
        .map_err(|e| format!("Invalid Spotify search JSON: {e}"))?;
    Ok(data
        .tracks
        .map(|p| p.items.into_iter().map(|t| convert_track(t, false)).collect())
        .unwrap_or_default())
}

pub fn fetch_library(token: &str) -> Result<(Vec<Track>, Vec<Playlist>), String> {
    let saved_resp = ureq::get(&format!("{SPOTIFY_API}/me/tracks?limit=30"))
        .set("Authorization", &format!("Bearer {token}"))
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|e| format!("Spotify saved tracks failed: {e}"))?;
    let saved: SavedTracksResponse = saved_resp
        .into_json()
        .map_err(|e| format!("Invalid saved tracks JSON: {e}"))?;
    let tracks: Vec<Track> = saved
        .items
        .into_iter()
        .map(|w| convert_track(w.track, true))
        .collect();

    let pl_resp = ureq::get(&format!("{SPOTIFY_API}/me/playlists?limit=25"))
        .set("Authorization", &format!("Bearer {token}"))
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|e| format!("Spotify playlists failed: {e}"))?;
    let pls: PlaylistsResponse = pl_resp
        .into_json()
        .map_err(|e| format!("Invalid playlists JSON: {e}"))?;
    let playlists: Vec<Playlist> = pls
        .items
        .into_iter()
        .map(|p| Playlist {
            palette: Palette::from_seed(&p.name),
            id: format!("spotify:playlist:{}", p.id),
            name: p.name,
            subtitle: format!("Playlist, Spotify • {} tracks", p.tracks.total),
            source: Source::Spotify,
            track_ids: Vec::new(),
            kind: PlaylistKind::Playlist,
        })
        .collect();

    Ok((tracks, playlists))
}
