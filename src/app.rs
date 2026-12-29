use crate::audio::AudioEngine;
use crate::config;
use crate::demo;
use crate::lyrics::{self, active_lyric_progress};
use crate::models::{
    AppConfig, BgMessage, CinemaStyle, HomeFilter, LibraryFilter, LyricLine, Page, Palette,
    PlayerLook, Playlist, PlaylistKind, Source, Track, APP_NAME,
};
use crate::providers::{self, catalog, local, spotify, spotify_desktop::{self, DesktopMediaKey}, ytdlp};
use crate::theme::{
    self, format_time, glass_fill, glass_stroke, paint_ambient_bubbles, paint_cover_art,
    paint_glow_ring, paint_icon, paint_particles, paint_vinyl_turntable, text_muted,
    text_primary, thin_slider, with_alpha, AmbientBgCache, VecIcon,
};
use chrono::Local;
use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Rounding,
    ScrollArea, Sense, Stroke, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

pub struct LumaglowApp {
    config: AppConfig,
    audio: AudioEngine,
    tx: Sender<BgMessage>,
    rx: Receiver<BgMessage>,

    tracks: Vec<Track>,
    playlists: Vec<Playlist>,
    recent_ids: Vec<String>,
    queue: Vec<String>,
    current_track_id: Option<String>,
    is_playing: bool,
    shuffle: bool,
    repeat: bool,
    elapsed_secs: f32,
    last_frame: Instant,

    current_palette: Palette,
    bg_cache: AmbientBgCache,
    spotify_desktop_active: bool,
    page: Page,
    history: Vec<Page>,
    history_idx: usize,
    sidebar_open: bool,
    cinema_mode: bool,
    show_queue_drawer: bool,

    home_filter: HomeFilter,
    library_filter: LibraryFilter,
    search_query: String,
    search_results: Vec<Track>,
    searching: bool,
    library_search: String,

    lyrics_cache: HashMap<String, Vec<LyricLine>>,
    cover_textures: HashMap<String, egui::TextureHandle>,
    cover_requested: HashSet<String>,
    status_toast: Option<(String, f64)>,

    // Settings inputs
    local_dir_input: String,
    spotify_token_input: String,
    ytdlp_status: String,
}

