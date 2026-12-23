use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureState {
    Idle,
    Recording,
    Saving,
    Error,
}

impl Default for CaptureState {
    fn default() -> Self {
        CaptureState::Idle
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureStatus {
    pub state: CaptureState,
    pub active_game: Option<String>,
    pub active_process: Option<String>,
    pub buffer_seconds: u32,
    pub encoder_in_use: String,
    pub pending_uploads: usize,
    pub last_error: Option<String>,
}

impl Default for CaptureStatus {
    fn default() -> Self {
        Self {
            state: CaptureState::Idle,
            active_game: None,
            active_process: None,
            buffer_seconds: 0,
            encoder_in_use: "auto".to_string(),
            pending_uploads: 0,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AudioDeviceKind {
    Input,
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub kind: AudioDeviceKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RlApiConnectionState {
    NotDetected,
    MenuOrFreeplay,
    InMatch,
}

impl Default for RlApiConnectionState {
    fn default() -> Self {
        RlApiConnectionState::NotDetected
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RlApiSetupResult {
    pub ini_path: String,
    pub already_configured: bool,
    pub restart_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadQueueStatus {
    pub pending_count: usize,
    pub active_upload_title: Option<String>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub paused_for_game: bool,
    #[serde(default)]
    pub active_game_name: Option<String>,
    #[serde(default)]
    pub active_progress_percent: Option<u8>,
    #[serde(default)]
    pub rate_limit_kbps: Option<u32>,
    #[serde(default)]
    pub bytes_sent: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub current_speed_bps: u64,
    #[serde(default)]
    pub pause_reason: Option<String>,
    #[serde(default)]
    pub rl_api_state: RlApiConnectionState,
    #[serde(default)]
    pub queue_index: usize,
    #[serde(default)]
    pub queue_total: usize,
}
