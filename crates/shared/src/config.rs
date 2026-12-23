use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::VideoEncoderChoice;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VideoResolution {
    P720,
    P1080,
    P1440,
    Native,
}

impl Default for VideoResolution {
    fn default() -> Self {
        VideoResolution::P1080
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScreenshotFormat {
    Png,
    Webp,
}

impl Default for ScreenshotFormat {
    fn default() -> Self {
        ScreenshotFormat::Png
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCaptureConfig {
    pub resolution: VideoResolution,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub encoder: VideoEncoderChoice,
}

impl Default for VideoCaptureConfig {
    fn default() -> Self {
        Self {
            resolution: VideoResolution::P1080,
            fps: 60,
            bitrate_kbps: 12_000,
            encoder: VideoEncoderChoice::Auto,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioCaptureConfig {
    pub mic_device_id: Option<String>,
    pub game_output_device_id: Option<String>,
    pub discord_process_name: String,
    pub capture_game_audio: bool,
    pub capture_mic_audio: bool,
    pub capture_discord_audio: bool,
}

impl Default for AudioCaptureConfig {
    fn default() -> Self {
        Self {
            mic_device_id: None,
            game_output_device_id: None,
            discord_process_name: "Discord.exe".to_string(),
            capture_game_audio: true,
            capture_mic_audio: true,
            capture_discord_audio: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureHotkeysConfig {
    pub short_clip_secs: u32,
    pub long_clip_secs: u32,
    pub hotkey_short_clip: String,
    pub hotkey_long_clip: String,
    pub hotkey_screenshot: String,
    pub screenshot_format: ScreenshotFormat,
    #[serde(default)]
    pub game_aliases: HashMap<String, String>,
}

impl Default for CaptureHotkeysConfig {
    fn default() -> Self {
        Self {
            short_clip_secs: 30,
            long_clip_secs: 60,
            hotkey_short_clip: "F8".to_string(),
            hotkey_long_clip: "F9".to_string(),
            hotkey_screenshot: "F7".to_string(),
            screenshot_format: ScreenshotFormat::Png,
            game_aliases: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackConfig {
    pub sounds_enabled: bool,
    pub sound_volume: f32,
}

impl Default for FeedbackConfig {
    fn default() -> Self {
        Self {
            sounds_enabled: true,
            sound_volume: 0.75,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PerformanceProfile {
    Eco,
    Balanced,
    Max,
    Custom,
}

impl Default for PerformanceProfile {
    fn default() -> Self {
        PerformanceProfile::Balanced
    }
}

impl PerformanceProfile {
    /// Maximum upload throughput in bytes/sec (`None` = unlimited).
    /// For `Custom`, use `PerformanceConfig::effective_upload_rate_limit_bytes_per_sec`.
    pub fn upload_rate_limit_bytes_per_sec(self) -> Option<u64> {
        match self {
            PerformanceProfile::Eco => Some(250 * 1024),       // ~250 KiB/s (~2 Mbps)
            PerformanceProfile::Balanced => Some(1024 * 1024), // ~1 MiB/s (~8 Mbps)
            PerformanceProfile::Max | PerformanceProfile::Custom => None,
        }
    }

    /// Maximum upload throughput in KiB/s for UI display (`None` = unlimited).
    pub fn upload_rate_limit_kbps(self) -> Option<u32> {
        match self {
            PerformanceProfile::Eco => Some(250),
            PerformanceProfile::Balanced => Some(1024),
            PerformanceProfile::Max | PerformanceProfile::Custom => None,
        }
    }

    /// Whether FFmpeg capture/muxing processes should run at Windows `BELOW_NORMAL_PRIORITY_CLASS`.
    pub fn low_priority_ffmpeg(self) -> bool {
        matches!(
            self,
            PerformanceProfile::Eco | PerformanceProfile::Balanced | PerformanceProfile::Custom
        )
    }

    pub fn is_eco(self) -> bool {
        matches!(self, PerformanceProfile::Eco)
    }

    pub fn default_pause_while_gaming(self) -> bool {
        matches!(self, PerformanceProfile::Eco)
    }
}

fn default_custom_upload_mbps() -> f32 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PerformanceConfig {
    #[serde(default)]
    pub profile: PerformanceProfile,
    #[serde(default)]
    pub pause_uploads_while_gaming: bool,
    #[serde(default = "default_custom_upload_mbps")]
    pub custom_upload_limit_mbps: f32,
    #[serde(default)]
    pub pause_uploads_in_rl_match: bool,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            profile: PerformanceProfile::Balanced,
            pause_uploads_while_gaming: false,
            custom_upload_limit_mbps: default_custom_upload_mbps(),
            pause_uploads_in_rl_match: false,
        }
    }
}

impl PerformanceConfig {
    pub fn effective_upload_rate_limit_bytes_per_sec(&self) -> Option<u64> {
        match self.profile {
            PerformanceProfile::Custom => {
                if !self.custom_upload_limit_mbps.is_finite() || self.custom_upload_limit_mbps <= 0.0
                {
                    None
                } else {
                    let bytes = (self.custom_upload_limit_mbps as f64 * 1024.0 * 1024.0)
                        .round()
                        .max(32_768.0) as u64;
                    Some(bytes)
                }
            }
            other => other.upload_rate_limit_bytes_per_sec(),
        }
    }

    pub fn effective_upload_rate_limit_kbps(&self) -> Option<u32> {
        self.effective_upload_rate_limit_bytes_per_sec()
            .map(|bps| (bps / 1024).max(1) as u32)
    }
}

fn default_timezone() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemConfig {
    pub auto_start_windows: bool,
    pub minimize_to_tray_on_close: bool,
    #[serde(default = "default_timezone")]
    pub timezone: String,
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            auto_start_windows: false,
            minimize_to_tray_on_close: true,
            timezone: default_timezone(),
        }
    }
}

/// Stored exclusively in `%APPDATA%\ClipThat\config.json` on Desktop.
/// NEVER stores the session token (which lives in Windows Credential Manager via `keyring`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
    pub server_url: String,
    #[serde(default)]
    pub video: VideoCaptureConfig,
    #[serde(default)]
    pub audio: AudioCaptureConfig,
    #[serde(default)]
    pub capture: CaptureHotkeysConfig,
    #[serde(default)]
    pub feedback: FeedbackConfig,
    #[serde(default)]
    pub system: SystemConfig,
    #[serde(default)]
    pub performance: PerformanceConfig,
}

pub fn default_server_url() -> &'static str {
    #[cfg(debug_assertions)]
    {
        "http://localhost:3080"
    }
    #[cfg(not(debug_assertions))]
    {
        "https://sm16.fun"
    }
}

pub fn is_local_dev_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.contains("://localhost")
        || lower.contains("://127.0.0.1")
        || lower.starts_with("localhost")
        || lower.starts_with("127.0.0.1")
}

impl Default for LocalConfig {
    fn default() -> Self {
        Self {
            server_url: default_server_url().to_string(),
            video: VideoCaptureConfig::default(),
            audio: AudioCaptureConfig::default(),
            capture: CaptureHotkeysConfig::default(),
            feedback: FeedbackConfig::default(),
            system: SystemConfig::default(),
            performance: PerformanceConfig::default(),
        }
    }
}
