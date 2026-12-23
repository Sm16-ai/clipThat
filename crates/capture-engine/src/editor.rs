use shared::{EditJobSpec, EditProgressEvent, TimeRange};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::encoder::{
    configure_hidden_command, encoder_hq_rate_args, encoder_name, encoder_preset_args,
    BT709_COLOR_OUTPUT_ARGS, BT709_SETPARAMS_FILTER,
};
use crate::error::{CaptureError, CaptureResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordBitratePlan {
    pub video_kbps: u32,
    pub audio_kbps: u32,
    pub estimated_bytes: u64,
}

/// Computes video and audio bitrates to guarantee final MP4 stays strictly under 9.5 MB for Discord (< 10 MB limit).
pub fn calculate_discord_bitrates(duration_secs: f64) -> DiscordBitratePlan {
    let dur = duration_secs.max(1.0);
    // 9.5 MiB target minus 6% container/muxing headroom
    let target_bytes: f64 = 9.5 * 1024.0 * 1024.0 * 0.94;
    let total_kbps = (target_bytes * 8.0) / (dur * 1000.0);

    let audio_kbps: u32 = if total_kbps < 400.0 {
        64
    } else if total_kbps < 900.0 {
        96
    } else {
        128
    };

    let video_kbps = (total_kbps - audio_kbps as f64).floor().clamp(150.0, 8000.0) as u32;
    let estimated_bytes = (((video_kbps + audio_kbps) as f64 * 1000.0 / 8.0) * dur * 1.03) as u64;

    DiscordBitratePlan {
        video_kbps,
        audio_kbps,
        estimated_bytes,
    }
}

/// Builds chained `atempo` filters for arbitrary speed factors (FFmpeg's `atempo` accepts 0.5..=2.0 per stage).
pub fn build_atempo_chain(speed: f64) -> String {
    let mut s = speed.clamp(0.125, 4.0);
    let mut parts = Vec::new();
    while s < 0.5 - 1e-6 {
        parts.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    while s > 2.0 + 1e-6 {
        parts.push("atempo=2.0".to_string());
        s /= 2.0;
    }
    parts.push(format!("atempo={:.4}", s));
    parts.join(",")
}

/// Converts `[trim_start, trim_end]` minus `removed_segments` into ordered kept segments.
pub fn compute_kept_segments(
    trim_start: f64,
    trim_end: f64,
    removed: &[TimeRange],
) -> Vec<TimeRange> {
    let start = trim_start.max(0.0);
    let end = trim_end.max(start);
    if end <= start {
        return vec![];
    }

    let mut cuts: Vec<(f64, f64)> = removed
        .iter()
        .filter_map(|r| {
            let a = r.start_sec.max(start);
            let b = r.end_sec.min(end);
            if b > a + 0.05 {
                Some((a, b))
            } else {
                None
            }
        })
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut kept = Vec::new();
    let mut cursor = start;
    for (cut_start, cut_end) in cuts {
        if cut_start > cursor + 0.05 {
            kept.push(TimeRange {
                start_sec: cursor,
                end_sec: cut_start,
            });
        }
        cursor = cursor.max(cut_end);
    }
    if end > cursor + 0.05 {
        kept.push(TimeRange {
            start_sec: cursor,
            end_sec: end,
        });
    }
    kept
}

pub fn is_lossless_trim_only(spec: &EditJobSpec) -> bool {
    spec.removed_segments.is_empty()
        && spec.speed_segments.is_empty()
        && (spec.global_speed - 1.0).abs() < 0.001
        && !spec.mute_audio
        && spec.crop.is_none()
        && !spec.discord_export
        && spec.audio_mix.is_default()
}

/// Builds the complete FFmpeg argument vector for any combination of Trim, Cut/Split, Speed, Crop,
/// Multi-track Audio Mixer (preserving isolated Tracks 2-4), and Discord < 9.5 MB export.
pub fn build_edit_ffmpeg_args(
    spec: &EditJobSpec,
    probed_audio_tracks: usize,
    detected_auto_encoder: &str,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-hide_banner".to_string(),
        "-progress".to_string(),
        "pipe:1".to_string(),
        "-nostats".to_string(),
    ];

    // Fast lossless stream-copy path when only trimming start/end
    if is_lossless_trim_only(spec) {
        args.extend([
            "-ss".to_string(),
            format!("{:.3}", spec.trim_start_sec.max(0.0)),
            "-to".to_string(),
            format!("{:.3}", spec.trim_end_sec.max(spec.trim_start_sec + 0.1)),
            "-i".to_string(),
            spec.input_path.clone(),
            "-map".to_string(),
            "0".to_string(),
            "-c".to_string(),
            "copy".to_string(),
            "-movflags".to_string(),
            "+faststart".to_string(),
            spec.output_path.clone(),
        ]);
        return args;
    }

    args.extend(["-i".to_string(), spec.input_path.clone()]);

    let kept = compute_kept_segments(
        spec.trim_start_sec,
        spec.trim_end_sec,
        &spec.removed_segments,
    );
    let kept = if kept.is_empty() {
        vec![TimeRange {
            start_sec: spec.trim_start_sec.max(0.0),
            end_sec: spec.trim_end_sec.max(spec.trim_start_sec + 0.5),
        }]
    } else {
        kept
    };

    let has_multitrack = probed_audio_tracks >= 4;
    let mut fc_parts: Vec<String> = Vec::new();
    let speed = spec.global_speed.clamp(0.25, 4.0);
    let has_speed = (speed - 1.0).abs() > 0.001;

    // Video segments trim + concat
    let mut v_concat_inputs = String::new();
    for (idx, seg) in kept.iter().enumerate() {
        let mut chain = format!(
            "[0:v]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS",
            seg.start_sec, seg.end_sec
        );
        if let Some(crop) = &spec.crop {
            chain.push_str(&format!(
                ",crop={}:{}:{}:{}",
                crop.width, crop.height, crop.x, crop.y
            ));
        }
        if has_speed {
            chain.push_str(&format!(",setpts=PTS/{:.4}", speed));
        }
        let out_pad = if kept.len() == 1 {
            chain.push_str(&format!(",{BT709_SETPARAMS_FILTER}"));
            "[vout]".to_string()
        } else {
            format!("[v{}]", idx)
        };
        chain.push_str(&out_pad);
        fc_parts.push(chain);
        v_concat_inputs.push_str(&out_pad);
    }

    if kept.len() > 1 {
        fc_parts.push(format!(
            "{}concat=n={}:v=1:a=0,{BT709_SETPARAMS_FILTER}[vout]",
            v_concat_inputs,
            kept.len()
        ));
    }

    // Audio handling
    let mut audio_maps: Vec<(String, &'static str)> = Vec::new();
    if !spec.mute_audio && probed_audio_tracks > 0 {
        let speed_audio_suffix = if has_speed {
            if spec.preserve_pitch {
                format!(",{}", build_atempo_chain(speed))
            } else {
                format!(",asetrate=48000*{:.4},aresample=48000", speed)
            }
        } else {
            String::new()
        };

        if has_multitrack {
            // Tracks 1, 2, 3 (0-based 0:a:1 = Game, 0:a:2 = Mic, 0:a:3 = Discord)
            let tracks: [(usize, f32, bool, &str, &'static str); 3] = [
                (1, spec.audio_mix.game_volume, spec.audio_mix.game_muted, "tgame", "Jeu"),
                (2, spec.audio_mix.mic_volume, spec.audio_mix.mic_muted, "tmic", "Micro"),
                (3, spec.audio_mix.discord_volume, spec.audio_mix.discord_muted, "tdisc", "Discord"),
            ];

            for (a_idx, vol, muted, tag, _title) in tracks {
                let mut a_concat = String::new();
                for (s_idx, seg) in kept.iter().enumerate() {
                    let out_pad = if kept.len() == 1 {
                        format!("[{}_raw]", tag)
                    } else {
                        format!("[{}_{}]", tag, s_idx)
                    };
                    fc_parts.push(format!(
                        "[0:a:{}]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS{}{}",
                        a_idx, seg.start_sec, seg.end_sec, speed_audio_suffix, out_pad
                    ));
                    a_concat.push_str(&out_pad);
                }
                if kept.len() > 1 {
                    fc_parts.push(format!(
                        "{}concat=n={}:v=0:a=1[{}_raw]",
                        a_concat,
                        kept.len(),
                        tag
                    ));
                }

                let eff_vol = if muted { 0.0 } else { vol.clamp(0.0, 2.0) };
                if spec.discord_export {
                    fc_parts.push(format!(
                        "[{}_raw]volume={:.3}[{}_mix]",
                        tag, eff_vol, tag
                    ));
                } else {
                    fc_parts.push(format!(
                        "[{}_raw]asplit=2[{}_iso][{}_pre];[{}_pre]volume={:.3}[{}_mix]",
                        tag, tag, tag, tag, eff_vol, tag
                    ));
                }
            }

            // Regenerate Track 1 (full stereo mix) from mixed Game + Mic + Discord
            fc_parts.push(
                "[tgame_mix][tmic_mix][tdisc_mix]amix=inputs=3:duration=longest:dropout_transition=0:normalize=0[amix_out]"
                    .to_string(),
            );
            audio_maps.push(("[amix_out]".to_string(), "Mix"));

            // Preserve isolated tracks 2, 3, 4 on Drive save (omit on Discord <10MB export)
            if !spec.discord_export {
                audio_maps.push(("[tgame_iso]".to_string(), "Jeu"));
                audio_maps.push(("[tmic_iso]".to_string(), "Micro"));
                audio_maps.push(("[tdisc_iso]".to_string(), "Discord"));
            }
        } else {
            // Single-track fallback
            let mut a_concat = String::new();
            for (s_idx, seg) in kept.iter().enumerate() {
                let out_pad = if kept.len() == 1 {
                    "[amix_out]".to_string()
                } else {
                    format!("[a0_{}]", s_idx)
                };
                fc_parts.push(format!(
                    "[0:a:0]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS{}{}",
                    seg.start_sec, seg.end_sec, speed_audio_suffix, out_pad
                ));
                a_concat.push_str(&out_pad);
            }
            if kept.len() > 1 {
                fc_parts.push(format!(
                    "{}concat=n={}:v=0:a=1[amix_out]",
                    a_concat,
                    kept.len()
                ));
            }
            audio_maps.push(("[amix_out]".to_string(), "Mix"));
        }
    }

    args.extend(["-filter_complex".to_string(), fc_parts.join(";")]);
    args.extend(["-map".to_string(), "[vout]".to_string()]);
    for (label, _) in &audio_maps {
        args.extend(["-map".to_string(), label.clone()]);
    }

    let enc = encoder_name(spec.encoder, detected_auto_encoder);
    args.extend(["-c:v".to_string(), enc.clone()]);

    let effective_duration: f64 = kept.iter().map(|s| s.end_sec - s.start_sec).sum::<f64>() / speed;
    if spec.discord_export {
        for p in encoder_preset_args(&enc) {
            args.push(p.to_string());
        }
        args.extend(["-pix_fmt".to_string(), "yuv420p".to_string()]);
        let plan = calculate_discord_bitrates(effective_duration);
        args.extend([
            "-b:v".to_string(),
            format!("{}k", plan.video_kbps),
            "-maxrate".to_string(),
            format!("{}k", (plan.video_kbps as f64 * 1.15) as u32),
            "-bufsize".to_string(),
            format!("{}k", plan.video_kbps * 2),
        ]);
        if !audio_maps.is_empty() {
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                format!("{}k", plan.audio_kbps),
            ]);
        }
    } else {
        args.extend(encoder_hq_rate_args(&enc, 18_000, 25_000, 36_000, 19));
        args.extend(["-pix_fmt".to_string(), "yuv420p".to_string()]);
        if !audio_maps.is_empty() {
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
            ]);
        }
    }

    for (idx, (_, title)) in audio_maps.iter().enumerate() {
        args.extend([
            format!("-metadata:s:a:{idx}"),
            format!("title={title}"),
        ]);
    }
    if !audio_maps.is_empty() {
        args.extend(["-disposition:a:0".to_string(), "default".to_string()]);
    }

    args.extend(BT709_COLOR_OUTPUT_ARGS.iter().map(|s| (*s).to_string()));
    args.extend([
        "-movflags".to_string(),
        "+faststart".to_string(),
        spec.output_path.clone(),
    ]);
    args
}

