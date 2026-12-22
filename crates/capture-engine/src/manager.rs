use chrono::Utc;
use parking_lot::Mutex;
use shared::{CaptureState, CaptureStatus, LocalConfig, MediaType, ScreenshotFormat};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::encoder::{
    configure_hidden_command, detect_best_encoder, encoder_name, encoder_preset_args,
    resolution_scale_filter,
};
use crate::game_detect::{detect_active_game, find_process_pid_by_name, DetectedGame};
use crate::hotkeys::{parse_vk, start_global_hotkeys, HotkeyAction, HotkeyBindings};
use crate::ring_buffer::{AudioTrackRingBuffer, EncodedChunk, VideoRingBuffer};
use crate::sounds::{play_feedback_sound, FeedbackSound};
use crate::wasapi::mux_multitrack_clip;
use crate::wgc::{run_wgc_window_capture, save_screenshot_frame, CapturedFrame};

#[derive(Debug, Clone)]
pub struct CapturedArtifact {
    pub id: String,
    pub temp_file_path: PathBuf,
    pub temp_thumbnail_path: PathBuf,
    pub media_type: MediaType,
    pub title: String,
    pub game_name: String,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub fps: Option<f32>,
    pub audio_tracks: i32,
}

pub struct CaptureManager {
    config: Arc<Mutex<LocalConfig>>,
    status: Arc<Mutex<CaptureStatus>>,
    bindings: Arc<Mutex<HotkeyBindings>>,
    video_rb: Arc<Mutex<VideoRingBuffer>>,
    game_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    mic_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    discord_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    latest_frame: Arc<Mutex<Option<CapturedFrame>>>,
    active_game: Arc<Mutex<Option<DetectedGame>>>,
    stop_all: Arc<AtomicBool>,
    ffmpeg_path: String,
    detected_encoder: String,
}

impl CaptureManager {
    pub fn start(
        initial_config: LocalConfig,
        ffmpeg_path: String,
        runtime_handle: tokio::runtime::Handle,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<CapturedArtifact>) {
        let max_secs = initial_config
            .capture
            .short_clip_secs
            .max(initial_config.capture.long_clip_secs);
        let detected_encoder = detect_best_encoder(&ffmpeg_path);

        let bindings = Arc::new(Mutex::new(HotkeyBindings {
            short_clip_vk: parse_vk(&initial_config.capture.hotkey_short_clip).unwrap_or(0x77),
            long_clip_vk: parse_vk(&initial_config.capture.hotkey_long_clip).unwrap_or(0x78),
            screenshot_vk: parse_vk(&initial_config.capture.hotkey_screenshot).unwrap_or(0x76),
        }));

        let mut initial_status = CaptureStatus::default();
        initial_status.encoder_in_use =
            encoder_name(initial_config.video.encoder, &detected_encoder);

        let mgr = Arc::new(Self {
            config: Arc::new(Mutex::new(initial_config)),
            status: Arc::new(Mutex::new(initial_status)),
            bindings: bindings.clone(),
            video_rb: Arc::new(Mutex::new(VideoRingBuffer::new(max_secs))),
            game_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            mic_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            discord_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            latest_frame: Arc::new(Mutex::new(None)),
            active_game: Arc::new(Mutex::new(None)),
            stop_all: Arc::new(AtomicBool::new(false)),
            ffmpeg_path,
            detected_encoder,
        });

        let (artifact_tx, artifact_rx) = mpsc::unbounded_channel();

        // Start global hotkeys listener
        let mut hk_rx = start_global_hotkeys(bindings, mgr.stop_all.clone());
        let mgr_hk = mgr.clone();
        let tx_hk = artifact_tx.clone();
        let hk_handle = runtime_handle.clone();
        runtime_handle.spawn(async move {
            while let Some(action) = hk_rx.recv().await {
                let m = mgr_hk.clone();
                let tx = tx_hk.clone();
                hk_handle.spawn_blocking(move || {
                    m.handle_hotkey(action, &tx);
                });
            }
        });

        // Start background game watcher & capture loop
        let mgr_watch = mgr.clone();
        std::thread::spawn(move || {
            mgr_watch.game_watch_loop();
        });

        (mgr, artifact_rx)
    }