impl LumaglowApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(text_primary());
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_stroke = Stroke::NONE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(0.0_f32, Color32::TRANSPARENT);
        visuals.window_fill = Color32::from_rgba_unmultiplied(18, 16, 30, 240);
        visuals.widgets.inactive.bg_fill = glass_fill(18);
        visuals.widgets.hovered.bg_fill = glass_fill(34);
        visuals.widgets.active.bg_fill = glass_fill(52);
        cc.egui_ctx.set_visuals(visuals);
        cc.egui_ctx.tessellation_options_mut(|opts| {
            opts.feathering = true;
            opts.feathering_size_in_pixels = 1.0;
        });

        let cfg = config::load_config();
        let audio = AudioEngine::new(cfg.volume);
        let (tx, rx) = mpsc::channel();

        let tracks = demo::demo_tracks();
        let playlists = demo::demo_playlists();
        let queue: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let first_id = tracks.first().map(|t| t.id.clone());
        let initial_palette = tracks
            .first()
            .map(|t| t.palette)
            .unwrap_or_else(|| Palette::new([48, 34, 96], [18, 16, 44], [170, 144, 255], [140, 108, 255]));
        let recent_ids: Vec<String> = tracks.iter().take(5).map(|t| t.id.clone()).collect();

        let mut app = Self {
            audio,
            tx,
            rx,
            tracks,
            playlists,
            recent_ids,
            queue,
            current_track_id: first_id,
            is_playing: true,
            shuffle: false,
            repeat: true,
            elapsed_secs: 42.0,
            last_frame: Instant::now(),
            current_palette: initial_palette,
            bg_cache: AmbientBgCache::default(),
            spotify_desktop_active: false,
            page: Page::Home,
            history: vec![Page::Home],
            history_idx: 0,
            sidebar_open: true,
            cinema_mode: false,
            show_queue_drawer: false,
            home_filter: HomeFilter::All,
            library_filter: LibraryFilter::All,
            search_query: String::new(),
            search_results: Vec::new(),
            searching: false,
            library_search: String::new(),
            lyrics_cache: HashMap::new(),
            cover_textures: HashMap::new(),
            cover_requested: HashSet::new(),
            status_toast: None,
            local_dir_input: cfg
                .local_music_dirs
                .first()
                .cloned()
                .unwrap_or_default(),
            spotify_token_input: cfg.spotify_access_token.clone().unwrap_or_default(),
            ytdlp_status: "Not checked".to_string(),
            config: cfg,
        };

        // Pre-scan configured local folders on startup.
        let dirs_to_scan = app.config.local_music_dirs.clone();
        for dir in dirs_to_scan {
            app.spawn_local_scan(dir);
        }

        // Check yt-dlp availability silently.
        let tx_c = app.tx.clone();
        let ytdlp_bin = app.config.ytdlp_path.clone();
        thread::spawn(move || {
            let _ = tx_c.send(BgMessage::YtDlpCheck(ytdlp::check_version(&ytdlp_bin)));
        });

        // Automatic zero-token Spotify Desktop watcher (Windows)
        if app.config.auto_spotify_desktop {
            let tx_s = app.tx.clone();
            thread::spawn(move || {
                let mut last: Option<(String, String)> = None;
                loop {
                    let current = spotify_desktop::poll_current_track().map(|s| (s.artist, s.title));
                    if current != last {
                        last = current.clone();
                        if tx_s.send(BgMessage::SpotifyDesktopTrack(current)).is_err() {
                            break;
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(1800));
                }
            });
        }

        app
    }

    fn current_track(&self) -> Option<&Track> {
        let id = self.current_track_id.as_deref()?;
        self.tracks
            .iter()
            .find(|t| t.id == id)
            .or_else(|| self.search_results.iter().find(|t| t.id == id))
    }

    fn current_lyrics(&self) -> Vec<LyricLine> {
        if let Some(track) = self.current_track() {
            if let Some(cached) = self.lyrics_cache.get(&track.id) {
                return cached.clone();
            }
            if !track.demo_lyrics.is_empty() {
                return track.demo_lyrics.clone();
            }
        }
        Vec::new()
    }

    fn set_toast(&mut self, msg: impl Into<String>, now: f64) {
        self.status_toast = Some((msg.into(), now + 3.5));
    }

    fn navigate(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.history.truncate(self.history_idx + 1);
        self.history.push(page.clone());
        self.history_idx = self.history.len() - 1;
        self.page = page;
        self.cinema_mode = false;
    }

    fn go_back(&mut self) {
        if self.history_idx > 0 {
            self.history_idx -= 1;
            self.page = self.history[self.history_idx].clone();
        }
    }

    fn go_forward(&mut self) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.page = self.history[self.history_idx].clone();
        }
    }

    fn play_track(&mut self, track_id: String, now: f64) {
        let maybe_track = self
            .tracks
            .iter()
            .find(|t| t.id == track_id)
            .or_else(|| self.search_results.iter().find(|t| t.id == track_id))
            .cloned();

        let Some(track) = maybe_track else {
            return;
        };

        if !self.tracks.iter().any(|t| t.id == track.id) {
            self.tracks.insert(0, track.clone());
        }

        self.current_track_id = Some(track.id.clone());
        self.elapsed_secs = 0.0;
        self.is_playing = true;

        self.recent_ids.retain(|id| id != &track.id);
        self.recent_ids.insert(0, track.id.clone());
        self.recent_ids.truncate(20);

        if let Some(path) = &track.local_path {
            match self.audio.play_file(path) {
                Ok(()) => self.set_toast(format!("Playing {}", track.title), now),
                Err(e) => self.set_toast(e, now),
            }
        } else if track.source == Source::Catalog {
            self.audio.stop();
            self.spotify_desktop_active = false;
            if let Some(url) = track.uri.clone() {
                let tx = self.tx.clone();
                let tid = track.id.clone();
                let title = track.title.clone();
                thread::spawn(move || {
                    let bytes = catalog::download_bytes(&url, 12 * 1024 * 1024);
                    let _ = tx.send(BgMessage::AudioBytesReady {
                        track_id: tid,
                        title,
                        bytes,
                    });
                });
                self.set_toast(format!("Loading audio for {}...", track.title), now);
            }
        } else if matches!(track.source, Source::YouTubeMusic | Source::SoundCloud) {
            self.audio.stop();
            if let Some(uri) = track.uri.clone() {
                let tx = self.tx.clone();
                let bin = self.config.ytdlp_path.clone();
                let tid = track.id.clone();
                thread::spawn(move || {
                    let res = ytdlp::resolve_stream_url(&bin, &uri);
                    let _ = tx.send(BgMessage::StreamResolved { track_id: tid, url: res });
                });
                self.set_toast(format!("Resolving {} stream...", track.source.label()), now);
            }
        } else {
            self.audio.stop();
        }

        // Fetch synced lyrics from LRCLIB if not cached yet.
        if !self.lyrics_cache.contains_key(&track.id) && track.demo_lyrics.is_empty() {
            let tx = self.tx.clone();
            let tid = track.id.clone();
            let artist = track.artist.clone();
            let title = track.title.clone();
            thread::spawn(move || {
                let res = lyrics::fetch_lyrics(&artist, &title);
                let _ = tx.send(BgMessage::LyricsLoaded {
                    track_id: tid,
                    lyrics: res,
                });
            });
        }
    }

    fn toggle_play(&mut self) {
        self.is_playing = !self.is_playing;
        if self.spotify_desktop_active {
            spotify_desktop::send_media_key(DesktopMediaKey::PlayPause);
            return;
        }
        if self.is_playing {
            self.audio.resume();
        } else {
            self.audio.pause();
        }
    }

    fn play_next(&mut self, now: f64) {
        if self.spotify_desktop_active {
            spotify_desktop::send_media_key(DesktopMediaKey::Next);
            self.set_toast("Skipped on Spotify Desktop", now);
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        let next_idx = if self.shuffle && self.queue.len() > 1 {
            ((now * 1000.0) as usize) % self.queue.len()
        } else if let Some(cur) = &self.current_track_id {
            self.queue
                .iter()
                .position(|id| id == cur)
                .map(|i| (i + 1) % self.queue.len())
                .unwrap_or(0)
        } else {
            0
        };
        let next_id = self.queue[next_idx].clone();
        self.play_track(next_id, now);
    }

    fn play_prev(&mut self, now: f64) {
        if self.spotify_desktop_active {
            spotify_desktop::send_media_key(DesktopMediaKey::Prev);
            self.set_toast("Previous track on Spotify Desktop", now);
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        let prev_idx = if let Some(cur) = &self.current_track_id {
            self.queue
                .iter()
                .position(|id| id == cur)
                .map(|i| if i == 0 { self.queue.len() - 1 } else { i - 1 })
                .unwrap_or(0)
        } else {
            0
        };
        let prev_id = self.queue[prev_idx].clone();
        self.play_track(prev_id, now);
    }

    fn toggle_like(&mut self, track_id: &str) {
        if let Some(t) = self.tracks.iter_mut().find(|t| t.id == track_id) {
            t.liked = !t.liked;
        }
        if let Some(t) = self.search_results.iter_mut().find(|t| t.id == track_id) {
            t.liked = !t.liked;
        }
    }

    fn trigger_search(&mut self, now: f64) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.navigate(Page::Search);
        self.search_results.clear();
        self.searching = true;

        // 1) Instant local/library match
        let ql = q.to_lowercase();
        let local_hits: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| {
                t.title.to_lowercase().contains(&ql)
                    || t.artist.to_lowercase().contains(&ql)
                    || t.album.to_lowercase().contains(&ql)
            })
            .cloned()
            .collect();
        self.search_results.extend(local_hits);

        // 2) Detect pasted link
        if let Some(src) = providers::detect_link_source(&q) {
            self.set_toast(format!("Detected {} link", src.label()), now);
        }

        // 3) Spotify Web API search if connected
        if let Some(token) = self.config.spotify_access_token.clone() {
            if !token.trim().is_empty() {
                let tx = self.tx.clone();
                let qq = q.clone();
                thread::spawn(move || {
                    let res = spotify::search_tracks(&token, &qq);
                    let _ = tx.send(BgMessage::SearchResults {
                        source: Source::Spotify,
                        query: qq,
                        tracks: res,
                    });
                });
            }
        }

        // 4) Always search free zero-setup public catalog (works with no token and no yt-dlp!)
        {
            let tx = self.tx.clone();
            let qq = q.clone();
            thread::spawn(move || {
                let res = catalog::search_public_catalog(&qq, 12);
                let _ = tx.send(BgMessage::SearchResults {
                    source: Source::Catalog,
                    query: qq,
                    tracks: res,
                });
            });
        }

        // 5) YouTube Music & SoundCloud via yt-dlp only if installed (no ugly "program not found" spam!)
        if self.ytdlp_status.starts_with("Installed") {
            for src in [Source::YouTubeMusic, Source::SoundCloud] {
                let tx = self.tx.clone();
                let bin = self.config.ytdlp_path.clone();
                let qq = q.clone();
                thread::spawn(move || {
                    let res = ytdlp::search(&bin, src, &qq, 8);
                    let _ = tx.send(BgMessage::SearchResults {
                        source: src,
                        query: qq,
                        tracks: res,
                    });
                });
            }
        }
    }

    fn spawn_local_scan(&mut self, dir: String) {
        if dir.trim().is_empty() {
            return;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tracks = local::scan_directory(&dir);
            let _ = tx.send(BgMessage::LocalScanDone { dir, tracks });
        });
    }

    fn request_cover_if_needed(&mut self, track: &Track) {
        if self.cover_textures.contains_key(&track.id) || self.cover_requested.contains(&track.id) {
            return;
        }
        let Some(url) = track.cover_url.clone() else {
            return;
        };
        if url.trim().is_empty() {
            return;
        }
        self.cover_requested.insert(track.id.clone());
        let tx = self.tx.clone();
        let tid = track.id.clone();
        thread::spawn(move || {
            if let Ok(bytes) = catalog::download_bytes(&url, 3 * 1024 * 1024) {
                if let Ok((width, height, rgba, palette)) = catalog::decode_cover_and_palette(&bytes) {
                    let _ = tx.send(BgMessage::CoverLoaded {
                        track_id: tid,
                        width,
                        height,
                        rgba,
                        palette,
                    });
                }
            }
        });
    }

    fn draw_track_cover(&self, painter: &egui::Painter, rect: Rect, track: &Track, rounding: f32) {
        if let Some(tex) = self.cover_textures.get(&track.id) {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.rect_stroke(
                rect,
                Rounding::same(rounding),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
            );
        } else {
            paint_cover_art(painter, rect, track, rounding);
        }
    }

    fn poll_messages(&mut self, ctx: &egui::Context, now: f64) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                BgMessage::SearchResults { source, tracks, .. } => {
                    self.searching = false;
                    match tracks {
                        Ok(list) => {
                            let count = list.len();
                            for t in list {
                                if !self.search_results.iter().any(|x| x.id == t.id) {
                                    self.search_results.push(t);
                                }
                            }
                            if count > 0 {
                                self.set_toast(format!("Loaded {count} results from {}", source.label()), now);
                            }
                        }
                        Err(e) => self.set_toast(format!("{}: {e}", source.label()), now),
                    }
                }
                BgMessage::LyricsLoaded { track_id, lyrics } => {
                    if let Ok(lines) = lyrics {
                        self.lyrics_cache.insert(track_id, lines);
                    }
                }
                BgMessage::LocalScanDone { dir, tracks } => {
                    let count = tracks.len();
                    for t in tracks {
                        if !self.tracks.iter().any(|x| x.id == t.id) {
                            self.queue.push(t.id.clone());
                            self.tracks.push(t);
                        }
                    }
                    self.set_toast(format!("Scanned {count} local tracks from {dir}"), now);
                }
                BgMessage::SpotifyDesktopTrack(maybe) => {
                    if let Some((artist, title)) = maybe {
                        let id = format!("spotify-desktop:{artist}-{title}");
                        if !self.tracks.iter().any(|t| t.id == id) {
                            self.tracks.insert(
                                0,
                                Track {
                                    palette: Palette::from_seed(&format!("{title}{artist}")),
                                    id: id.clone(),
                                    title: title.clone(),
                                    artist: artist.clone(),
                                    album: "Spotify Desktop".to_string(),
                                    duration_secs: 210.0,
                                    source: Source::Spotify,
                                    bpm: None,
                                    local_path: None,
                                    uri: None,
                                    cover_url: None,
                                    liked: false,
                                    demo_lyrics: Vec::new(),
                                },
                            );
                        }
                        self.spotify_desktop_active = true;
                        self.current_track_id = Some(id.clone());
                        self.elapsed_secs = 0.0;
                        self.is_playing = true;
                        self.set_toast(format!("Spotify Desktop: {artist} - {title}"), now);

                        if !self.lyrics_cache.contains_key(&id) {
                            let tx = self.tx.clone();
                            let tid = id.clone();
                            thread::spawn(move || {
                                let res = lyrics::fetch_lyrics(&artist, &title);
                                let _ = tx.send(BgMessage::LyricsLoaded {
                                    track_id: tid,
                                    lyrics: res,
                                });
                            });
                        }
                    } else {
                        self.spotify_desktop_active = false;
                    }
                }
                BgMessage::SpotifyTokenReady {
                    access_token,
                    refresh_token,
                    display_name,
                } => {
                    self.config.spotify_access_token = Some(access_token.clone());
                    if refresh_token.is_some() {
                        self.config.spotify_refresh_token = refresh_token;
                    }
                    if let Some(name) = display_name {
                        self.config.user_name = name;
                    }
                    let _ = config::save_config(&self.config);
                    self.set_toast("Spotify connected!", now);
                    let tx = self.tx.clone();
                    thread::spawn(move || match spotify::fetch_library(&access_token) {
                        Ok((tracks, playlists)) => {
                            let _ = tx.send(BgMessage::SpotifyLibraryLoaded { tracks, playlists });
                        }
                        Err(e) => {
                            let _ = tx.send(BgMessage::SpotifyError(e));
                        }
                    });
                }
                BgMessage::SpotifyError(e) => self.set_toast(format!("Spotify: {e}"), now),
                BgMessage::SpotifyLibraryLoaded { tracks, playlists } => {
                    let tc = tracks.len();
                    for t in tracks {
                        if !self.tracks.iter().any(|x| x.id == t.id) {
                            self.queue.push(t.id.clone());
                            self.tracks.push(t);
                        }
                    }
                    for p in playlists {
                        if !self.playlists.iter().any(|x| x.id == p.id) {
                            self.playlists.push(p);
                        }
                    }
                    self.set_toast(format!("Synced {tc} Spotify tracks"), now);
                }
                BgMessage::StreamResolved { track_id: _, url } => match url {
                    Ok(u) => self.set_toast(format!("Stream ready ({} chars)", u.len()), now),
                    Err(e) => self.set_toast(e, now),
                },
                BgMessage::CoverLoaded {
                    track_id,
                    width,
                    height,
                    rgba,
                    palette,
                } => {
                    let img = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                    let tex = ctx.load_texture(
                        format!("cover_{track_id}"),
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.cover_textures.insert(track_id.clone(), tex);
                    if let Some(t) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                        t.palette = palette;
                    }
                    if let Some(t) = self.search_results.iter_mut().find(|t| t.id == track_id) {
                        t.palette = palette;
                    }
                }
                BgMessage::AudioBytesReady {
                    track_id: _,
                    title,
                    bytes,
                } => match bytes {
                    Ok(data) => match self.audio.play_bytes(data) {
                        Ok(()) => {
                            self.is_playing = true;
                            self.elapsed_secs = 0.0;
                            self.set_toast(format!("Playing {title}"), now);
                        }
                        Err(e) => self.set_toast(e, now),
                    },
                    Err(e) => self.set_toast(format!("Audio error: {e}"), now),
                },
                BgMessage::YtDlpCheck(res) => {
                    self.ytdlp_status = match &res {
                        Ok(v) => format!("Installed (v{v})"),
                        Err(_) => "Not found — click 'Copy winget cmd' below to install".to_string(),
                    };
                    self.set_toast(
                        match res {
                            Ok(v) => format!("yt-dlp found (v{v})!"),
                            Err(_) => "yt-dlp not found — install with: winget install yt-dlp.yt-dlp".to_string(),
                        },
                        now,
                    );
                }
            }
        }
    }

    fn save_cfg(&self) {
        let _ = config::save_config(&self.config);
    }

    fn greeting() -> &'static str {
        let hour = Local::now().format("%H").to_string().parse::<u32>().unwrap_or(14);
        match hour {
            5..=11 => "Good morning",
            12..=17 => "Good afternoon",
            18..=22 => "Good evening",
            _ => "Good night",
        }
    }
}

