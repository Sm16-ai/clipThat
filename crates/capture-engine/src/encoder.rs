use shared::{PerformanceProfile, VideoEncoderChoice, VideoResolution};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// Explicit BT.709 TV-range VUI metadata flags for H.264/HEVC output streams.
pub const BT709_COLOR_OUTPUT_ARGS: &[&str] = &[
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
    "-color_range",
    "tv",
];

/// Frame-level `setparams` filter enforcing BT.709 TV-range metadata (zero pixel copy on GPU surfaces).
pub const BT709_SETPARAMS_FILTER: &str =
    "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv";

/// Bitstream filter enforcing BT.709 TV-range VUI flags directly in the H.264/HEVC SPS headers
/// at zero CPU/GPU copy cost, ensuring MPEG-TS -> MP4 `-c:v copy` remuxes keep exact BT.709 tags.
pub fn bt709_vui_bsf(encoder: &str) -> Option<&'static str> {
    if encoder.contains("hevc") {
        Some("hevc_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0")
    } else {
        Some("h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0")
    }
}

pub fn configure_capture_command(cmd: &mut Command, low_priority: bool) {
    #[cfg(windows)]
    {
        let flags = if low_priority {
            CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
        } else {
            CREATE_NO_WINDOW
        };
        cmd.creation_flags(flags);
    }
    #[cfg(not(windows))]
    {
        let _ = (cmd, low_priority);
    }
}

