use std::path::Path;

#[cfg(feature = "audio")]
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
#[cfg(feature = "audio")]
use std::fs::File;
#[cfg(feature = "audio")]
use std::io::BufReader;

/// Lightweight audio playback engine backed by `rodio` + `symphonia`.
/// Compiles as a clean timer-backed stub when built with `--no-default-features`
/// (useful on headless Linux servers without ALSA dev headers).
pub struct AudioEngine {
    #[cfg(feature = "audio")]
    _stream: Option<OutputStream>,
    #[cfg(feature = "audio")]
    handle: Option<OutputStreamHandle>,
    #[cfg(feature = "audio")]
    sink: Option<Sink>,
    playing_real_file: bool,
    volume: f32,
}

impl AudioEngine {
    pub fn new(volume: f32) -> Self {
        #[cfg(feature = "audio")]
        {
            let (stream, handle) = match OutputStream::try_default() {
                Ok((s, h)) => (Some(s), Some(h)),
                Err(_) => (None, None),
            };
            Self {
                _stream: stream,
                handle,
                sink: None,
                playing_real_file: false,
                volume: volume.clamp(0.0, 1.0),
            }
        }
        #[cfg(not(feature = "audio"))]
        {
            Self {
                playing_real_file: false,
                volume: volume.clamp(0.0, 1.0),
            }
        }
    }

    pub fn play_file(&mut self, path: &Path) -> Result<(), String> {
        #[cfg(feature = "audio")]
        {
            self.stop();
            let handle = self
                .handle
                .as_ref()
                .ok_or_else(|| "No audio output device available".to_string())?;
            let file = File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
            let source = Decoder::new(BufReader::new(file))
                .map_err(|e| format!("Unsupported or corrupt audio file: {e}"))?;
            let sink = Sink::try_new(handle).map_err(|e| format!("Audio sink error: {e}"))?;
            sink.set_volume(self.volume);
            sink.append(source);
            self.sink = Some(sink);
            self.playing_real_file = true;
            Ok(())
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = path;
            self.playing_real_file = false;
            Err("Built without 'audio' feature (enable default features on Windows)".to_string())
        }
    }

    pub fn play_bytes(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        #[cfg(feature = "audio")]
        {
            self.stop();
            let handle = self
                .handle
                .as_ref()
                .ok_or_else(|| "No audio output device available".to_string())?;
            let cursor = std::io::Cursor::new(bytes);
            let source = Decoder::new(cursor)
                .map_err(|e| format!("Audio decode error: {e}"))?;
            let sink = Sink::try_new(handle).map_err(|e| format!("Audio sink error: {e}"))?;
            sink.set_volume(self.volume);
            sink.append(source);
            self.sink = Some(sink);
            self.playing_real_file = true;
            Ok(())
        }
        #[cfg(not(feature = "audio"))]
        {
            let _ = bytes;
            self.playing_real_file = false;
            Err("Built without 'audio' feature".to_string())
        }
    }

    pub fn pause(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(sink) = &self.sink {
            sink.pause();
        }
    }

    pub fn resume(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(sink) = &self.sink {
            sink.play();
        }
    }

    pub fn stop(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.playing_real_file = false;
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        #[cfg(feature = "audio")]
        if let Some(sink) = &self.sink {
            sink.set_volume(self.volume);
        }
    }

    pub fn is_finished(&self) -> bool {
        #[cfg(feature = "audio")]
        if self.playing_real_file {
            return self.sink.as_ref().map(|s| s.empty()).unwrap_or(true);
        }
        false
    }

    #[allow(dead_code)]
    pub fn is_real_playback(&self) -> bool {
        self.playing_real_file
    }

    #[allow(dead_code)]
    pub fn audio_enabled_build() -> bool {
        cfg!(feature = "audio")
    }
}