impl eframe::App for LumaglowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();

        self.poll_messages(ctx, now);

        // Smoothly interpolate ambient palette towards current track cover colors.
        if let Some(target) = self.current_track().map(|t| t.palette) {
            self.current_palette = self.current_palette.lerp(&target, (dt * 2.5).clamp(0.0, 1.0));
        }

        // Advance playback timer smoothly.
        if self.is_playing {
            if let Some(dur) = self.current_track().map(|t| t.duration_secs) {
                self.elapsed_secs += dt;
                if self.elapsed_secs >= dur || self.audio.is_finished() {
                    if self.repeat {
                        self.play_next(now);
                    } else {
                        self.elapsed_secs = dur;
                        self.is_playing = false;
                    }
                }
            }
            // Fast 60 FPS only when an animated view is visible; lightweight 12 FPS on list views
            let animated_view = self.cinema_mode || self.page == Page::Home || self.page == Page::NowPlaying;
            let delay_ms = if animated_view { 33 } else { 120 };
            ctx.request_repaint_after(std::time::Duration::from_millis(delay_ms));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        // Fullscreen Cinema Mode shortcut (Esc to exit, Space play/pause).
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.cinema_mode {
            self.cinema_mode = false;
        }
        if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.toggle_play();
        }

        // Full-window cached GPU ambient background (1 textured quad per frame — 0 lag!)
        let screen_rect = ctx.screen_rect();
        let bg_painter = ctx.layer_painter(egui::LayerId::background());
        let glow_strength = if self.config.afterglow_enabled {
            self.config.glow_intensity
        } else {
            0.22
        };
        self.bg_cache.paint(ctx, &bg_painter, screen_rect, &self.current_palette, glow_strength);

        if self.cinema_mode {
            self.render_cinema_mode(ctx, screen_rect, now);
            return;
        }

        // Top Bar
        egui::TopBottomPanel::top("top_bar")
            .exact_height(56.0)
            .frame(Frame::none().inner_margin(Margin::symmetric(14.0, 8.0)))
            .show(ctx, |ui| self.render_top_bar(ui, now));

        // Left Glass Sidebar
        if self.sidebar_open {
            egui::SidePanel::left("sidebar")
                .exact_width(252.0)
                .resizable(false)
                .frame(
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(16, 16, 28, 128))
                        .stroke(glass_stroke(24))
                        .rounding(Rounding::same(16.0))
                        .inner_margin(Margin::same(12.0))
                        .outer_margin(Margin {
                            left: 10.0,
                            right: 6.0,
                            top: 2.0,
                            bottom: 10.0,
                        }),
                )
                .show(ctx, |ui| self.render_sidebar(ui, now));
        }

        // Optional Right Queue Drawer
        if self.show_queue_drawer {
            egui::SidePanel::right("queue_drawer")
                .exact_width(270.0)
                .resizable(false)
                .frame(
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(16, 16, 28, 145))
                        .stroke(glass_stroke(24))
                        .rounding(Rounding::same(16.0))
                        .inner_margin(Margin::same(12.0))
                        .outer_margin(Margin {
                            left: 6.0,
                            right: 10.0,
                            top: 2.0,
                            bottom: 10.0,
                        }),
                )
                .show(ctx, |ui| self.render_queue_drawer(ui, now));
        }

        // Floating Bottom Player Bar
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(96.0)
            .show_separator_line(false)
            .frame(Frame::none().inner_margin(Margin {
                left: 12.0,
                right: 12.0,
                top: 4.0,
                bottom: 10.0,
            }))
            .show(ctx, |ui| self.render_bottom_bar(ui, now));

        // Central Main Canvas
        egui::CentralPanel::default()
            .frame(Frame::none().inner_margin(Margin {
                left: 12.0,
                right: 14.0,
                top: 4.0,
                bottom: 4.0,
            }))
            .show(ctx, |ui| {
                match self.page.clone() {
                    Page::Home => self.render_home(ui, now),
                    Page::Search => self.render_search(ui, now),
                    Page::LikedSongs => self.render_track_list_page(ui, "Liked Songs", "Your favorite tracks across every source", true, false, now),
                    Page::Recents => self.render_track_list_page(ui, "Recents", "Recently played tracks", false, true, now),
                    Page::LocalFiles => self.render_local_files(ui, now),
                    Page::Themes => self.render_themes(ui),
                    Page::Settings => self.render_settings(ui, now),
                    Page::NowPlaying => self.render_now_playing(ui, now),
                    Page::PlaylistDetail(pid) => self.render_playlist_detail(ui, &pid, now),
                }
            });

        // Subtle status toast (horizontal pill above bottom player bar)
        if let Some((msg, expires)) = &self.status_toast {
            if now < *expires {
                let short_msg: String = if msg.chars().count() > 96 {
                    format!("{}...", msg.chars().take(93).collect::<String>())
                } else {
                    msg.clone()
                };
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -108.0))
                    .show(ctx, |ui| {
                        Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(18, 18, 30, 232))
                            .stroke(glass_stroke(40))
                            .rounding(Rounding::same(16.0))
                            .inner_margin(Margin::symmetric(16.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_max_width((screen_rect.width() - 80.0).clamp(240.0, 560.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(short_msg).size(12.5).color(text_primary()),
                                    )
                                    .wrap(),
                                );
                            });
                    });
            } else {
                self.status_toast = None;
            }
        }
    }
}