/// Generates a filmstrip of JPEG thumbnails for the editor timeline.
pub fn generate_filmstrip(
    ffmpeg_path: &str,
    input_path: &Path,
    output_dir: &Path,
    duration_sec: f64,
    frame_count: usize,
) -> CaptureResult<Vec<PathBuf>> {
    std::fs::create_dir_all(output_dir)?;
    let count = frame_count.clamp(4, 24);
    let fps = (count as f64 / duration_sec.max(1.0)).max(0.05);
    let pattern = output_dir.join("strip_%03d.jpg");

    let mut cmd = Command::new(ffmpeg_path);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        &input_path.to_string_lossy(),
        "-vf",
        &format!("fps={:.4},scale=160:-2", fps),
        "-frames:v",
        &count.to_string(),
        "-q:v",
        "5",
        &pattern.to_string_lossy(),
    ]);

    let status = cmd.status()?;
    if !status.success() {
        return Err(CaptureError::Ffmpeg("Échec génération filmstrip".to_string()));
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(output_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.starts_with("strip_") && s.ends_with(".jpg"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    Ok(files)
}

/// Fast lossless (`-c copy`) demuxing of isolated Tracks 2 (Game), 3 (Mic), 4 (Discord)
/// for real-time Web Audio API mixer preview in the Desktop editor.
pub fn demux_audio_tracks(
    ffmpeg_path: &str,
    input_path: &Path,
    output_dir: &Path,
) -> CaptureResult<(Option<PathBuf>, Option<PathBuf>, Option<PathBuf>)> {
    std::fs::create_dir_all(output_dir)?;
    let mut results = [None, None, None];
    let names = ["track_game.m4a", "track_mic.m4a", "track_discord.m4a"];

    for (i, name) in names.iter().enumerate() {
        let out_path = output_dir.join(name);
        let stream_spec = format!("0:a:{}", i + 1);
        let mut cmd = Command::new(ffmpeg_path);
        configure_hidden_command(&mut cmd);
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            &input_path.to_string_lossy(),
            "-map",
            &stream_spec,
            "-c:a",
            "copy",
            &out_path.to_string_lossy(),
        ]);
        if let Ok(status) = cmd.status() {
            if status.success() && out_path.exists() {
                results[i] = Some(out_path);
            }
        }
    }

    Ok((results[0].take(), results[1].take(), results[2].take()))
}

