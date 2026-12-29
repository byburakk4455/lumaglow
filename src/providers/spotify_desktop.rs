//! Automatic zero-token integration with the installed Spotify desktop app on Windows.
//! Reads the active track directly from Spotify's window title (`Artist - Title`) and
//! controls playback via native Windows media keys (`user32.dll`).
//! On non-Windows platforms this compiles as a harmless stub.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopMediaKey {
    PlayPause,
    Next,
    Prev,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyDesktopState {
    pub artist: String,
    pub title: String,
}

/// Poll the local Spotify desktop application for the currently playing track.
/// Returns `Some(SpotifyDesktopState)` only when Spotify is open and actively playing a track.
#[cfg(target_os = "windows")]
pub fn poll_current_track() -> Option<SpotifyDesktopState> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    type Bool = i32;
    type Hwnd = isize;
    type Lparam = isize;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(
            cb: extern "system" fn(Hwnd, Lparam) -> Bool,
            lparam: Lparam,
        ) -> Bool;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max_count: i32) -> i32;
        fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max_count: i32) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> Bool;
    }

    struct SearchCtx {
        found: Option<String>,
    }

    extern "system" fn enum_cb(hwnd: Hwnd, lparam: Lparam) -> Bool {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut cls_buf = [0u16; 128];
            let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if cls_len <= 0 {
                return 1;
            }
            let cls = OsString::from_wide(&cls_buf[..cls_len as usize])
                .to_string_lossy()
                .to_string();
            // Spotify Desktop on Windows uses Chromium window class "Chrome_WidgetWin_1" or "Chrome_WidgetWin_0"
            if !cls.starts_with("Chrome_WidgetWin_") {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 || len > 512 {
                return 1;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return 1;
            }
            let title = OsString::from_wide(&buf[..copied as usize])
                .to_string_lossy()
                .trim()
                .to_string();

            // Check if this window looks like Spotify's "Artist - Song" title and not a browser tab
            if title.contains(" - ")
                && !title.ends_with("Google Chrome")
                && !title.ends_with("Microsoft Edge")
                && !title.ends_with("Brave")
                && !title.ends_with("Firefox")
                && !title.ends_with("Discord")
                && !title.ends_with("Visual Studio Code")
                && !title.starts_with("Spotify")
            {
                let ctx = &mut *(lparam as *mut SearchCtx);
                ctx.found = Some(title);
                return 0; // stop enumeration
            }
            1
        }
    }

    let mut ctx = SearchCtx { found: None };
    unsafe {
        EnumWindows(enum_cb, &mut ctx as *mut SearchCtx as Lparam);
    }

    let raw = ctx.found?;
    parse_spotify_title(&raw)
}

#[cfg(not(target_os = "windows"))]
pub fn poll_current_track() -> Option<SpotifyDesktopState> {
    None
}

/// Send a native Windows media key to control the installed Spotify desktop app.
#[cfg(target_os = "windows")]
pub fn send_media_key(key: DesktopMediaKey) {
    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
    }

    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const VK_MEDIA_NEXT_TRACK: u8 = 0xB0;
    const VK_MEDIA_PREV_TRACK: u8 = 0xB1;
    const VK_MEDIA_PLAY_PAUSE: u8 = 0xB3;

    let vk = match key {
        DesktopMediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        DesktopMediaKey::Next => VK_MEDIA_NEXT_TRACK,
        DesktopMediaKey::Prev => VK_MEDIA_PREV_TRACK,
    };

    unsafe {
        keybd_event(vk, 0, KEYEVENTF_EXTENDEDKEY, 0);
        keybd_event(vk, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn send_media_key(_key: DesktopMediaKey) {}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn parse_spotify_title(title: &str) -> Option<SpotifyDesktopState> {
    let trimmed = title.trim();
    if trimmed.is_empty()
        || trimmed == "Spotify"
        || trimmed == "Spotify Free"
        || trimmed == "Spotify Premium"
        || trimmed == "Advertisement"
    {
        return None;
    }
    let (artist, song) = trimmed.split_once(" - ")?;
    let artist = artist.trim();
    let song = song.trim();
    if artist.is_empty() || song.is_empty() {
        return None;
    }
    Some(SpotifyDesktopState {
        artist: artist.to_string(),
        title: song.to_string(),
    })
}