impl LumaglowApp {
    fn render_top_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.horizontal_centered(|ui| {
            // Left controls: Sidebar toggle, Back, Forward
            if icon_pill_btn(ui, VecIcon::Sidebar, 34.0, text_primary()).clicked() {
                self.sidebar_open = !self.sidebar_open;
            }
            if icon_pill_btn(ui, VecIcon::ChevronLeft, 32.0, text_primary()).clicked() {
                self.go_back();
            }
            if icon_pill_btn(ui, VecIcon::ChevronRight, 32.0, text_primary()).clicked() {
                self.go_forward();
            }

            ui.add_space(28.0);

            // Home circular button
            let home_active = self.page == Page::Home;
            if accent_icon_circle_btn(
                ui,
                VecIcon::Home,
                36.0,
                if home_active { self.current_palette.accent_c() } else { glass_fill(28) },
                if home_active { Color32::from_rgb(16, 14, 28) } else { text_primary() },
            )
            .clicked()
            {
                self.navigate(Page::Home);
            }

            ui.add_space(8.0);

            // Centered translucent pill search bar
            let avail = (ui.available_width() - 96.0).clamp(240.0, 520.0);
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(16, 16, 28, 128))
                .stroke(glass_stroke(34))
                .rounding(Rounding::same(20.0))
                .inner_margin(Margin::symmetric(14.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(avail);
                    ui.horizontal(|ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui.painter(), VecIcon::Search, icon_rect.center(), 15.0, text_muted());
                        let te = egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Search songs, artists, or paste a link...")
                            .frame(false)
                            .desired_width(avail - 34.0)
                            .font(FontId::proportional(13.5));
                        let resp = ui.add(te);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.trigger_search(now);
                        }
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let connected = self.config.spotify_access_token.is_some();
                let badge = if connected {
                    self.config.user_name.chars().next().unwrap_or('U').to_string()
                } else {
                    "U".to_string()
                };
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                ui.painter().circle_filled(rect.center(), 17.0, with_alpha(self.current_palette.accent_c(), 220));
                ui.painter().circle_stroke(rect.center(), 17.0, glass_stroke(70));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    badge,
                    FontId::proportional(14.0),
                    Color32::from_rgb(16, 14, 28),
                );
                if resp.on_hover_text("Account & Settings").clicked() {
                    self.navigate(Page::Settings);
                }

                // Cinema quick trigger
                if icon_pill_btn(ui, VecIcon::Sparkle, 32.0, text_primary())
                    .on_hover_text("Cinema Mode (Fullscreen)")
                    .clicked()
                {
                    self.cinema_mode = true;
                }
            });
        });
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui, now: f64) {
        let nav_items = [
            (VecIcon::Search, "Search", Page::Search, text_muted()),
            (VecIcon::Heart, "Liked Songs", Page::LikedSongs, Color32::from_rgb(248, 122, 180)),
            (VecIcon::Clock, "Recents", Page::Recents, text_muted()),
            (VecIcon::Folder, "Local files", Page::LocalFiles, text_muted()),
            (VecIcon::Palette, "Themes", Page::Themes, text_muted()),
        ];

        for (icon, label, target, icon_color) in nav_items {
            let active = self.page == target;
            if sidebar_nav_row(ui, icon, label, active, icon_color).clicked() {
                self.navigate(target);
            }
            ui.add_space(2.0);
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("Library").strong().size(13.5).color(text_primary()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_pill_btn(ui, VecIcon::Plus, 24.0, text_muted())
                    .on_hover_text("Scan local folder")
                    .clicked()
                {
                    self.navigate(Page::Settings);
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (lbl, f) in [
                ("All", LibraryFilter::All),
                ("Playlists", LibraryFilter::Playlists),
                ("Albums", LibraryFilter::Albums),
                ("Artists", LibraryFilter::Artists),
            ] {
                let sel = self.library_filter == f;
                if filter_chip(ui, lbl, sel).clicked() {
                    self.library_filter = f;
                }
            }
        });

        ui.add_space(8.0);
        Frame::none()
            .fill(glass_fill(16))
            .stroke(glass_stroke(24))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(10.0, 5.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::TextEdit::singleline(&mut self.library_search)
                        .hint_text("Filter library...")
                        .frame(false)
                        .desired_width(ui.available_width())
                        .font(FontId::proportional(12.0)),
                );
            });
        ui.add_space(8.0);

        let bottom_reserve = 38.0;
        let list_h = (ui.available_height() - bottom_reserve).max(60.0);
        ScrollArea::vertical()
            .id_salt("sidebar_lib")
            .max_height(list_h)
            .show(ui, |ui| {
                let filter_q = self.library_search.to_lowercase();
                let playlists = self.playlists.clone();
                for pl in playlists {
                    match self.library_filter {
                        LibraryFilter::Playlists if pl.kind != PlaylistKind::Playlist => continue,
                        LibraryFilter::Albums if pl.kind != PlaylistKind::Album => continue,
                        LibraryFilter::Artists if pl.kind != PlaylistKind::Artist => continue,
                        _ => {}
                    }
                    if !filter_q.is_empty() && !pl.name.to_lowercase().contains(&filter_q) {
                        continue;
                    }
                    let is_active = self.page == Page::PlaylistDetail(pl.id.clone());
                    let bg = if is_active { glass_fill(34) } else { Color32::TRANSPARENT };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                    let hover = resp.hovered();
                    if is_active || hover {
                        ui.painter().rect_filled(
                            rect,
                            Rounding::same(10.0),
                            if is_active { bg } else { glass_fill(18) },
                        );
                    }
                    let art_rect = Rect::from_min_size(rect.left_top() + Vec2::new(5.0, 5.0), Vec2::splat(38.0));
                    if let Some(first_tid) = pl.track_ids.first() {
                        if let Some(t) = self.tracks.iter().find(|x| &x.id == first_tid) {
                            paint_cover_art(ui.painter(), art_rect, t, 8.0);
                        }
                    } else {
                        ui.painter().rect_filled(art_rect, Rounding::same(8.0), pl.palette.primary_c());
                    }

                    let tx = art_rect.right() + 10.0;
                    ui.painter().text(
                        Pos2::new(tx, rect.top() + 15.0),
                        egui::Align2::LEFT_CENTER,
                        &pl.name,
                        FontId::proportional(12.8),
                        if is_active { Color32::WHITE } else { text_primary() },
                    );
                    ui.painter().text(
                        Pos2::new(tx, rect.top() + 32.0),
                        egui::Align2::LEFT_CENTER,
                        &pl.subtitle,
                        FontId::proportional(11.0),
                        text_muted(),
                    );
                    if resp.clicked() {
                        if let Some(first_tid) = pl.track_ids.first().cloned() {
                            if is_active {
                                self.play_track(first_tid, now);
                            } else {
                                self.navigate(Page::PlaylistDetail(pl.id.clone()));
                            }
                        } else {
                            self.navigate(Page::PlaylistDetail(pl.id.clone()));
                        }
                    }
                }
            });

        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            let active = self.page == Page::Settings;
            if sidebar_nav_row(ui, VecIcon::Settings, "Settings", active, text_muted()).clicked() {
                self.navigate(Page::Settings);
            }
        });
    }

    fn render_home(&mut self, ui: &mut egui::Ui, now: f64) {
        ScrollArea::vertical().id_salt("home_scroll").show(ui, |ui| {
            // Hero Banner Card (matching Overglow screenshot #1)
            let hero_h = 196.0;
            let hero_w = ui.available_width();
            let (hero_rect, _) = ui.allocate_exact_size(Vec2::new(hero_w, hero_h), Sense::hover());

            // Hero glass backdrop
            let p = ui.painter();
            p.rect_filled(hero_rect, Rounding::same(20.0), with_alpha(self.current_palette.primary_c(), 150));
            theme::paint_soft_orb(
                p,
                Pos2::new(hero_rect.right() - 125.0, hero_rect.center().y),
                160.0,
                self.current_palette.glow_c(),
                75,
            );
            p.rect_stroke(hero_rect, Rounding::same(20.0), glass_stroke(38));

            let current_opt = self.current_track().cloned();
            if let Some(ref track) = current_opt {
                // Signature glowing organic ring on the right side of Hero
                let ring_center = Pos2::new(hero_rect.right() - 115.0, hero_rect.center().y);
                paint_glow_ring(
                    p,
                    ring_center,
                    66.0,
                    &self.current_palette,
                    now,
                    self.is_playing,
                    Some(track),
                );
            }

            // Hero text & action pills on the left
            let mut hero_ui = ui.new_child(
                egui::UiBuilder::new().max_rect(hero_rect.shrink2(Vec2::new(28.0, 24.0))),
            );
            hero_ui.label(
                RichText::new(format!("{}, {}", Self::greeting(), self.config.user_name))
                    .size(30.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            hero_ui.add_space(6.0);
            if let Some(ref track) = current_opt {
                hero_ui.label(RichText::new(&track.title).size(17.0).strong().color(text_primary()));
                hero_ui.label(
                    RichText::new(format!("{}  •  {}", track.artist, track.source.label()))
                        .size(13.0)
                        .color(text_muted()),
                );
            }
            hero_ui.add_space(16.0);
            hero_ui.horizontal(|ui| {
                let accent = self.current_palette.accent_c();
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if self.is_playing { "  Pause  " } else { "  Play  " })
                                .strong()
                                .size(13.5)
                                .color(Color32::from_rgb(16, 14, 28)),
                        )
                        .fill(accent)
                        .rounding(Rounding::same(18.0))
                        .min_size(Vec2::new(92.0, 34.0)),
                    )
                    .clicked()
                {
                    self.toggle_play();
                }

                if ui
                    .add(
                        egui::Button::new(RichText::new("Surprise me").size(13.0).color(text_primary()))
                            .fill(glass_fill(26))
                            .stroke(glass_stroke(36))
                            .rounding(Rounding::same(18.0))
                            .min_size(Vec2::new(104.0, 34.0)),
                    )
                    .clicked()
                {
                    if !self.tracks.is_empty() {
                        let idx = ((now * 100.0) as usize) % self.tracks.len();
                        let id = self.tracks[idx].id.clone();
                        self.play_track(id, now);
                    }
                }

                if let Some(ref track) = current_opt {
                    let liked = track.liked;
                    if icon_pill_btn(
                        ui,
                        if liked { VecIcon::Heart } else { VecIcon::HeartOutline },
                        34.0,
                        if liked { Color32::from_rgb(248, 122, 180) } else { text_primary() },
                    )
                    .clicked()
                    {
                        self.toggle_like(&track.id);
                    }
                }

                let ag_on = self.config.afterglow_enabled;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if ag_on { "Afterglow ON" } else { "Afterglow OFF" })
                                .size(12.5)
                                .color(if ag_on { Color32::WHITE } else { text_muted() }),
                        )
                        .fill(if ag_on { with_alpha(self.current_palette.accent_c(), 72) } else { glass_fill(20) })
                        .stroke(glass_stroke(38))
                        .rounding(Rounding::same(18.0))
                        .min_size(Vec2::new(108.0, 34.0)),
                    )
                    .clicked()
                {
                    self.config.afterglow_enabled = !self.config.afterglow_enabled;
                    self.save_cfg();
                }
            });

            ui.add_space(14.0);

            // Source filter pills
            ui.horizontal(|ui| {
                for (lbl, f) in [
                    ("All", HomeFilter::All),
                    ("Spotify", HomeFilter::Spotify),
                    ("YT Music", HomeFilter::YouTubeMusic),
                    ("SoundCloud", HomeFilter::SoundCloud),
                    ("Local", HomeFilter::Local),
                ] {
                    if filter_chip(ui, lbl, self.home_filter == f).clicked() {
                        self.home_filter = f;
                    }
                }
            });

            ui.add_space(12.0);

            // Filtered tracks
            let filtered: Vec<Track> = self
                .tracks
                .iter()
                .filter(|t| match self.home_filter {
                    HomeFilter::All => true,
                    HomeFilter::Spotify => t.source == Source::Spotify,
                    HomeFilter::YouTubeMusic => t.source == Source::YouTubeMusic,
                    HomeFilter::SoundCloud => t.source == Source::SoundCloud,
                    HomeFilter::Local => t.source == Source::Local,
                })
                .cloned()
                .collect();

            // 2-column horizontal quick-access glass cards
            let cols = 2;
            let gap = 10.0;
            let card_w = (ui.available_width() - gap) / cols as f32;
            let card_h = 58.0;
            for chunk in filtered.chunks(cols) {
                ui.horizontal(|ui| {
                    for track in chunk {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let is_cur = self.current_track_id.as_deref() == Some(&track.id);
                        let bg = if is_cur {
                            with_alpha(track.palette.accent_c(), 46)
                        } else if resp.hovered() {
                            glass_fill(34)
                        } else {
                            glass_fill(18)
                        };
                        ui.painter().rect_filled(rect, Rounding::same(12.0), bg);
                        ui.painter().rect_stroke(rect, Rounding::same(12.0), glass_stroke(28));

                        let art = Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 6.0), Vec2::splat(46.0));
                        paint_cover_art(ui.painter(), art, track, 8.0);

                        let tx = art.right() + 12.0;
                        ui.painter().text(
                            Pos2::new(tx, rect.top() + 20.0),
                            egui::Align2::LEFT_CENTER,
                            &track.title,
                            FontId::proportional(13.5),
                            if is_cur { self.current_palette.accent_c() } else { text_primary() },
                        );
                        ui.painter().text(
                            Pos2::new(tx, rect.top() + 38.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{} • {}", track.artist, track.source.label()),
                            FontId::proportional(11.5),
                            text_muted(),
                        );

                        // Subtle source dot
                        ui.painter().circle_filled(
                            Pos2::new(rect.right() - 16.0, rect.center().y),
                            3.5,
                            track.source.badge_color(),
                        );

                        if resp.clicked() {
                            self.play_track(track.id.clone(), now);
                        }
                    }
                });
                ui.add_space(6.0);
            }

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Made for you").size(19.0).strong().color(text_primary()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(RichText::new("Open player").color(text_muted()).size(12.5)).clicked() {
                        self.navigate(Page::NowPlaying);
                    }
                });
            });
            ui.add_space(8.0);

            ScrollArea::horizontal().id_salt("made_for_you").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for track in filtered.iter().take(6) {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(152.0, 198.0), Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            Rounding::same(14.0),
                            if resp.hovered() { glass_fill(30) } else { glass_fill(16) },
                        );
                        ui.painter().rect_stroke(rect, Rounding::same(14.0), glass_stroke(24));
                        let art = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 10.0), Vec2::splat(132.0));
                        paint_cover_art(ui.painter(), art, track, 10.0);
                        ui.painter().text(
                            Pos2::new(rect.left() + 12.0, art.bottom() + 18.0),
                            egui::Align2::LEFT_CENTER,
                            &track.title,
                            FontId::proportional(13.0),
                            text_primary(),
                        );
                        ui.painter().text(
                            Pos2::new(rect.left() + 12.0, art.bottom() + 36.0),
                            egui::Align2::LEFT_CENTER,
                            &track.artist,
                            FontId::proportional(11.5),
                            text_muted(),
                        );
                        if resp.clicked() {
                            self.play_track(track.id.clone(), now);
                            self.navigate(Page::NowPlaying);
                        }
                        ui.add_space(8.0);
                    }
                });
            });
        });
    }

    fn render_now_playing(&mut self, ui: &mut egui::Ui, now: f64) {
        let Some(track) = self.current_track().cloned() else {
            ui.centered_and_justified(|ui| {
                ui.label("Select a track to play.");
            });
            return;
        };

        let full_rect = ui.available_rect_before_wrap();
        if self.config.player_look == PlayerLook::AmbientOrbs {
            paint_ambient_bubbles(ui.painter(), full_rect, &self.current_palette, now, self.is_playing);
        }

        // Top mini-header: "From <Album>" + look switcher
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("From {}", track.album)).size(12.5).color(text_muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if filter_chip(ui, "Cinema", false).clicked() {
                    self.cinema_mode = true;
                }
                for look in PlayerLook::all().iter().rev() {
                    if filter_chip(ui, look.label(), self.config.player_look == *look).clicked() {
                        self.config.player_look = *look;
                        self.save_cfg();
                    }
                }
            });
        });

        ui.add_space(18.0);
        let center_h = (ui.available_height() - 12.0).max(260.0);

        match self.config.player_look {
            PlayerLook::GlassCover | PlayerLook::AmbientOrbs => {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), center_h),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add_space((ui.available_width() * 0.08).max(10.0));
                        let cover_size = (center_h * 0.72).clamp(210.0, 320.0);
                        let (art_rect, _) = ui.allocate_exact_size(Vec2::splat(cover_size), Sense::hover());
                        theme::paint_soft_orb(ui.painter(), art_rect.center(), cover_size * 0.78, self.current_palette.glow_c(), 55);
                        paint_cover_art(ui.painter(), art_rect, &track, 20.0);

                        ui.add_space(44.0);
                        self.render_player_controls_block(ui, &track, 320.0, now);
                    },
                );
            }
            PlayerLook::Vinyl => {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), center_h),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add_space((ui.available_width() * 0.08).max(10.0));
                        let disc_size = (center_h * 0.78).clamp(220.0, 340.0);
                        let (disc_rect, _) = ui.allocate_exact_size(Vec2::new(disc_size + 40.0, disc_size), Sense::hover());
                        let center = Pos2::new(disc_rect.left() + disc_size * 0.5, disc_rect.center().y);
                        paint_vinyl_turntable(ui.painter(), center, disc_size * 0.48, &track, now, self.is_playing);

                        ui.add_space(34.0);
                        self.render_player_controls_block(ui, &track, 320.0, now);
                    },
                );
            }
            PlayerLook::LyricsSplit => {
                let lyrics_lines = self.current_lyrics();
                let (active_idx, line_progress) = active_lyric_progress(&lyrics_lines, self.elapsed_secs);
                let avail_w = ui.available_width();

                ui.allocate_ui_with_layout(
                    Vec2::new(avail_w, center_h),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((avail_w * 0.40).clamp(230.0, 340.0));
                            let cover_size = (center_h * 0.54).clamp(170.0, 260.0);
                            let (art_rect, _) = ui.allocate_exact_size(Vec2::splat(cover_size), Sense::hover());
                            paint_cover_art(ui.painter(), art_rect, &track, 18.0);
                            ui.add_space(16.0);
                            self.render_player_controls_block(ui, &track, cover_size, now);
                        });

                        ui.add_space(28.0);

                        ScrollArea::vertical().id_salt("lyrics_split").show(ui, |ui| {
                            if lyrics_lines.is_empty() {
                                ui.label(RichText::new("No synced lyrics found for this track.").color(text_muted()));
                            } else {
                                for (i, line) in lyrics_lines.iter().enumerate() {
                                    let is_active = i == active_idx;
                                    if is_active {
                                        render_word_by_word_line(
                                            ui,
                                            &line.text,
                                            line_progress,
                                            24.0,
                                            Color32::WHITE,
                                            Color32::from_rgba_unmultiplied(235, 235, 250, 130),
                                            None,
                                        );
                                    } else {
                                        let alpha = if i.abs_diff(active_idx) == 1 { 125 } else { 75 };
                                        ui.label(
                                            RichText::new(&line.text)
                                                .size(20.0)
                                                .color(Color32::from_rgba_unmultiplied(235, 240, 255, alpha)),
                                        );
                                    }
                                    ui.add_space(12.0);
                                }
                            }
                        });
                    },
                );
            }
        }
    }

    fn render_player_controls_block(&mut self, ui: &mut egui::Ui, track: &Track, width: f32, now: f64) {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&track.title).size(24.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new(&track.artist).size(14.5).color(text_muted()));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_pill_btn(
                        ui,
                        if track.liked { VecIcon::Heart } else { VecIcon::HeartOutline },
                        32.0,
                        if track.liked { Color32::from_rgb(248, 122, 180) } else { text_primary() },
                    )
                    .clicked()
                    {
                        self.toggle_like(&track.id);
                    }
                });
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format_time(self.elapsed_secs)).size(11.0).color(text_muted()));
                let mut pos = self.elapsed_secs;
                let slider_w = (width - 80.0).max(120.0);
                if thin_slider(ui, &mut pos, 0.0..=track.duration_secs.max(1.0), slider_w, Color32::WHITE) {
                    self.elapsed_secs = pos;
                }
                ui.label(RichText::new(format_time(track.duration_secs)).size(11.0).color(text_muted()));
            });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let sh_col = if self.shuffle { self.current_palette.accent_c() } else { text_muted() };
                if icon_pill_btn(ui, VecIcon::Shuffle, 30.0, sh_col).clicked() {
                    self.shuffle = !self.shuffle;
                }
                if icon_pill_btn(ui, VecIcon::Prev, 32.0, text_primary()).clicked() {
                    self.play_prev(now);
                }
                if accent_icon_circle_btn(
                    ui,
                    if self.is_playing { VecIcon::Pause } else { VecIcon::Play },
                    48.0,
                    self.current_palette.accent_c(),
                    Color32::from_rgb(16, 14, 28),
                )
                .clicked()
                {
                    self.toggle_play();
                }
                if icon_pill_btn(ui, VecIcon::Next, 32.0, text_primary()).clicked() {
                    self.play_next(now);
                }
                let rp_col = if self.repeat { self.current_palette.accent_c() } else { text_muted() };
                if icon_pill_btn(ui, VecIcon::Repeat, 30.0, rp_col).clicked() {
                    self.repeat = !self.repeat;
                }
            });

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let (vr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(ui.painter(), VecIcon::Volume, vr.center(), 15.0, text_muted());
                let mut vol = self.config.volume;
                if thin_slider(ui, &mut vol, 0.0..=1.0, (width * 0.45).max(90.0), Color32::WHITE) {
                    self.config.volume = vol;
                    self.audio.set_volume(vol);
                    self.save_cfg();
                }
            });
        });
    }

    fn render_cinema_mode(&mut self, ctx: &egui::Context, screen_rect: Rect, now: f64) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        paint_particles(&painter, screen_rect, self.current_palette.glow_c(), now);

        let Some(track) = self.current_track().cloned() else {
            self.cinema_mode = false;
            return;
        };
        let lyrics_lines = self.current_lyrics();
        let (active_idx, line_progress) = active_lyric_progress(&lyrics_lines, self.elapsed_secs);

        egui::CentralPanel::default()
            .frame(Frame::none().inner_margin(Margin::same(32.0)))
            .show(ctx, |ui| {
                // Exit & style switcher bar
                ui.horizontal(|ui| {
                    if icon_pill_btn(ui, VecIcon::Close, 28.0, text_primary())
                        .on_hover_text("Exit Cinema (Esc)")
                        .clicked()
                    {
                        self.cinema_mode = false;
                    }
                    if filter_chip(ui, "Exit Cinema (Esc)", false).clicked() {
                        self.cinema_mode = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for st in CinemaStyle::all().iter().rev() {
                            if filter_chip(ui, st.label(), self.config.cinema_style == *st).clicked() {
                                self.config.cinema_style = *st;
                                self.save_cfg();
                            }
                        }
                    });
                });

                match self.config.cinema_style {
                    CinemaStyle::HighlightBlock => {
                        // Clock at top center (matching Overglow screenshot #3)
                        let dt_now = Local::now();
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(dt_now.format("%B %d").to_string()).size(12.5).color(text_muted()));
                            ui.label(
                                RichText::new(dt_now.format("%H:%M").to_string())
                                    .size(48.0)
                                    .strong()
                                    .color(Color32::from_rgba_unmultiplied(245, 245, 255, 230)),
                            );
                        });
                        ui.add_space(20.0);

                        ui.horizontal_centered(|ui| {
                            // Left: Playing next mini queue
                            ui.vertical(|ui| {
                                ui.set_width(210.0);
                                ui.label(RichText::new("Playing next").size(13.0).strong().color(text_primary()));
                                ui.add_space(8.0);
                                for t in self.tracks.iter().take(6).cloned().collect::<Vec<_>>() {
                                    let active = self.current_track_id.as_deref() == Some(&t.id);
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(200.0, 46.0), Sense::click());
                                    if active {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(10.0),
                                            with_alpha(self.current_palette.accent_c(), 68),
                                        );
                                        ui.painter().rect_stroke(rect, Rounding::same(10.0), glass_stroke(50));
                                    }
                                    let art = Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 6.0), Vec2::splat(34.0));
                                    paint_cover_art(ui.painter(), art, &t, 7.0);
                                    ui.painter().text(Pos2::new(art.right() + 10.0, rect.top() + 16.0), egui::Align2::LEFT_CENTER, &t.title, FontId::proportional(12.0), text_primary());
                                    ui.painter().text(Pos2::new(art.right() + 10.0, rect.top() + 31.0), egui::Align2::LEFT_CENTER, &t.artist, FontId::proportional(10.5), text_muted());
                                    if resp.clicked() {
                                        self.play_track(t.id, now);
                                    }
                                    ui.add_space(4.0);
                                }
                            });

                            ui.add_space(28.0);

                            // Center: Big album art card
                            let cover_sz = 270.0;
                            let (art_rect, _) = ui.allocate_exact_size(Vec2::splat(cover_sz), Sense::hover());
                            paint_cover_art(ui.painter(), art_rect, &track, 18.0);
                            ui.painter().text(
                                Pos2::new(art_rect.left() + 16.0, art_rect.bottom() - 36.0),
                                egui::Align2::LEFT_CENTER,
                                &track.title,
                                FontId::proportional(18.0),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                Pos2::new(art_rect.left() + 16.0, art_rect.bottom() - 16.0),
                                egui::Align2::LEFT_CENTER,
                                &track.artist,
                                FontId::proportional(12.5),
                                Color32::from_rgba_unmultiplied(245, 245, 255, 210),
                            );

                            ui.add_space(36.0);

                            // Right: Bold uppercase word-by-word highlight blocks
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 16.0).max(260.0));
                                if active_idx > 0 {
                                    ui.label(
                                        RichText::new(&lyrics_lines[active_idx - 1].text)
                                            .size(16.0)
                                            .color(text_muted()),
                                    );
                                    ui.add_space(8.0);
                                }
                                if let Some(active) = lyrics_lines.get(active_idx) {
                                    render_word_by_word_line(
                                        ui,
                                        &active.text.to_uppercase(),
                                        line_progress,
                                        34.0,
                                        Color32::WHITE,
                                        Color32::from_rgba_unmultiplied(230, 230, 245, 130),
                                        Some(self.current_palette.accent_c()),
                                    );
                                }
                                if let Some(next) = lyrics_lines.get(active_idx + 1) {
                                    ui.add_space(12.0);
                                    ui.label(RichText::new(&next.text).size(16.0).color(text_muted()));
                                }
                            });
                        });
                    }
                    CinemaStyle::ChatBubbles => {
                        // Warm chat bubbles style (matching Overglow screenshot #4)
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            let (art, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                            paint_cover_art(ui.painter(), art, &track, 22.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&track.title).strong().size(15.0).color(Color32::WHITE));
                                ui.label(RichText::new(&track.artist).size(12.5).color(text_muted()));
                            });
                        });

                        ui.add_space(40.0);
                        if active_idx > 0 {
                            Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(36, 36, 44, 215))
                                .rounding(Rounding::same(18.0))
                                .inner_margin(Margin::symmetric(20.0, 14.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&lyrics_lines[active_idx - 1].text)
                                            .size(20.0)
                                            .color(Color32::from_rgb(236, 236, 244)),
                                    );
                                });
                            ui.add_space(34.0);
                        }

                        if let Some(active) = lyrics_lines.get(active_idx) {
                            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                Frame::none()
                                    .fill(with_alpha(self.current_palette.accent_c(), 135))
                                    .stroke(glass_stroke(40))
                                    .rounding(Rounding::same(22.0))
                                    .inner_margin(Margin::symmetric(26.0, 18.0))
                                    .show(ui, |ui| {
                                        ui.set_max_width(480.0);
                                        render_word_by_word_line(
                                            ui,
                                            &active.text,
                                            line_progress,
                                            30.0,
                                            Color32::WHITE,
                                            Color32::from_rgba_unmultiplied(245, 245, 255, 165),
                                            None,
                                        );
                                    });
                            });
                        }

                        ui.add_space(32.0);
                        // Animated typing indicator bubble
                        let dots = match ((now * 3.0) as usize) % 3 {
                            0 => "•  ·  ·",
                            1 => "·  •  ·",
                            _ => "·  ·  •",
                        };
                        Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(36, 36, 44, 215))
                            .rounding(Rounding::same(14.0))
                            .inner_margin(Margin::symmetric(16.0, 10.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(dots).size(20.0).color(Color32::WHITE));
                            });
                    }
                    CinemaStyle::MinimalGlow => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            let cover_sz = 260.0;
                            let (art, _) = ui.allocate_exact_size(Vec2::splat(cover_sz), Sense::hover());
                            theme::paint_soft_orb(ui.painter(), art.center(), cover_sz * 0.9, self.current_palette.glow_c(), 70);
                            paint_cover_art(ui.painter(), art, &track, 22.0);
                            ui.add_space(22.0);
                            ui.label(RichText::new(&track.title).size(28.0).strong().color(Color32::WHITE));
                            ui.label(RichText::new(&track.artist).size(15.0).color(text_muted()));
                            ui.add_space(24.0);
                            if let Some(active) = lyrics_lines.get(active_idx) {
                                ui.label(
                                    RichText::new(&active.text)
                                        .size(26.0)
                                        .strong()
                                        .color(self.current_palette.accent_c()),
                                );
                            }
                        });
                    }
                }
            });
    }

    fn render_bottom_bar(&mut self, ui: &mut egui::Ui, now: f64) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };

        Frame::none()
            .fill(Color32::from_rgba_unmultiplied(14, 14, 26, 205))
            .stroke(glass_stroke(34))
            .rounding(Rounding::same(22.0))
            .inner_margin(Margin::symmetric(16.0, 8.0))
            .show(ui, |ui| {
                let inner_w = ui.available_width();
                let inner_h = ui.available_height();
                let left_w = (inner_w * 0.27).clamp(210.0, 290.0);
                let right_w = (inner_w * 0.24).clamp(200.0, 260.0);
                let center_w = (inner_w - left_w - right_w - 16.0).max(240.0);

                ui.horizontal_centered(|ui| {
                    // LEFT: album art + title/artist + heart
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, inner_h),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (art_rect, art_resp) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
                            self.request_cover_if_needed(&track);
                            self.draw_track_cover(ui.painter(), art_rect, &track, 10.0);
                            if art_resp.on_hover_text("Open Now Playing").clicked() {
                                self.navigate(Page::NowPlaying);
                            }

                            ui.add_space(6.0);
                            let info_w = (left_w - 98.0).max(90.0);
                            ui.vertical(|ui| {
                                ui.set_width(info_w);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&track.title).strong().size(13.5).color(Color32::WHITE),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(&track.artist).size(11.5).color(text_muted()))
                                            .truncate(),
                                    );
                                    if let Some(bpm) = track.bpm {
                                        ui.label(RichText::new(format!("{bpm} BPM")).size(10.0).color(text_muted()));
                                    }
                                });
                            });

                            if icon_pill_btn(
                                ui,
                                if track.liked { VecIcon::Heart } else { VecIcon::HeartOutline },
                                28.0,
                                if track.liked { Color32::from_rgb(248, 122, 180) } else { text_primary() },
                            )
                            .clicked()
                            {
                                self.toggle_like(&track.id);
                            }
                        },
                    );

                    // CENTER: transport buttons strictly centered above the seek bar
                    ui.allocate_ui_with_layout(
                        Vec2::new(center_w, inner_h),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 2.0);
                            let btns_w = 26.0 + 8.0 + 28.0 + 8.0 + 36.0 + 8.0 + 28.0 + 8.0 + 26.0;
                            ui.horizontal(|ui| {
                                ui.add_space(((center_w - btns_w) * 0.5).max(0.0));
                                let sh_col = if self.shuffle { self.current_palette.accent_c() } else { text_muted() };
                                if icon_pill_btn(ui, VecIcon::Shuffle, 26.0, sh_col).clicked() {
                                    self.shuffle = !self.shuffle;
                                }
                                if icon_pill_btn(ui, VecIcon::Prev, 28.0, text_primary()).clicked() {
                                    self.play_prev(now);
                                }
                                if accent_icon_circle_btn(
                                    ui,
                                    if self.is_playing { VecIcon::Pause } else { VecIcon::Play },
                                    36.0,
                                    self.current_palette.accent_c(),
                                    Color32::from_rgb(16, 14, 28),
                                )
                                .clicked()
                                {
                                    self.toggle_play();
                                }
                                if icon_pill_btn(ui, VecIcon::Next, 28.0, text_primary()).clicked() {
                                    self.play_next(now);
                                }
                                let rp_col = if self.repeat { self.current_palette.accent_c() } else { text_muted() };
                                if icon_pill_btn(ui, VecIcon::Repeat, 26.0, rp_col).clicked() {
                                    self.repeat = !self.repeat;
                                }
                            });

                            let bar_w = (center_w * 0.90).clamp(180.0, 440.0);
                            let time_w = 32.0;
                            let slider_w = (bar_w - time_w * 2.0 - 16.0).max(80.0);
                            ui.horizontal(|ui| {
                                ui.add_space(((center_w - bar_w) * 0.5).max(0.0));
                                ui.add_sized(
                                    [time_w, 14.0],
                                    egui::Label::new(RichText::new(format_time(self.elapsed_secs)).size(10.5).color(text_muted())),
                                );
                                let mut pos = self.elapsed_secs;
                                if thin_slider(ui, &mut pos, 0.0..=track.duration_secs.max(1.0), slider_w, Color32::WHITE) {
                                    self.elapsed_secs = pos;
                                }
                                ui.add_sized(
                                    [time_w, 14.0],
                                    egui::Label::new(RichText::new(format_time(track.duration_secs)).size(10.5).color(text_muted())),
                                );
                            });
                        },
                    );

                    // RIGHT: glow ring + cinema + lyrics + queue + volume
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, inner_h),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            let mut vol = self.config.volume;
                            if thin_slider(ui, &mut vol, 0.0..=1.0, 68.0, Color32::WHITE) {
                                self.config.volume = vol;
                                self.audio.set_volume(vol);
                                self.save_cfg();
                            }
                            let (vr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_icon(ui.painter(), VecIcon::Volume, vr.center(), 14.0, text_muted());
                            if icon_pill_btn(ui, VecIcon::Queue, 26.0, text_primary()).on_hover_text("Queue").clicked() {
                                self.show_queue_drawer = !self.show_queue_drawer;
                            }
                            if icon_pill_btn(ui, VecIcon::Mic, 26.0, text_primary()).on_hover_text("Lyrics Split").clicked() {
                                self.config.player_look = PlayerLook::LyricsSplit;
                                self.navigate(Page::NowPlaying);
                            }
                            if icon_pill_btn(ui, VecIcon::Sparkle, 26.0, text_primary()).on_hover_text("Cinema Mode").clicked() {
                                self.cinema_mode = true;
                            }
                            let (ring_rect, ring_resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                            paint_glow_ring(ui.painter(), ring_rect.center(), 10.0, &self.current_palette, now, self.is_playing, None);
                            if ring_resp.on_hover_text("Now Playing").clicked() {
                                self.navigate(Page::NowPlaying);
                            }
                        },
                    );
                });
            });
    }

    fn render_queue_drawer(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.label(RichText::new("Playing Next").strong().size(15.0).color(text_primary()));
        ui.add_space(8.0);
        ScrollArea::vertical().id_salt("queue_scroll").show(ui, |ui| {
            let queue = self.queue.clone();
            for tid in queue {
                let Some(t) = self.tracks.iter().find(|x| x.id == tid).cloned() else {
                    continue;
                };
                let active = self.current_track_id.as_deref() == Some(&t.id);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                if active || resp.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(10.0),
                        if active { with_alpha(self.current_palette.accent_c(), 46) } else { glass_fill(18) },
                    );
                }
                let art = Rect::from_min_size(rect.left_top() + Vec2::new(6.0, 6.0), Vec2::splat(36.0));
                paint_cover_art(ui.painter(), art, &t, 7.0);
                ui.painter().text(Pos2::new(art.right() + 10.0, rect.top() + 16.0), egui::Align2::LEFT_CENTER, &t.title, FontId::proportional(12.5), if active { self.current_palette.accent_c() } else { text_primary() });
                ui.painter().text(Pos2::new(art.right() + 10.0, rect.top() + 32.0), egui::Align2::LEFT_CENTER, format!("{} • {}", t.artist, t.source.label()), FontId::proportional(10.8), text_muted());
                if resp.clicked() {
                    self.play_track(t.id, now);
                }
            }
        });
    }

    fn render_search(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.heading(RichText::new("Unified Search").size(26.0).strong().color(Color32::WHITE));
        ui.label(
            RichText::new("Search Local files, free Music Catalog, Spotify, YouTube Music & SoundCloud.")
                .size(13.0)
                .color(text_muted()),
        );
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let bar_w = (ui.available_width() - 122.0).max(220.0);
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(16, 16, 28, 148))
                .stroke(glass_stroke(36))
                .rounding(Rounding::same(18.0))
                .inner_margin(Margin::symmetric(14.0, 7.0))
                .show(ui, |ui| {
                    ui.set_width(bar_w);
                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui.painter(), VecIcon::Search, ir.center(), 15.0, text_muted());
                        let te = egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Type a song, artist, or paste a Spotify / YT / SoundCloud link...")
                            .frame(false)
                            .desired_width(bar_w - 30.0)
                            .font(FontId::proportional(13.5));
                        let resp = ui.add(te);
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            self.trigger_search(now);
                        }
                    });
                });

            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Search")
                            .strong()
                            .size(13.5)
                            .color(Color32::from_rgb(16, 14, 28)),
                    )
                    .fill(self.current_palette.accent_c())
                    .rounding(Rounding::same(18.0))
                    .min_size(Vec2::new(88.0, 34.0)),
                )
                .clicked()
            {
                self.trigger_search(now);
            }
        });
        ui.add_space(14.0);

        if self.searching {
            ui.label(RichText::new("Searching...").color(text_muted()));
        }

        let results = self.search_results.clone();
        if results.is_empty() && !self.searching {
            ui.label(
                RichText::new("Type any song or artist above and press Enter — works immediately with zero setup!")
                    .color(text_muted()),
            );
            return;
        }

        ScrollArea::vertical().id_salt("search_results").show(ui, |ui| {
            for t in results {
                self.render_track_row(ui, &t, now);
            }
        });
    }

    fn render_track_list_page(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        subtitle: &str,
        liked_only: bool,
        recents_only: bool,
        now: f64,
    ) {
        ui.heading(RichText::new(title).size(26.0).color(Color32::WHITE));
        ui.label(RichText::new(subtitle).size(13.0).color(text_muted()));
        ui.add_space(14.0);

        let list: Vec<Track> = if liked_only {
            self.tracks.iter().filter(|t| t.liked).cloned().collect()
        } else if recents_only {
            self.recent_ids
                .iter()
                .filter_map(|id| self.tracks.iter().find(|t| &t.id == id).cloned())
                .collect()
        } else {
            self.tracks.clone()
        };

        ScrollArea::vertical().id_salt(title).show(ui, |ui| {
            for t in list {
                self.render_track_row(ui, &t, now);
            }
        });
    }

    fn render_local_files(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Local files").size(26.0).color(Color32::WHITE));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Add / Scan Folder").clicked() {
                    self.navigate(Page::Settings);
                }
            });
        });
        ui.label(RichText::new("Direct native MP3 / FLAC / OGG / WAV / M4A playback via rodio + symphonia.").size(13.0).color(text_muted()));
        ui.add_space(12.0);
        let list: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| t.source == Source::Local)
            .cloned()
            .collect();
        ScrollArea::vertical().id_salt("local_files").show(ui, |ui| {
            for t in list {
                self.render_track_row(ui, &t, now);
            }
        });
    }

    fn render_playlist_detail(&mut self, ui: &mut egui::Ui, pid: &str, now: f64) {
        let Some(pl) = self.playlists.iter().find(|p| p.id == pid).cloned() else {
            ui.label("Playlist not found.");
            return;
        };
        ui.heading(RichText::new(&pl.name).size(26.0).color(Color32::WHITE));
        ui.label(RichText::new(&pl.subtitle).size(13.0).color(text_muted()));
        ui.add_space(12.0);
        let list: Vec<Track> = pl
            .track_ids
            .iter()
            .filter_map(|id| self.tracks.iter().find(|t| &t.id == id).cloned())
            .collect();
        ScrollArea::vertical().id_salt("playlist_detail").show(ui, |ui| {
            for t in list {
                self.render_track_row(ui, &t, now);
            }
        });
    }

    fn render_themes(&mut self, ui: &mut egui::Ui) {
        ui.heading(RichText::new("Themes & Player Looks").size(26.0).color(Color32::WHITE));
        ui.label(RichText::new("Customize your Now Playing aesthetic and fullscreen Cinema Mode style.").size(13.0).color(text_muted()));
        ui.add_space(16.0);

        ui.label(RichText::new("Player Looks").strong().size(16.0).color(text_primary()));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for look in PlayerLook::all() {
                let sel = self.config.player_look == *look;
                Frame::none()
                    .fill(if sel { with_alpha(self.current_palette.accent_c(), 58) } else { glass_fill(18) })
                    .stroke(if sel { Stroke::new(1.5_f32, self.current_palette.accent_c()) } else { glass_stroke(28) })
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width(205.0);
                        ui.label(RichText::new(look.label()).strong().size(14.0).color(Color32::WHITE));
                        ui.label(RichText::new(look.desc()).size(11.5).color(text_muted()));
                        ui.add_space(8.0);
                        if ui.button(if sel { "Active" } else { "Select" }).clicked() {
                            self.config.player_look = *look;
                            self.save_cfg();
                            self.navigate(Page::NowPlaying);
                        }
                    });
            }
        });

        ui.add_space(20.0);
        ui.label(RichText::new("Cinema Styles").strong().size(16.0).color(text_primary()));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for st in CinemaStyle::all() {
                let sel = self.config.cinema_style == *st;
                Frame::none()
                    .fill(if sel { with_alpha(self.current_palette.accent_c(), 58) } else { glass_fill(18) })
                    .stroke(if sel { Stroke::new(1.5_f32, self.current_palette.accent_c()) } else { glass_stroke(28) })
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width(205.0);
                        ui.label(RichText::new(st.label()).strong().size(14.0).color(Color32::WHITE));
                        ui.label(RichText::new(st.desc()).size(11.5).color(text_muted()));
                        ui.add_space(8.0);
                        if ui.button("Preview Cinema").clicked() {
                            self.config.cinema_style = *st;
                            self.save_cfg();
                            self.cinema_mode = true;
                        }
                    });
            }
        });

        ui.add_space(20.0);
        ui.label(RichText::new("Ambient Glow Intensity").strong().size(15.0).color(text_primary()));
        let mut g = self.config.glow_intensity;
        if thin_slider(ui, &mut g, 0.0..=1.2, 260.0, self.current_palette.accent_c()) {
            self.config.glow_intensity = g;
            self.save_cfg();
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
            ui.heading(RichText::new("Settings").size(26.0).color(Color32::WHITE));
            ui.label(RichText::new(format!("{APP_NAME} — 100% open source, zero telemetry, zero WebView.")).size(13.0).color(text_muted()));
            ui.add_space(16.0);

            // Profile
            settings_card(ui, "Profile", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Display Name:");
                    Frame::none()
                        .fill(glass_fill(16))
                        .stroke(glass_stroke(28))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
                            if ui.add(egui::TextEdit::singleline(&mut self.config.user_name).frame(false).desired_width(220.0)).changed() {
                                self.save_cfg();
                            }
                        });
                });
            });

            ui.add_space(12.0);

            // Spotify Auto-Sync (Zero Token!)
            settings_card(ui, "Spotify Desktop (Automatic — No Token Needed)", |ui| {
                let status_txt = if self.spotify_desktop_active {
                    "Active: reading live track & controlling installed Spotify Desktop"
                } else if self.config.auto_spotify_desktop {
                    "Watching: open Spotify Desktop and play a song to sync automatically"
                } else {
                    "Disabled"
                };
                ui.label(
                    RichText::new(status_txt)
                        .size(12.5)
                        .color(if self.spotify_desktop_active {
                            Color32::from_rgb(30, 215, 96)
                        } else {
                            text_muted()
                        }),
                );
                if ui
                    .checkbox(
                        &mut self.config.auto_spotify_desktop,
                        "Auto-connect to installed Spotify Desktop (Windows media keys)",
                    )
                    .changed()
                {
                    self.save_cfg();
                }

                ui.add_space(6.0);
                ui.collapsing("Advanced: Spotify Web API (optional)", |ui| {
                    ui.label(
                        RichText::new("Only needed if you want to import playlists/search from Spotify Web API.")
                            .size(11.5)
                            .color(text_muted()),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Client ID:");
                        ui.add(egui::TextEdit::singleline(&mut self.config.spotify_client_id).desired_width(260.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Access Token:");
                        ui.add(egui::TextEdit::singleline(&mut self.spotify_token_input).password(true).desired_width(260.0));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Copy Auth URL").clicked() {
                            let url = spotify::build_auth_url(
                                &self.config.spotify_client_id,
                                &self.config.spotify_redirect_uri,
                                "lumaglow",
                            );
                            ui.output_mut(|o| o.copied_text = url);
                            self.set_toast("Spotify OAuth URL copied to clipboard", now);
                        }
                        if ui.button("Connect & Sync Library").clicked() {
                            let tok = self.spotify_token_input.trim().to_string();
                            if tok.is_empty() {
                                self.set_toast("Please paste a Spotify access token first", now);
                            } else {
                                let tx = self.tx.clone();
                                thread::spawn(move || {
                                    let name = spotify::fetch_display_name(&tok).ok();
                                    let _ = tx.send(BgMessage::SpotifyTokenReady {
                                        access_token: tok,
                                        refresh_token: None,
                                        display_name: name,
                                    });
                                });
                            }
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // YouTube Music & SoundCloud
            settings_card(ui, "YouTube Music & SoundCloud (yt-dlp)", |ui| {
                ui.label(RichText::new(format!("Status: {}", self.ytdlp_status)).size(12.5).color(text_primary()));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("yt-dlp binary:");
                    Frame::none()
                        .fill(glass_fill(16))
                        .stroke(glass_stroke(28))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.ytdlp_path)
                                    .frame(false)
                                    .desired_width(220.0),
                            );
                        });
                    if ui.button("Check").clicked() {
                        self.ytdlp_status = "Checking...".to_string();
                        self.set_toast("Checking for yt-dlp...", now);
                        let tx = self.tx.clone();
                        let bin = self.config.ytdlp_path.clone();
                        thread::spawn(move || {
                            let _ = tx.send(BgMessage::YtDlpCheck(ytdlp::check_version(&bin)));
                        });
                        self.save_cfg();
                    }
                    if ui.button("Copy winget cmd").clicked() {
                        ui.output_mut(|o| o.copied_text = "winget install yt-dlp.yt-dlp".to_string());
                        self.set_toast("Copied: winget install yt-dlp.yt-dlp", now);
                    }
                });
            });

            ui.add_space(12.0);

            // Local Music Folders
            settings_card(ui, "Local Music Folders", |ui| {
                ui.horizontal(|ui| {
                    Frame::none()
                        .fill(glass_fill(16))
                        .stroke(glass_stroke(28))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::symmetric(10.0, 5.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.local_dir_input)
                                    .hint_text("C:\\Users\\You\\Music")
                                    .frame(false)
                                    .desired_width(280.0),
                            );
                        });
                    if ui.button("Scan Folder").clicked() {
                        let d = self.local_dir_input.trim().to_string();
                        if !d.is_empty() {
                            if !self.config.local_music_dirs.contains(&d) {
                                self.config.local_music_dirs.push(d.clone());
                                self.save_cfg();
                            }
                            self.spawn_local_scan(d);
                        }
                    }
                });
                for d in &self.config.local_music_dirs {
                    ui.label(RichText::new(format!("• {d}")).size(12.0).color(text_muted()));
                }
            });

            ui.add_space(12.0);
            settings_card(ui, "Runtime", |ui| {
                ui.label(
                    RichText::new(format!(
                        "Audio engine: {} | Config: {}",
                        if AudioEngine::audio_enabled_build() { "rodio + symphonia (active)" } else { "headless stub" },
                        config::config_path().display()
                    ))
                    .size(12.0)
                    .color(text_muted()),
                );
            });
        });
    }

    fn render_track_row(&mut self, ui: &mut egui::Ui, track: &Track, now: f64) {
        let is_cur = self.current_track_id.as_deref() == Some(&track.id);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
        if is_cur || resp.hovered() {
            ui.painter().rect_filled(
                rect,
                Rounding::same(12.0),
                if is_cur {
                    Color32::from_rgba_unmultiplied(24, 20, 44, 175)
                } else {
                    Color32::from_rgba_unmultiplied(20, 20, 34, 120)
                },
            );
            ui.painter().rect_stroke(
                rect,
                Rounding::same(12.0),
                if is_cur {
                    Stroke::new(1.0_f32, with_alpha(track.palette.accent_c(), 130))
                } else {
                    glass_stroke(24)
                },
            );
        }
        self.request_cover_if_needed(track);
        let art = Rect::from_min_size(rect.left_top() + Vec2::new(8.0, 8.0), Vec2::splat(40.0));
        self.draw_track_cover(ui.painter(), art, track, 8.0);
        ui.painter().text(
            Pos2::new(art.right() + 12.0, rect.top() + 20.0),
            egui::Align2::LEFT_CENTER,
            &track.title,
            FontId::proportional(13.8),
            Color32::WHITE,
        );
        ui.painter().text(
            Pos2::new(art.right() + 12.0, rect.top() + 38.0),
            egui::Align2::LEFT_CENTER,
            format!("{}  •  {}", track.artist, track.album),
            FontId::proportional(11.5),
            text_muted(),
        );

        // Dark translucent pill badge for source readability over any ambient glow
        let badge_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 108.0, rect.center().y),
            Vec2::new(78.0, 22.0),
        );
        ui.painter().rect_filled(
            badge_rect,
            Rounding::same(11.0),
            Color32::from_rgba_unmultiplied(12, 12, 22, 185),
        );
        ui.painter().rect_stroke(
            badge_rect,
            Rounding::same(11.0),
            Stroke::new(1.0_f32, with_alpha(track.source.badge_color(), 110)),
        );
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            track.source.label(),
            FontId::proportional(10.8),
            track.source.badge_color(),
        );

        ui.painter().text(
            Pos2::new(rect.right() - 18.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format_time(track.duration_secs),
            FontId::proportional(11.8),
            Color32::from_rgba_unmultiplied(235, 235, 250, 215),
        );
        if resp.clicked() {
            self.play_track(track.id.clone(), now);
        }
    }
}