pub fn configure_hidden_command(cmd: &mut Command) {
    configure_capture_command(cmd, false);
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

/// Computes lightweight in-game VBR rate control targets `(target_kbps, maxrate_kbps, bufsize_kbps, cq)`
/// balanced for sharp 1440p60/Source quality while keeping NVENC strictly on its dedicated encode chip
/// and RAM ring buffer bounded (~150-200 MB for 60s).
pub fn live_capture_bitrate_plan(
    res: VideoResolution,
    fps: u32,
    user_bitrate_kbps: u32,
) -> (u32, u32, u32, u32) {
    let high_fps = fps > 60;
    let (base_kbps, min_maxrate, min_bufsize, cq) = match res {
        VideoResolution::Native | VideoResolution::P1440 => {
            if high_fps {
                (20_000, 28_000, 40_000, 21)
            } else {
                (16_000, 22_000, 32_000, 21)
            }
        }
        VideoResolution::P1080 => {
            if high_fps {
                (14_000, 20_000, 28_000, 21)
            } else {
                (12_000, 18_000, 24_000, 21)
            }
        }
        VideoResolution::P720 => {
            if high_fps {
                (8_000, 12_000, 16_000, 22)
            } else {
                (6_000, 10_000, 12_000, 22)
            }
        }
    };
    let target = user_bitrate_kbps.max(base_kbps).clamp(2_500, 35_000);
    let maxrate = ((target as u64 * 14) / 10)
        .max(min_maxrate as u64)
        .min(45_000) as u32;
    let bufsize = (target * 2).max(min_bufsize).min(70_000);
    (target, maxrate, bufsize, cq)
}

/// Profile-aware live capture bitrate plan:
/// - `Eco`: uses a lighter bitrate & CQ 24-25 so clips stay small on slow uplinks / small SSDs.
/// - `Balanced` / `Max`: delegates to the full-quality `live_capture_bitrate_plan`.
pub fn live_capture_bitrate_plan_for_profile(
    res: VideoResolution,
    fps: u32,
    user_bitrate_kbps: u32,
    profile: PerformanceProfile,
) -> (u32, u32, u32, u32) {
    if !profile.is_eco() {
        return live_capture_bitrate_plan(res, fps, user_bitrate_kbps);
    }
    let high_fps = fps > 60;
    let (eco_cap_kbps, maxrate, bufsize, cq) = match res {
        VideoResolution::Native | VideoResolution::P1440 => {
            if high_fps {
                (13_000, 18_000, 26_000, 24)
            } else {
                (10_000, 14_000, 20_000, 24)
            }
        }
        VideoResolution::P1080 => {
            if high_fps {
                (9_500, 13_000, 19_000, 24)
            } else {
                (7_500, 10_500, 15_000, 24)
            }
        }
        VideoResolution::P720 => {
            if high_fps {
                (5_500, 8_000, 11_000, 25)
            } else {
                (4_000, 6_000, 8_000, 25)
            }
        }
    };
    let target = user_bitrate_kbps.min(eco_cap_kbps).clamp(2_000, eco_cap_kbps);
    (target, maxrate, bufsize, cq)
}

/// Lightweight real-time in-game encoder arguments: keeps `h264_nvenc` strictly on the dedicated
/// Video Encode engine with ZERO CUDA / 3D shader load (`-preset p2 -multipass disabled -rc-lookahead 0
/// -spatial-aq 0 -temporal-aq 0`).
pub fn encoder_live_capture_args(
    encoder: &str,
    target_kbps: u32,
    maxrate_kbps: u32,
    bufsize_kbps: u32,
    cq: u32,
) -> Vec<String> {
    match encoder {
        "h264_nvenc" => vec![
            "-preset".to_string(),
            "p2".to_string(),
            "-multipass".to_string(),
            "disabled".to_string(),
            "-rc".to_string(),
            "vbr".to_string(),
            "-cq".to_string(),
            cq.to_string(),
            "-b:v".to_string(),
            format!("{target_kbps}k"),
            "-maxrate".to_string(),
            format!("{maxrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{bufsize_kbps}k"),
            "-rc-lookahead".to_string(),
            "0".to_string(),
            "-spatial-aq".to_string(),
            "0".to_string(),
            "-temporal-aq".to_string(),
            "0".to_string(),
        ],
        "hevc_nvenc" => vec![
            "-preset".to_string(),
            "p2".to_string(),
            "-multipass".to_string(),
            "disabled".to_string(),
            "-rc".to_string(),
            "vbr".to_string(),
            "-cq".to_string(),
            (cq + 1).to_string(),
            "-b:v".to_string(),
            format!("{target_kbps}k"),
            "-maxrate".to_string(),
            format!("{maxrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{bufsize_kbps}k"),
            "-rc-lookahead".to_string(),
            "0".to_string(),
            "-spatial-aq".to_string(),
            "0".to_string(),
            "-temporal-aq".to_string(),
            "0".to_string(),
        ],
        "h264_amf" => vec![
            "-quality".to_string(),
            "speed".to_string(),
            "-usage".to_string(),
            "lowlatency".to_string(),
            "-rc".to_string(),
            "vbr_peak".to_string(),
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
        ],
        "h264_qsv" => vec![
            "-preset".to_string(),
            "veryfast".to_string(),
            "-global_quality".to_string(),
            cq.to_string(),
            "-b:v".to_string(),
            format!("{target_kbps}k"),
            "-maxrate".to_string(),
            format!("{maxrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{bufsize_kbps}k"),
        ],
        _ => vec![
            "-preset".to_string(),
            "superfast".to_string(),
            "-tune".to_string(),
            "zerolatency".to_string(),
            "-crf".to_string(),
            cq.to_string(),
            "-maxrate".to_string(),
            format!("{maxrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{bufsize_kbps}k"),
        ],
    }
}

/// Builds FFmpeg arguments for 100% GPU zero-copy DXGI Desktop Duplication (`ddagrab`) -> D3D11 -> NVENC.
/// When `resolution` is `Native` (Source) or already matches `src_h`, zero `-vf` / `hwdownload` / `swscale`
/// is used so frames stay strictly in GPU VRAM from DXGI capture to NVENC bitstream output.
#[allow(clippy::too_many_arguments)]
pub fn build_ddagrab_ffmpeg_args(
    output_idx: u32,
    crop_region: Option<(i32, i32, u32, u32)>,
    src_h: u32,
    fps: u32,
    resolution: VideoResolution,
    user_bitrate_kbps: u32,
    encoder: &str,
    profile: PerformanceProfile,
) -> Vec<String> {
    let fps = fps.clamp(30, 120);
    let (target_kbps, maxrate_kbps, bufsize_kbps, cq) =
        live_capture_bitrate_plan_for_profile(resolution, fps, user_bitrate_kbps, profile);

    let mut dda_opts = vec![
        format!("output_idx={output_idx}"),
        "output_fmt=8bit".to_string(),
        format!("framerate={fps}"),
        "draw_mouse=1".to_string(),
        "dup_frames=1".to_string(),
    ];
    if let Some((ox, oy, w, h)) = crop_region {
        let ew = (w & !1).max(64);
        let eh = (h & !1).max(64);
        dda_opts.push(format!("offset_x={}", ox.max(0)));
        dda_opts.push(format!("offset_y={}", oy.max(0)));
        dda_opts.push(format!("video_size={ew}x{eh}"));
    }
    let lavfi_src = format!("ddagrab={}", dda_opts.join(":"));

    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-init_hw_device".to_string(),
        "d3d11va=dx".to_string(),
        "-filter_hw_device".to_string(),
        "dx".to_string(),
        "-f".to_string(),
        "lavfi".to_string(),
        "-i".to_string(),
        lavfi_src,
    ];

    // Zero-copy GPU path for Native/Source or matching resolution: `setparams` only updates
    // frame metadata in-place (no hwdownload / no CPU swscale) so NVENC writes proper BT.709 TV
    // VUI headers instead of `color_range=pc` + `color_space=gbr`.
    let downscale_h = match resolution {
        VideoResolution::P720 if src_h != 720 => Some(720),
        VideoResolution::P1080 if src_h != 1080 => Some(1080),
        VideoResolution::P1440 if src_h != 1440 => Some(1440),
        _ => None,
    };
    if let Some(th) = downscale_h {
        args.extend([
            "-vf".to_string(),
            format!(
                "hwdownload,format=bgra,scale=-2:{th}:flags=fast_bilinear:in_range=full:out_range=tv:out_color_matrix=bt709,format=nv12,{BT709_SETPARAMS_FILTER}"
            ),
        ]);
    } else {
        args.extend(["-vf".to_string(), BT709_SETPARAMS_FILTER.to_string()]);
    }

    args.extend(["-c:v".to_string(), encoder.to_string()]);
    args.extend(encoder_live_capture_args(
        encoder,
        target_kbps,
        maxrate_kbps,
        bufsize_kbps,
        cq,
    ));
    args.extend(BT709_COLOR_OUTPUT_ARGS.iter().map(|s| (*s).to_string()));
    if let Some(bsf) = bt709_vui_bsf(encoder) {
        args.extend(["-bsf:v".to_string(), bsf.to_string()]);
    }
    args.extend([
        "-g".to_string(),
        (fps * 2).to_string(),
        "-keyint_min".to_string(),
        fps.to_string(),
        "-mpegts_flags".to_string(),
        "+resend_headers".to_string(),
        "-f".to_string(),
        "mpegts".to_string(),
        "pipe:1".to_string(),
    ]);
    args
}

