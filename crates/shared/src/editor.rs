use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VideoEncoderChoice {
    Auto,
    Nvenc,
    Amf,
    Qsv,
    X264,
}

impl Default for VideoEncoderChoice {
    fn default() -> Self {
        VideoEncoderChoice::Auto
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeRange {
    pub start_sec: f64,
    pub end_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpeedSegment {
    pub start_sec: f64,
    pub end_sec: f64,
    pub speed: f64,
    pub mute_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioMixConfig {
    pub game_volume: f32,
    pub game_muted: bool,
    pub mic_volume: f32,
    pub mic_muted: bool,
    pub discord_volume: f32,
    pub discord_muted: bool,
}

impl Default for AudioMixConfig {
    fn default() -> Self {
        Self {
            game_volume: 1.0,
            game_muted: false,
            mic_volume: 1.0,
            mic_muted: false,
            discord_volume: 1.0,
            discord_muted: false,
        }
    }
}

impl AudioMixConfig {
    pub fn is_default(&self) -> bool {
        !self.game_muted
            && !self.mic_muted
            && !self.discord_muted
            && (self.game_volume - 1.0).abs() < 0.005
            && (self.mic_volume - 1.0).abs() < 0.005
            && (self.discord_volume - 1.0).abs() < 0.005
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditJobSpec {
    pub media_id: String,
    pub input_path: String,
    pub output_path: String,
    pub trim_start_sec: f64,
    pub trim_end_sec: f64,
    #[serde(default)]
    pub removed_segments: Vec<TimeRange>,
    #[serde(default)]
    pub speed_segments: Vec<SpeedSegment>,
    #[serde(default = "default_speed")]
    pub global_speed: f64,
    #[serde(default = "default_true")]
    pub preserve_pitch: bool,
    #[serde(default)]
    pub mute_audio: bool,
    pub crop: Option<CropRect>,
    #[serde(default)]
    pub audio_mix: AudioMixConfig,
    #[serde(default)]
    pub discord_export: bool,
    #[serde(default)]
    pub encoder: VideoEncoderChoice,
}

fn default_speed() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditProgressEvent {
    pub job_id: String,
    pub percent: f32,
    pub stage: String,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemuxedTracksInfo {
    pub media_id: String,
    pub local_video_path: String,
    pub local_video_url: String,
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub audio_track_count: usize,
    pub filmstrip_urls: Vec<String>,
    pub game_track_url: Option<String>,
    pub mic_track_url: Option<String>,
    pub discord_track_url: Option<String>,
}
