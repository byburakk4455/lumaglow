use crate::models::{Palette, Source, Track};
use std::fs;
use std::path::{Path, PathBuf};

const SUPPORTED_EXTS: &[&str] = &["mp3", "flac", "ogg", "wav", "m4a", "aac"];

/// Recursively scan a folder for supported audio files.
pub fn scan_directory(dir: &str) -> Vec<Track> {
    let root = PathBuf::from(dir);
    let mut out = Vec::new();
    visit(&root, &mut out, 0);
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

fn visit(path: &Path, out: &mut Vec<Track>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            visit(&p, out, depth + 1);
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            if SUPPORTED_EXTS.contains(&ext.to_ascii_lowercase().as_str()) {
                if let Some(track) = track_from_path(&p) {
                    out.push(track);
                }
            }
        }
    }
}

fn track_from_path(path: &Path) -> Option<Track> {
    let stem = path.file_stem()?.to_str()?.trim();
    let (artist, title) = if let Some((a, t)) = stem.split_once(" - ") {
        (a.trim().to_string(), t.trim().to_string())
    } else {
        ("Local Artist".to_string(), stem.to_string())
    };
    let album = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Local Files")
        .to_string();

    let id = format!("local:{}", path.display());
    Some(Track {
        palette: Palette::from_seed(&id),
        id,
        title,
        artist,
        album,
        duration_secs: 210.0,
        source: Source::Local,
        bpm: None,
        local_path: Some(path.to_path_buf()),
        uri: None,
        cover_url: None,
        liked: false,
        demo_lyrics: Vec::new(),
    })
}
