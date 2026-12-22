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

pub fn resolution_scale_filter(
    res: VideoResolution,
    src_w: u32,
    src_h: u32,
) -> Option<String> {
    let even = src_w % 2 == 0 && src_h % 2 == 0;
    match res {
        VideoResolution::P720 => {
            if src_h == 720 && even {
                None
            } else {
                Some("scale=-2:720:flags=lanczos".to_string())
            }
        }
        VideoResolution::P1080 => {
            if src_h == 1080 && even {
                None
            } else {
                Some("scale=-2:1080:flags=lanczos".to_string())
            }
        }
        VideoResolution::P1440 => {
            if src_h == 1440 && even {
                None
            } else {
                Some("scale=-2:1440:flags=lanczos".to_string())
            }
        }
        VideoResolution::Native => {
            if even {
                None
            } else {
                Some("scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string())
            }
        }
    }
}

/// Computes high-quality VBR rate control targets `(target_kbps, maxrate_kbps, bufsize_kbps, cq)`
/// calibrated to resolution and FPS, respecting higher user bitrate settings.
pub fn quality_bitrate_plan(
    res: VideoResolution,
    fps: u32,
    user_bitrate_kbps: u32,
) -> (u32, u32, u32, u32) {
    let high_fps = fps > 60;
    let (base_kbps, min_maxrate, cq) = match res {
        VideoResolution::Native | VideoResolution::P1440 => {
            let base = if high_fps { 24_000 } else { 18_000 };
            let min_max = if high_fps { 34_000 } else { 25_000 };
            (base, min_max, 19)
        }
        VideoResolution::P1080 => {
            let base = if high_fps { 16_000 } else { 12_000 };
            let min_max = if high_fps { 22_000 } else { 18_000 };
            (base, min_max, 19)
        }
        VideoResolution::P720 => {
            let base = if high_fps { 8_000 } else { 6_000 };
            let min_max = if high_fps { 12_000 } else { 10_000 };
            (base, min_max, 20)
        }
    };
    let target = user_bitrate_kbps.max(base_kbps).clamp(2_500, 50_000);
    let maxrate = ((target as u64 * 14) / 10).max(min_maxrate as u64).min(65_000) as u32;
    let bufsize = (target * 2).min(100_000);
    (target, maxrate, bufsize, cq)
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
        "h264_nvenc" => vec![
            "-preset",
            "p5",
            "-tune",
            "hq",
            "-rc",
            "vbr",
            "-spatial-aq",
            "1",
            "-temporal-aq",
            "1",
        ],
        "hevc_nvenc" => vec!["-preset", "p5", "-tune", "hq", "-rc", "vbr"],
        "h264_amf" => vec!["-quality", "quality", "-rc", "vbr_peak"],
        "h264_qsv" => vec!["-preset", "faster"],
        _ => vec!["-preset", "veryfast"],
    }
}

/// High-quality rate-control arguments (CQ/CRF + VBR target/maxrate/bufsize) for capture and Drive saves.
pub fn encoder_hq_rate_args(
    encoder: &str,
    target_kbps: u32,
    maxrate_kbps: u32,
    bufsize_kbps: u32,
    cq: u32,
) -> Vec<String> {
    let mut args: Vec<String> = encoder_preset_args(encoder)
        .into_iter()
        .map(String::from)
        .collect();
    match encoder {
        "h264_nvenc" => {
            args.extend([
                "-cq".to_string(),
                cq.to_string(),
                "-b:v".to_string(),
                format!("{target_kbps}k"),
                "-maxrate".to_string(),
                format!("{maxrate_kbps}k"),
                "-bufsize".to_string(),
                format!("{bufsize_kbps}k"),
            ]);
        }
        "hevc_nvenc" => {
            args.extend([
                "-cq".to_string(),
                (cq + 1).to_string(),
                "-b:v".to_string(),
                format!("{target_kbps}k"),
                "-maxrate".to_string(),
                format!("{maxrate_kbps}k"),
                "-bufsize".to_string(),
                format!("{bufsize_kbps}k"),
            ]);
        }
        "h264_amf" => {
            args.extend([
                "-qp_i".to_string(),
                cq.to_string(),
                "-qp_p".to_string(),
                (cq + 1).to_string(),
                "-b:v".to_string(),
                format!("{target_kbps}k"),
                "-maxrate".to_string(),
                format!("{maxrate_kbps}k"),
                "-bufsize".to_string(),
                format!("{bufsize_kbps}k"),
            ]);
        }
        "h264_qsv" => {
            args.extend([
                "-global_quality".to_string(),
                cq.to_string(),
                "-b:v".to_string(),
                format!("{target_kbps}k"),
                "-maxrate".to_string(),
                format!("{maxrate_kbps}k"),
                "-bufsize".to_string(),
                format!("{bufsize_kbps}k"),
            ]);
        }
        _ => {
            args.extend([
                "-crf".to_string(),
                cq.to_string(),
                "-maxrate".to_string(),
                format!("{maxrate_kbps}k"),
                "-bufsize".to_string(),
                format!("{bufsize_kbps}k"),
            ]);
        }
    }
    args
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
    tracing::warn!("No GPU encoder available, falling back to libx264 veryfast");
    "libx264".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvenc_hq_profile_uses_p5_hq_cq19_and_no_low_latency_tune() {
        let (target, maxrate, bufsize, cq) = quality_bitrate_plan(VideoResolution::P1440, 60, 12_000);
        assert_eq!(target, 18_000);
        assert!(maxrate >= 25_000);
        assert_eq!(bufsize, 36_000);
        assert_eq!(cq, 19);

        let args = encoder_hq_rate_args("h264_nvenc", target, maxrate, bufsize, cq);
        assert!(args.contains(&"-preset".to_string()));
        assert!(args.contains(&"p5".to_string()));
        assert!(args.contains(&"hq".to_string()));
        assert!(args.contains(&"-cq".to_string()));
        assert!(args.contains(&"19".to_string()));
        assert!(args.contains(&"18000k".to_string()));
        assert!(!args.contains(&"ll".to_string()));
    }

    #[test]
    fn native_and_matching_resolutions_avoid_redundant_scaling() {
        assert_eq!(resolution_scale_filter(VideoResolution::Native, 2560, 1440), None);
        assert_eq!(resolution_scale_filter(VideoResolution::P1440, 2560, 1440), None);
        assert!(resolution_scale_filter(VideoResolution::P1080, 2560, 1440)
            .unwrap()
            .contains("lanczos"));
        assert!(resolution_scale_filter(VideoResolution::Native, 1921, 1080)
            .unwrap()
            .contains("trunc"));
    }
}