/// Probes whether FFmpeg supports zero-copy `ddagrab` (D3D11) directly into NVENC on this Windows host.
pub fn detect_ddagrab_support(ffmpeg_path: &str, encoder: &str) -> bool {
    #[cfg(not(windows))]
    {
        let _ = (ffmpeg_path, encoder);
        return false;
    }

    #[cfg(windows)]
    {
        if encoder != "h264_nvenc" && encoder != "hevc_nvenc" {
            return false;
        }
        let mut cmd = Command::new(ffmpeg_path);
        configure_hidden_command(&mut cmd);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-init_hw_device",
            "d3d11va=dx",
            "-filter_hw_device",
            "dx",
            "-f",
            "lavfi",
            "-i",
            "ddagrab=output_idx=0:output_fmt=8bit:framerate=30:draw_mouse=1",
            "-vf",
            BT709_SETPARAMS_FILTER,
            "-frames:v",
            "1",
            "-c:v",
            encoder,
            "-preset",
            "p2",
            "-multipass",
            "disabled",
            "-rc-lookahead",
            "0",
            "-spatial-aq",
            "0",
            "-temporal-aq",
            "0",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
            "-f",
            "null",
            "-",
        ]);
        match cmd.status() {
            Ok(st) if st.success() => {
                tracing::info!("Detected 100% GPU zero-copy ddagrab -> {} pipeline", encoder);
                true
            }
            _ => {
                tracing::warn!("ddagrab GPU pipeline unavailable, will use rate-limited WGC fallback");
                false
            }
        }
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

    #[test]
    fn live_capture_nvenc_avoids_cuda_aq_and_ddagrab_stays_zero_copy_for_source_and_1440p() {
        let (target, maxrate, bufsize, cq) =
            live_capture_bitrate_plan(VideoResolution::P1440, 60, 12_000);
        assert_eq!(target, 16_000);
        assert!(maxrate >= 22_000);
        assert_eq!(bufsize, 32_000);
        assert_eq!(cq, 21);

        let live_args = encoder_live_capture_args("h264_nvenc", target, maxrate, bufsize, cq);
        assert!(live_args.contains(&"p2".to_string()));
        assert!(live_args.contains(&"-multipass".to_string()));
        assert!(live_args.contains(&"disabled".to_string()));
        assert!(live_args.contains(&"-rc-lookahead".to_string()));
        assert!(live_args.contains(&"-spatial-aq".to_string()));
        assert!(live_args.contains(&"-temporal-aq".to_string()));
        assert!(live_args.contains(&"21".to_string()));
        assert!(live_args.contains(&"16000k".to_string()));
        assert!(!live_args.contains(&"ll".to_string()));

        // Source / 1440p on 1440p display -> pure GPU zero-copy (no hwdownload) with BT.709 TV setparams
        let dda_source = build_ddagrab_ffmpeg_args(
            0,
            None,
            1440,
            60,
            VideoResolution::Native,
            16_000,
            "h264_nvenc",
            PerformanceProfile::Max,
        );
        assert!(dda_source.iter().any(|a| {
            a == "ddagrab=output_idx=0:output_fmt=8bit:framerate=60:draw_mouse=1:dup_frames=1"
        }));
        assert!(dda_source.contains(&BT709_SETPARAMS_FILTER.to_string()));
        assert!(dda_source.contains(&"-colorspace".to_string()));
        assert!(dda_source.contains(&"bt709".to_string()));
        assert!(dda_source.contains(&"-color_range".to_string()));
        assert!(dda_source.contains(&"tv".to_string()));
        assert!(dda_source.iter().any(|a| {
            a == "h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0"
        }));
        assert!(!dda_source.iter().any(|a| a.contains("hwdownload")));

        let dda_1440 = build_ddagrab_ffmpeg_args(
            1,
            None,
            1440,
            60,
            VideoResolution::P1440,
            16_000,
            "h264_nvenc",
            PerformanceProfile::Balanced,
        );
        assert!(dda_1440.iter().any(|a| {
            a == "ddagrab=output_idx=1:output_fmt=8bit:framerate=60:draw_mouse=1:dup_frames=1"
        }));
        assert!(!dda_1440.iter().any(|a| a.contains("hwdownload")));

        // Explicit downscale 1080p on 1440p display -> applies fast_bilinear scale + BT.709 TV conversion
        let dda_1080 = build_ddagrab_ffmpeg_args(
            0,
            None,
            1440,
            60,
            VideoResolution::P1080,
            12_000,
            "h264_nvenc",
            PerformanceProfile::Balanced,
        );
        assert!(dda_1080.contains(&"-vf".to_string()));
        assert!(dda_1080
            .iter()
            .any(|a| a.contains("scale=-2:1080") && a.contains("in_range=full:out_range=tv:out_color_matrix=bt709")));

        // Eco profile produces lighter bitrate & CQ 24 to reduce disk & upload footprint
        let (eco_target, eco_max, _, eco_cq) = live_capture_bitrate_plan_for_profile(
            VideoResolution::P1440,
            60,
            18_000,
            PerformanceProfile::Eco,
        );
        assert_eq!(eco_target, 10_000);
        assert_eq!(eco_max, 14_000);
        assert_eq!(eco_cq, 24);
    }
}