    pub fn update_config(&self, new_cfg: LocalConfig) {
        let max_secs = new_cfg
            .capture
            .short_clip_secs
            .max(new_cfg.capture.long_clip_secs);
        self.video_rb.lock().set_max_seconds(max_secs);
        self.game_audio_rb.lock().set_max_seconds(max_secs);
        self.mic_audio_rb.lock().set_max_seconds(max_secs);
        self.discord_audio_rb.lock().set_max_seconds(max_secs);

        {
            let mut b = self.bindings.lock();
            if let Some(vk) = parse_vk(&new_cfg.capture.hotkey_short_clip) {
                b.short_clip_vk = vk;
            }
            if let Some(vk) = parse_vk(&new_cfg.capture.hotkey_long_clip) {
                b.long_clip_vk = vk;
            }
            if let Some(vk) = parse_vk(&new_cfg.capture.hotkey_screenshot) {
                b.screenshot_vk = vk;
            }
        }

        let enc = encoder_name(new_cfg.video.encoder, &self.detected_encoder);
        self.status.lock().encoder_in_use = enc;
        *self.config.lock() = new_cfg;
    }

    pub fn status(&self, pending_uploads: usize) -> CaptureStatus {
        let mut st = self.status.lock().clone();
        st.buffer_seconds = self.video_rb.lock().buffered_seconds();
        st.pending_uploads = pending_uploads;
        st
    }

    pub fn detected_encoder(&self) -> &str {
        &self.detected_encoder
    }

    pub fn shutdown(&self) {
        self.stop_all.store(true, Ordering::Relaxed);
    }