fn sidebar_nav_row(ui: &mut egui::Ui, icon: VecIcon, label: &str, active: bool, icon_color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    if active || resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(10.0),
            if active { glass_fill(36) } else { glass_fill(18) },
        );
    }
    let ic = Pos2::new(rect.left() + 18.0, rect.center().y);
    paint_icon(
        ui.painter(),
        icon,
        ic,
        15.0,
        if active && icon != VecIcon::Heart { Color32::WHITE } else { icon_color },
    );
    ui.painter().text(
        Pos2::new(rect.left() + 36.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.2),
        if active { Color32::WHITE } else { text_primary() },
    );
    resp
}

fn icon_pill_btn(ui: &mut egui::Ui, icon: VecIcon, size: f32, fg: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let bg = if resp.hovered() { glass_fill(44) } else { glass_fill(22) };
    ui.painter().circle_filled(rect.center(), size * 0.5, bg);
    ui.painter().circle_stroke(rect.center(), size * 0.5, glass_stroke(30));
    paint_icon(ui.painter(), icon, rect.center(), size * 0.48, fg);
    resp
}

fn accent_icon_circle_btn(ui: &mut egui::Ui, icon: VecIcon, size: f32, fill: Color32, fg: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let f = if resp.hovered() {
        Color32::from_rgb(
            fill.r().saturating_add(16),
            fill.g().saturating_add(16),
            fill.b().saturating_add(16),
        )
    } else {
        fill
    };
    ui.painter().circle_filled(rect.center(), size * 0.5, f);
    paint_icon(ui.painter(), icon, rect.center(), size * 0.44, fg);
    resp
}

