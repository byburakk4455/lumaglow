use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_NAME: &str = "Lumaglow";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Spotify,
    YouTubeMusic,
    SoundCloud,
    Catalog,
    Local,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Spotify => "Spotify",
            Source::YouTubeMusic => "YT Music",
            Source::SoundCloud => "SoundCloud",
            Source::Catalog => "Preview",
            Source::Local => "Local",
        }
    }

    pub fn badge_color(self) -> Color32 {
        match self {
            Source::Spotify => Color32::from_rgb(30, 215, 96),
            Source::YouTubeMusic => Color32::from_rgb(255, 68, 68),
            Source::SoundCloud => Color32::from_rgb(255, 119, 0),
            Source::Catalog => Color32::from_rgb(138, 180, 255),
            Source::Local => Color32::from_rgb(168, 142, 255),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Palette {
    pub primary: [u8; 3],
    pub secondary: [u8; 3],
    pub accent: [u8; 3],
    pub glow: [u8; 3],
}

impl Palette {
    pub const fn new(
        primary: [u8; 3],
        secondary: [u8; 3],
        accent: [u8; 3],
        glow: [u8; 3],
    ) -> Self {
        Self {
            primary,
            secondary,
            accent,
            glow,
        }
    }

    pub fn primary_c(&self) -> Color32 {
        Color32::from_rgb(self.primary[0], self.primary[1], self.primary[2])
    }

    pub fn secondary_c(&self) -> Color32 {
        Color32::from_rgb(self.secondary[0], self.secondary[1], self.secondary[2])
    }

    pub fn accent_c(&self) -> Color32 {
        Color32::from_rgb(self.accent[0], self.accent[1], self.accent[2])
    }

    pub fn glow_c(&self) -> Color32 {
        Color32::from_rgb(self.glow[0], self.glow[1], self.glow[2])
    }

    pub fn lerp(&self, target: &Palette, t: f32) -> Palette {
        fn lc(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
            [
                (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).clamp(0.0, 255.0) as u8,
                (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).clamp(0.0, 255.0) as u8,
                (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).clamp(0.0, 255.0) as u8,
            ]
        }
        Palette {
            primary: lc(self.primary, target.primary, t),
            secondary: lc(self.secondary, target.secondary, t),
            accent: lc(self.accent, target.accent, t),
            glow: lc(self.glow, target.glow, t),
        }
    }

    /// Generate a harmonious palette deterministically from a string seed.
    pub fn from_seed(seed: &str) -> Self {
        let mut h: u32 = 2166136261;
        for b in seed.bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        let presets = [
            // Violet Arcade
            Palette::new([46, 30, 88], [20, 14, 42], [166, 138, 255], [140, 110, 255]),
            // Teal Night
            Palette::new([14, 52, 72], [8, 24, 38], [108, 214, 242], [72, 185, 224]),
            // Deep Purple Lift
            Palette::new([68, 22, 112], [26, 10, 48], [186, 128, 255], [168, 88, 255]),
            // Sunset Horizon
            Palette::new([74, 44, 48], [32, 22, 34], [244, 184, 148], [220, 144, 120]),
            // Warm Amber
            Palette::new([92, 62, 28], [36, 24, 14], [238, 178, 112], [218, 148, 88]),
            // Midnight Indigo
            Palette::new([28, 36, 86], [12, 16, 40], [126, 164, 255], [100, 140, 245]),
        ];
        presets[(h as usize) % presets.len()]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f32,
    pub source: Source,
    pub palette: Palette,
    pub bpm: Option<u16>,
    pub local_path: Option<PathBuf>,
    pub uri: Option<String>,
    pub cover_url: Option<String>,
    pub liked: bool,
    pub demo_lyrics: Vec<LyricLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub source: Source,
    pub palette: Palette,
    pub track_ids: Vec<String>,
    pub kind: PlaylistKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistKind {
    Playlist,
    Album,
    Artist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_secs: f32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    LikedSongs,
    Recents,
    LocalFiles,
    Themes,
    Settings,
    NowPlaying,
    PlaylistDetail(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerLook {
    GlassCover,
    Vinyl,
    AmbientOrbs,
    LyricsSplit,
}

impl PlayerLook {
    pub fn all() -> &'static [PlayerLook] {
        &[
            PlayerLook::GlassCover,
            PlayerLook::Vinyl,
            PlayerLook::AmbientOrbs,
            PlayerLook::LyricsSplit,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            PlayerLook::GlassCover => "Glass Cover",
            PlayerLook::Vinyl => "Vinyl Turntable",
            PlayerLook::AmbientOrbs => "Ambient Orbs",
            PlayerLook::LyricsSplit => "Lyrics Split",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            PlayerLook::GlassCover => "Rounded cover with glowing ambient backdrop",
            PlayerLook::Vinyl => "Spinning vinyl record with animated tonearm",
            PlayerLook::AmbientOrbs => "Floating translucent orbs in cover colors",
            PlayerLook::LyricsSplit => "Cover controls paired with live synced lyrics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CinemaStyle {
    HighlightBlock,
    ChatBubbles,
    MinimalGlow,
}

impl CinemaStyle {
    pub fn all() -> &'static [CinemaStyle] {
        &[
            CinemaStyle::HighlightBlock,
            CinemaStyle::ChatBubbles,
            CinemaStyle::MinimalGlow,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            CinemaStyle::HighlightBlock => "Highlight Block",
            CinemaStyle::ChatBubbles => "Chat Bubbles",
            CinemaStyle::MinimalGlow => "Minimal Glow",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            CinemaStyle::HighlightBlock => "Clock, Playing Next queue & bold word blocks",
            CinemaStyle::ChatBubbles => "Warm ambient backdrop with lyric chat bubbles",
            CinemaStyle::MinimalGlow => "Distraction-free cover with glowing lyric line",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Playlists,
    Albums,
    Artists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeFilter {
    All,
    Spotify,
    YouTubeMusic,
    SoundCloud,
    Local,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub user_name: String,
    pub local_music_dirs: Vec<String>,
    pub spotify_client_id: String,
    pub spotify_redirect_uri: String,
    pub spotify_access_token: Option<String>,
    pub spotify_refresh_token: Option<String>,
    pub auto_spotify_desktop: bool,
    pub ytdlp_path: String,
    pub player_look: PlayerLook,
    pub cinema_style: CinemaStyle,
    pub afterglow_enabled: bool,
    pub glow_intensity: f32,
    pub volume: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            user_name: "Vizek".to_string(),
            local_music_dirs: Vec::new(),
            spotify_client_id: String::new(),
            spotify_redirect_uri: "http://127.0.0.1:8888/callback".to_string(),
            spotify_access_token: None,
            spotify_refresh_token: None,
            auto_spotify_desktop: true,
            ytdlp_path: "yt-dlp".to_string(),
            player_look: PlayerLook::GlassCover,
            cinema_style: CinemaStyle::HighlightBlock,
            afterglow_enabled: true,
            glow_intensity: 0.85,
            volume: 0.72,
        }
    }
}

#[derive(Debug)]
pub enum BgMessage {
    SearchResults {
        source: Source,
        #[allow(dead_code)]
        query: String,
        tracks: Result<Vec<Track>, String>,
    },
    LyricsLoaded {
        track_id: String,
        lyrics: Result<Vec<LyricLine>, String>,
    },
    LocalScanDone {
        dir: String,
        tracks: Vec<Track>,
    },
    SpotifyDesktopTrack(Option<(String, String)>),
    SpotifyTokenReady {
        access_token: String,
        refresh_token: Option<String>,
        display_name: Option<String>,
    },
    SpotifyError(String),
    SpotifyLibraryLoaded {
        tracks: Vec<Track>,
        playlists: Vec<Playlist>,
    },
    StreamResolved {
        #[allow(dead_code)]
        track_id: String,
        url: Result<String, String>,
    },
    CoverLoaded {
        track_id: String,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
        palette: Palette,
    },
    AudioBytesReady {
        #[allow(dead_code)]
        track_id: String,
        title: String,
        bytes: Result<Vec<u8>, String>,
    },
    YtDlpCheck(Result<String, String>),
}
