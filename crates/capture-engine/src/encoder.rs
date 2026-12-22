use shared::{VideoEncoderChoice, VideoResolution};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

pub fn resolution_scale_filter(res: VideoResolution) -> Option<&'static str> {
    match res {
        VideoResolution::P720 => Some("scale=-2:720"),
        VideoResolution::P1080 => Some("scale=-2:1080"),
        VideoResolution::P1440 => Some("scale=-2:1440"),
        VideoResolution::Native => Some("scale=trunc(iw/2)*2:trunc(ih/2)*2"),
    }
}

pub fn encoder_name(choice: VideoEncoderChoice, detected_auto: &str) -> String {
    match choice {
        VideoEncoderChoice::Auto => detected_auto.to_string(),
        VideoEncoderChoice::Nvenc => "h264_nvenc".to_string(),
        VideoEncoderChoice::Amf => "h264_amf".to_string(),
        VideoEncoderChoice::Qsv => "h264_qsv".to_string(),
        VideoEncoderChoice::X264 => "libx264".to_string(),
    }
}

pub fn encoder_preset_args(encoder: &str) -> Vec<&'static str> {
    match encoder {
        "h264_nvenc" => vec!["-preset", "p4", "-tune", "ll", "-rc", "vbr"],
        "h264_amf" => vec!["-quality", "balanced", "-usage", "lowlatency"],
        "h264_qsv" => vec!["-preset", "veryfast"],
        _ => vec!["-preset", "ultrafast", "-tune", "zerolatency"],
    }
}

/// Auto-detects the best available hardware H.264 encoder via FFmpeg (NVENC -> AMF -> QSV -> libx264).
pub fn detect_best_encoder(ffmpeg_path: &str) -> String {
    for candidate in ["h264_nvenc", "h264_amf", "h264_qsv"] {
        let mut cmd = Command::new(ffmpeg_path);
        configure_hidden_command(&mut cmd);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            candidate,
            "-f",
            "null",
            "-",
        ]);
        if let Ok(status) = cmd.status() {
            if status.success() {
                tracing::info!("Detected hardware GPU encoder: {}", candidate);
                return candidate.to_string();
            }
        }
    }
    tracing::warn!("No GPU encoder available, falling back to libx264 ultrafast");
    "libx264".to_string()
}