fn filter_chip(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(12.0)
                .strong()
                .color(if active { Color32::from_rgb(16, 14, 28) } else { text_primary() }),
        )
        .fill(if active { Color32::WHITE } else { glass_fill(24) })
        .stroke(if active { Stroke::NONE } else { glass_stroke(28) })
        .rounding(Rounding::same(14.0))
        .min_size(Vec2::new(0.0, 26.0)),
    )
}

fn settings_card(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(Color32::from_rgba_unmultiplied(16, 15, 28, 178))
        .stroke(glass_stroke(28))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(15.0).color(Color32::WHITE));
            ui.add_space(6.0);
            add_contents(ui);
        });
}

fn render_word_by_word_line(
    ui: &mut egui::Ui,
    text: &str,
    progress: f32,
    font_size: f32,
    active_col: Color32,
    dim_col: Color32,
    highlight_bg: Option<Color32>,
) {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    let active_words = ((progress * words.len() as f32).ceil() as usize).clamp(1, words.len());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (i, w) in words.iter().enumerate() {
            let lit = i < active_words;
            if lit {
                if let Some(bg) = highlight_bg {
                    Frame::none()
                        .fill(bg)
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(*w).size(font_size).strong().color(active_col));
                        });
                } else {
                    ui.label(RichText::new(*w).size(font_size).strong().color(active_col));
                }
            } else {
                ui.label(RichText::new(*w).size(font_size).strong().color(dim_col));
            }
        }
    });
}