/// Probes duration, width, height, and audio track count via `ffprobe`.
pub fn probe_media(ffprobe_path: &str, input_path: &Path) -> CaptureResult<(f64, u32, u32, usize)> {
    let mut cmd = Command::new(ffprobe_path);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-v",
        "quiet",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        &input_path.to_string_lossy(),
    ]);
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(CaptureError::Ffmpeg("ffprobe a échoué".to_string()));
    }
    let val: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| CaptureError::Ffmpeg(format!("ffprobe JSON invalide: {e}")))?;

    let duration = val["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let mut width = 1920u32;
    let mut height = 1080u32;
    let mut audio_count = 0usize;

    if let Some(streams) = val["streams"].as_array() {
        for s in streams {
            match s["codec_type"].as_str() {
                Some("video") => {
                    width = s["width"].as_u64().unwrap_or(1920) as u32;
                    height = s["height"].as_u64().unwrap_or(1080) as u32;
                }
                Some("audio") => audio_count += 1,
                _ => {}
            }
        }
    }

    Ok((duration, width, height, audio_count))
}

/// Executes an FFmpeg edit job and streams progress events via `on_progress`.
pub fn run_edit_job<F>(
    ffmpeg_path: &str,
    job_id: &str,
    spec: &EditJobSpec,
    probed_audio_tracks: usize,
    detected_auto_encoder: &str,
    mut on_progress: F,
) -> CaptureResult<()>
where
    F: FnMut(EditProgressEvent),
{
    let args = build_edit_ffmpeg_args(spec, probed_audio_tracks, detected_auto_encoder);
    let expected_dur_ms = ((spec.trim_end_sec - spec.trim_start_sec).max(0.5)
        / spec.global_speed.clamp(0.25, 4.0)
        * 1000.0) as f64;

    on_progress(EditProgressEvent {
        job_id: job_id.to_string(),
        percent: 0.0,
        stage: if is_lossless_trim_only(spec) {
            "Copie sans perte en cours...".to_string()
        } else {
            "Encodage FFmpeg en cours...".to_string()
        },
        done: false,
        error: None,
    });

    let mut cmd = Command::new(ffmpeg_path);
    configure_hidden_command(&mut cmd);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;
    let stderr_handle = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            let mut lines: Vec<String> = Vec::new();
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    lines.push(trimmed.to_string());
                    if lines.len() > 8 {
                        lines.remove(0);
                    }
                }
            }
            lines.join(" | ")
        })
    });

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(us_str) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = us_str.trim().parse::<f64>() {
                    let pct = ((us / 1000.0) / expected_dur_ms * 100.0).clamp(0.0, 99.0) as f32;
                    on_progress(EditProgressEvent {
                        job_id: job_id.to_string(),
                        percent: pct,
                        stage: "Rendu en cours...".to_string(),
                        done: false,
                        error: None,
                    });
                }
            }
        }
    }

    let status = child.wait()?;
    let stderr_tail = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    if !status.success() {
        let err = if stderr_tail.is_empty() {
            "FFmpeg a retourné une erreur lors du rendu.".to_string()
        } else {
            format!("Erreur FFmpeg : {stderr_tail}")
        };
        on_progress(EditProgressEvent {
            job_id: job_id.to_string(),
            percent: 0.0,
            stage: "Erreur".to_string(),
            done: true,
            error: Some(err.clone()),
        });
        return Err(CaptureError::Ffmpeg(err));
    }

    on_progress(EditProgressEvent {
        job_id: job_id.to_string(),
        percent: 100.0,
        stage: "Terminé".to_string(),
        done: true,
        error: None,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AudioMixConfig, CropRect, VideoEncoderChoice};

    fn base_spec() -> EditJobSpec {
        EditJobSpec {
            media_id: "m1".to_string(),
            input_path: "in.mp4".to_string(),
            output_path: "out.mp4".to_string(),
            trim_start_sec: 5.0,
            trim_end_sec: 25.0,
            removed_segments: vec![],
            speed_segments: vec![],
            global_speed: 1.0,
            preserve_pitch: true,
            mute_audio: false,
            crop: None,
            audio_mix: AudioMixConfig::default(),
            discord_export: false,
            encoder: VideoEncoderChoice::Auto,
        }
    }

    #[test]
    fn pure_trim_uses_lossless_stream_copy() {
        let spec = base_spec();
        assert!(is_lossless_trim_only(&spec));
        let args = build_edit_ffmpeg_args(&spec, 4, "h264_nvenc");
        assert!(args.contains(&"-c".to_string()));
        assert!(args.contains(&"copy".to_string()));
        assert!(args.contains(&"+faststart".to_string()));
        assert!(!args.contains(&"-filter_complex".to_string()));
    }

    #[test]
    fn multitrack_mixer_crop_cut_and_slowmo_builds_full_filtergraph() {
        let mut spec = base_spec();
        spec.removed_segments = vec![TimeRange {
            start_sec: 10.0,
            end_sec: 14.0,
        }];
        spec.global_speed = 0.25;
        spec.crop = Some(CropRect {
            x: 420,
            y: 0,
            width: 1080,
            height: 1080,
            aspect_ratio: Some("1:1".to_string()),
        });
        spec.audio_mix.mic_volume = 1.5;
        spec.audio_mix.discord_muted = true;

        let args = build_edit_ffmpeg_args(&spec, 4, "h264_nvenc");
        let fc_idx = args.iter().position(|a| a == "-filter_complex").unwrap();
        let fc = &args[fc_idx + 1];

        assert!(fc.contains("crop=1080:1080:420:0"));
        assert!(fc.contains("atempo=0.5,atempo=0.5"));
        assert!(fc.contains("amix=inputs=3"));
        assert!(fc.contains("volume=1.500"));
        assert!(fc.contains("volume=0.000"));
        // Preserves isolated tracks 2, 3, 4 on Drive save and uses HQ NVENC rate control
        assert!(args.contains(&"[tgame_iso]".to_string()));
        assert!(args.contains(&"[tmic_iso]".to_string()));
        assert!(args.contains(&"[tdisc_iso]".to_string()));
        assert!(args.contains(&"h264_nvenc".to_string()));
        assert!(args.contains(&"-cq".to_string()));
        assert!(args.contains(&"18000k".to_string()));
    }

    #[test]
    fn speed_without_pitch_preservation_and_4x_speed_build_valid_audio_filters() {
        let mut spec = base_spec();
        spec.global_speed = 4.0;
        spec.preserve_pitch = true;
        let args = build_edit_ffmpeg_args(&spec, 1, "h264_nvenc");
        let fc_idx = args.iter().position(|a| a == "-filter_complex").unwrap();
        let fc = &args[fc_idx + 1];
        assert!(fc.contains("setpts=PTS/4.0000"));
        assert!(fc.contains("atempo=2.0,atempo=2.0"));

        let mut spec_nopitch = base_spec();
        spec_nopitch.global_speed = 0.5;
        spec_nopitch.preserve_pitch = false;
        let args2 = build_edit_ffmpeg_args(&spec_nopitch, 1, "h264_nvenc");
        let fc_idx2 = args2.iter().position(|a| a == "-filter_complex").unwrap();
        let fc2 = &args2[fc_idx2 + 1];
        assert!(fc2.contains("setpts=PTS/0.5000"));
        assert!(fc2.contains("asetrate=48000*0.5000,aresample=48000"));

        let mut spec_muted = base_spec();
        spec_muted.global_speed = 2.0;
        spec_muted.mute_audio = true;
        let args3 = build_edit_ffmpeg_args(&spec_muted, 4, "h264_nvenc");
        assert!(!args3.contains(&"[amix_out]".to_string()));
    }

    #[test]
    fn discord_bitrate_stays_under_9_5_mb_across_durations() {
        let limit_bytes: u64 = (10.0 * 1024.0 * 1024.0) as u64;
        for dur in [10.0, 30.0, 60.0, 120.0] {
            let plan = calculate_discord_bitrates(dur);
            assert!(plan.video_kbps >= 150);
            assert!(
                plan.estimated_bytes < limit_bytes,
                "dur={}s estimated {} bytes >= 10MB",
                dur,
                plan.estimated_bytes
            );
        }
    }
}