    fn game_watch_loop(self: Arc<Self>) {
        let mut session_stop: Option<Arc<AtomicBool>> = None;
        let mut current_hwnd: Option<isize> = None;

        while !self.stop_all.load(Ordering::Relaxed) {
            let aliases = self.config.lock().capture.game_aliases.clone();
            let detected = detect_active_game(&aliases);

            match (detected, current_hwnd) {
                (Some(game), Some(prev_hwnd)) if game.hwnd == prev_hwnd => {
                    // Still capturing same game
                }
                (Some(game), _) => {
                    if let Some(stop) = session_stop.take() {
                        stop.store(true, Ordering::Relaxed);
                    }
                    self.video_rb.lock().clear();
                    self.game_audio_rb.lock().clear();
                    self.mic_audio_rb.lock().clear();
                    self.discord_audio_rb.lock().clear();
                    *self.latest_frame.lock() = None;

                    let stop = Arc::new(AtomicBool::new(false));
                    session_stop = Some(stop.clone());
                    current_hwnd = Some(game.hwnd);
                    *self.active_game.lock() = Some(game.clone());

                    {
                        let mut st = self.status.lock();
                        st.state = CaptureState::Recording;
                        st.active_game = Some(game.game_name.clone());
                        st.active_process = Some(game.exe_name.clone());
                        st.last_error = None;
                    }

                    self.start_game_session(game, stop);
                }
                (None, Some(_)) => {
                    if let Some(stop) = session_stop.take() {
                        stop.store(true, Ordering::Relaxed);
                    }
                    current_hwnd = None;
                    *self.active_game.lock() = None;
                    *self.latest_frame.lock() = None;
                    {
                        let mut st = self.status.lock();
                        st.state = CaptureState::Idle;
                        st.active_game = None;
                        st.active_process = None;
                    }
                }
                (None, None) => {}
            }

            std::thread::sleep(std::time::Duration::from_millis(1200));
        }

        if let Some(stop) = session_stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn start_game_session(&self, game: DetectedGame, stop: Arc<AtomicBool>) {
        let cfg = self.config.lock().clone();
        let ffmpeg_path = self.ffmpeg_path.clone();
        let enc = encoder_name(cfg.video.encoder, &self.detected_encoder);
        let fps = cfg.video.fps.clamp(30, 120);
        let bitrate = cfg.video.bitrate_kbps.clamp(2000, 50_000);
        let scale = resolution_scale_filter(cfg.video.resolution);

        // Spawn FFmpeg raw BGRA -> MPEG-TS ring buffer encoder
        let video_rb = self.video_rb.clone();
        let latest_frame = self.latest_frame.clone();
        let stop_video = stop.clone();
        let status_ref = self.status.clone();

        std::thread::spawn(move || {
            let mut cmd = Command::new(&ffmpeg_path);
            configure_hidden_command(&mut cmd);
            let mut args = vec![
                "-hide_banner".to_string(),
                "-loglevel".to_string(),
                "error".to_string(),
                "-f".to_string(),
                "rawvideo".to_string(),
                "-pix_fmt".to_string(),
                "bgra".to_string(),
                "-s".to_string(),
                format!("{}x{}", game.width, game.height),
                "-r".to_string(),
                fps.to_string(),
                "-i".to_string(),
                "pipe:0".to_string(),
            ];
            if let Some(vf) = scale {
                args.extend(["-vf".to_string(), vf.to_string()]);
            }
            args.extend(["-c:v".to_string(), enc.clone()]);
            for p in encoder_preset_args(&enc) {
                args.push(p.to_string());
            }
            args.extend([
                "-b:v".to_string(),
                format!("{}k", bitrate),
                "-g".to_string(),
                fps.to_string(),
                "-keyint_min".to_string(),
                fps.to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-f".to_string(),
                "mpegts".to_string(),
                "pipe:1".to_string(),
            ]);

            cmd.args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());

            let Ok(mut child) = cmd.spawn() else {
                status_ref.lock().last_error =
                    Some("Impossible de lancer l'encodeur FFmpeg".to_string());
                return;
            };

            let mut stdin = child.stdin.take();
            let stdout = child.stdout.take();
            let stop_reader = stop_video.clone();
            let rb_reader = video_rb.clone();

            if let Some(mut out) = stdout {
                std::thread::spawn(move || {
                    let mut buf = vec![0u8; 64 * 1024];
                    let mut pending = Vec::new();
                    let mut last_flush = Instant::now();
                    while !stop_reader.load(Ordering::Relaxed) {
                        match out.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                pending.extend_from_slice(&buf[..n]);
                                if last_flush.elapsed().as_millis() >= 1000 {
                                    let elapsed_ms = last_flush.elapsed().as_millis() as u32;
                                    let bytes = std::mem::take(&mut pending);
                                    rb_reader.lock().push(EncodedChunk {
                                        timestamp: Instant::now(),
                                        duration_ms: elapsed_ms.max(250),
                                        is_keyframe: true,
                                        bytes,
                                    });
                                    last_flush = Instant::now();
                                }
                            }
                            Err(_) => break,
                        }
                    }
                });
            }

            let res = run_wgc_window_capture(
                game.hwnd,
                stop_video.clone(),
                latest_frame,
                move |frame| {
                    if let Some(ref mut pipe) = stdin {
                        if frame.width == game.width && frame.height == game.height {
                            let _ = pipe.write_all(&frame.bgra);
                        }
                    }
                },
            );

            if let Err(e) = res {
                let mut st = status_ref.lock();
                st.state = CaptureState::Error;
                st.last_error = Some(e.to_string());
            }

            let _ = child.kill();
            let _ = child.wait();
        });

        // Start WASAPI multi-track audio capture threads (Windows)
        #[cfg(windows)]
        {
            if cfg.audio.capture_game_audio {
                let rb = self.game_audio_rb.clone();
                let st = stop.clone();
                let pid = game.pid;
                std::thread::spawn(move || {
                    let _ = crate::wasapi::run_wasapi_process_loopback(pid, st, rb);
                });
            }

            if cfg.audio.capture_mic_audio {
                let rb = self.mic_audio_rb.clone();
                let st = stop.clone();
                let mic_id = cfg.audio.mic_device_id.clone();
                std::thread::spawn(move || {
                    let _ = crate::wasapi::run_wasapi_mic_capture(mic_id, st, rb);
                });
            }

            if cfg.audio.capture_discord_audio {
                let rb = self.discord_audio_rb.clone();
                let st = stop.clone();
                let disc_exe = cfg.audio.discord_process_name.clone();
                std::thread::spawn(move || {
                    if let Some(dpid) = find_process_pid_by_name(&disc_exe) {
                        let _ = crate::wasapi::run_wasapi_process_loopback(dpid, st, rb);
                    }
                });
            }
        }
    }

    fn handle_hotkey(
        &self,
        action: HotkeyAction,
        artifact_tx: &mpsc::UnboundedSender<CapturedArtifact>,
    ) {
        let cfg = self.config.lock().clone();
        let active = self.active_game.lock().clone();
        let Some(game) = active else {
            // Strict rule: NEVER fall back to desktop; play discrete Error sound.
            play_feedback_sound(
                FeedbackSound::Error,
                cfg.feedback.sounds_enabled,
                cfg.feedback.sound_volume,
            );
            return;
        };

        let temp_dir = std::env::temp_dir().join("ClipThat");
        let _ = std::fs::create_dir_all(&temp_dir);
        let id = Uuid::new_v4().to_string();
        let timestamp_label = Utc::now().format("%d/%m %H:%M").to_string();

        match action {
            HotkeyAction::Screenshot => {
                let frame_opt = self.latest_frame.lock().clone();
                let Some(frame) = frame_opt else {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                };

                let ext = match cfg.capture.screenshot_format {
                    ScreenshotFormat::Png => "png",
                    ScreenshotFormat::Webp => "webp",
                };
                let out_path = temp_dir.join(format!("{id}.{ext}"));
                let thumb_path = temp_dir.join(format!("{id}_thumb.{ext}"));
                if save_screenshot_frame(&frame, &out_path, cfg.capture.screenshot_format).is_err()
                {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }
                let _ = std::fs::copy(&out_path, &thumb_path);
                let file_size_bytes = std::fs::metadata(&out_path)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);

                play_feedback_sound(
                    FeedbackSound::Screenshot,
                    cfg.feedback.sounds_enabled,
                    cfg.feedback.sound_volume,
                );

                let _ = artifact_tx.send(CapturedArtifact {
                    id,
                    temp_file_path: out_path,
                    temp_thumbnail_path: thumb_path,
                    media_type: MediaType::Screenshot,
                    title: format!("{} — Capture {}", game.game_name, timestamp_label),
                    game_name: game.game_name,
                    duration_ms: None,
                    file_size_bytes,
                    width: frame.width as i32,
                    height: frame.height as i32,
                    fps: None,
                    audio_tracks: 0,
                });
            }
            HotkeyAction::ShortClip | HotkeyAction::LongClip => {
                let secs = match action {
                    HotkeyAction::ShortClip => cfg.capture.short_clip_secs,
                    _ => cfg.capture.long_clip_secs,
                };
                let sound = match action {
                    HotkeyAction::ShortClip => FeedbackSound::ShortClip,
                    _ => FeedbackSound::LongClip,
                };

                let video_bytes = match self.video_rb.lock().extract_last_seconds(secs) {
                    Ok(b) if !b.is_empty() => b,
                    _ => {
                        play_feedback_sound(
                            FeedbackSound::Error,
                            cfg.feedback.sounds_enabled,
                            cfg.feedback.sound_volume,
                        );
                        return;
                    }
                };

                let game_wav = self.game_audio_rb.lock().extract_wav_bytes(secs);
                let mic_wav = self.mic_audio_rb.lock().extract_wav_bytes(secs);
                let disc_wav = self.discord_audio_rb.lock().extract_wav_bytes(secs);

                let ts_path = temp_dir.join(format!("{id}_raw.ts"));
                let g_path = temp_dir.join(format!("{id}_game.wav"));
                let m_path = temp_dir.join(format!("{id}_mic.wav"));
                let d_path = temp_dir.join(format!("{id}_discord.wav"));
                let mp4_path = temp_dir.join(format!("{id}.mp4"));
                let thumb_path = temp_dir.join(format!("{id}_thumb.jpg"));

                let write_ok = std::fs::write(&ts_path, &video_bytes).is_ok()
                    && std::fs::write(&g_path, &game_wav).is_ok()
                    && std::fs::write(&m_path, &mic_wav).is_ok()
                    && std::fs::write(&d_path, &disc_wav).is_ok();

                if !write_ok {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }

                self.status.lock().state = CaptureState::Saving;
                let mux_res = mux_multitrack_clip(
                    &self.ffmpeg_path,
                    &ts_path,
                    &g_path,
                    &m_path,
                    &d_path,
                    &mp4_path,
                    &thumb_path,
                );
                let _ = std::fs::remove_file(&ts_path);
                let _ = std::fs::remove_file(&g_path);
                let _ = std::fs::remove_file(&m_path);
                let _ = std::fs::remove_file(&d_path);
                self.status.lock().state = CaptureState::Recording;

                if mux_res.is_err() {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }

                let file_size_bytes = std::fs::metadata(&mp4_path)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);

                play_feedback_sound(
                    sound,
                    cfg.feedback.sounds_enabled,
                    cfg.feedback.sound_volume,
                );

                let _ = artifact_tx.send(CapturedArtifact {
                    id,
                    temp_file_path: mp4_path,
                    temp_thumbnail_path: thumb_path,
                    media_type: MediaType::Clip,
                    title: format!("{} — {}", game.game_name, timestamp_label),
                    game_name: game.game_name,
                    duration_ms: Some((secs as i64) * 1000),
                    file_size_bytes,
                    width: game.width as i32,
                    height: game.height as i32,
                    fps: Some(cfg.video.fps as f32),
                    audio_tracks: 4,
                });
            }
        }
    }
}
