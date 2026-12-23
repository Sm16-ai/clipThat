pub mod editor;
pub mod encoder;
pub mod error;
pub mod game_detect;
pub mod hotkeys;
pub mod manager;
pub mod ring_buffer;
pub mod rl_stats;
pub mod sounds;
pub mod wasapi;
pub mod wgc;

pub use editor::{
    build_atempo_chain, build_edit_ffmpeg_args, calculate_discord_bitrates, demux_audio_tracks,
    generate_filmstrip, is_lossless_trim_only, probe_media, run_edit_job, DiscordBitratePlan,
};
pub use encoder::detect_best_encoder;
pub use error::{CaptureError, CaptureResult};
pub use manager::{CaptureManager, CapturedArtifact};
pub use rl_stats::{configure_rl_stats_api_ini, RlStatsClient};
pub use sounds::{play_feedback_sound, synthesize_wav, FeedbackSound};
pub use wasapi::{generate_clip_thumbnail, list_audio_devices};
