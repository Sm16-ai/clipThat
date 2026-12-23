use chrono::{Local, Utc};
use parking_lot::Mutex;
use shared::{CaptureState, CaptureStatus, LocalConfig, MediaType, ScreenshotFormat};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::editor::probe_media;
use crate::encoder::{
    build_ddagrab_ffmpeg_args, configure_capture_command, detect_best_encoder,
    detect_ddagrab_support, detect_display_color_mode, encoder_live_capture_args, encoder_name,
    live_capture_bitrate_plan_for_profile, resolution_scale_filter, BT709_COLOR_OUTPUT_ARGS,
    BT709_SETPARAMS_FILTER,
};
use crate::game_detect::{detect_active_game, find_process_pid_by_name, DetectedGame};
use crate::hotkeys::{parse_vk, start_global_hotkeys, HotkeyAction, HotkeyBindings};
use crate::ring_buffer::{
    encode_pcm_i16_to_wav, ts_chunk_contains_keyframe, AudioTrackRingBuffer, EncodedChunk,
    VideoRingBuffer, DEFAULT_VIDEO_RING_MAX_BYTES,
};
use crate::sounds::{play_feedback_sound, FeedbackSound};
use crate::wasapi::{generate_clip_thumbnail, mux_multitrack_clip};
use crate::wgc::{
    capture_single_wgc_frame, is_frame_all_black, run_wgc_window_capture, save_screenshot_frame,
    save_screenshot_thumbnail, CapturedFrame,
};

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

/// RAII wrapper ensuring an `ffmpeg.exe` child process is always terminated and reaped on drop
/// so no orphan/zombie capture processes can ever accumulate.
struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn kill_and_wait(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_and_wait();
    }
}

fn derive_ffprobe_path(ffmpeg_path: &str) -> String {
    let p = PathBuf::from(ffmpeg_path);
    if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
        let lower = fname.to_lowercase();
        if lower.contains("ffmpeg") {
            let replaced = lower.replace("ffmpeg", "ffprobe");
            let candidate = p.with_file_name(replaced);
            if candidate.exists() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    "ffprobe".to_string()
}

pub struct CaptureManager {
    config: Arc<Mutex<LocalConfig>>,
    status: Arc<Mutex<CaptureStatus>>,
    bindings: Arc<Mutex<HotkeyBindings>>,
    video_rb: Arc<Mutex<VideoRingBuffer>>,
    game_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    mic_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    discord_audio_rb: Arc<Mutex<AudioTrackRingBuffer>>,
    latest_frame: Arc<Mutex<Option<Arc<CapturedFrame>>>>,
    active_game: Arc<Mutex<Option<DetectedGame>>>,
    stop_all: Arc<AtomicBool>,
    session_restart: Arc<AtomicBool>,
    ffmpeg_path: String,
    ffprobe_path: String,
    detected_encoder: String,
    ddagrab_available: bool,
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
        let ddagrab_available = detect_ddagrab_support(&ffmpeg_path, &detected_encoder);
        let ffprobe_path = derive_ffprobe_path(&ffmpeg_path);

        let bindings = Arc::new(Mutex::new(HotkeyBindings {
            short_clip_vk: parse_vk(&initial_config.capture.hotkey_short_clip).unwrap_or(0x77),
            long_clip_vk: parse_vk(&initial_config.capture.hotkey_long_clip).unwrap_or(0x78),
            screenshot_vk: parse_vk(&initial_config.capture.hotkey_screenshot).unwrap_or(0x76),
        }));

        let mut initial_status = CaptureStatus::default();
        initial_status.encoder_in_use =
            encoder_name(initial_config.video.encoder, &detected_encoder);

        let max_bytes = if initial_config.performance.profile.is_eco() {
            120 * 1024 * 1024
        } else {
            DEFAULT_VIDEO_RING_MAX_BYTES
        };

        let mgr = Arc::new(Self {
            config: Arc::new(Mutex::new(initial_config)),
            status: Arc::new(Mutex::new(initial_status)),
            bindings: bindings.clone(),
            video_rb: Arc::new(Mutex::new(VideoRingBuffer::with_max_bytes(max_secs, max_bytes))),
            game_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            mic_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            discord_audio_rb: Arc::new(Mutex::new(AudioTrackRingBuffer::new(max_secs, 48_000, 2))),
            latest_frame: Arc::new(Mutex::new(None)),
            active_game: Arc::new(Mutex::new(None)),
            stop_all: Arc::new(AtomicBool::new(false)),
            session_restart: Arc::new(AtomicBool::new(false)),
            ffmpeg_path,
            ffprobe_path,
            detected_encoder,
            ddagrab_available,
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
        let needs_restart = {
            let prev = self.config.lock();
            prev.video.resolution != new_cfg.video.resolution
                || prev.video.fps != new_cfg.video.fps
                || prev.video.bitrate_kbps != new_cfg.video.bitrate_kbps
                || prev.video.encoder != new_cfg.video.encoder
                || prev.audio.mic_device_id != new_cfg.audio.mic_device_id
                || prev.audio.discord_process_name != new_cfg.audio.discord_process_name
                || prev.audio.capture_game_audio != new_cfg.audio.capture_game_audio
                || prev.audio.capture_mic_audio != new_cfg.audio.capture_mic_audio
                || prev.audio.capture_discord_audio != new_cfg.audio.capture_discord_audio
                || prev.performance.profile != new_cfg.performance.profile
        };

        let max_secs = new_cfg
            .capture
            .short_clip_secs
            .max(new_cfg.capture.long_clip_secs);
        let max_bytes = if new_cfg.performance.profile.is_eco() {
            120 * 1024 * 1024
        } else {
            DEFAULT_VIDEO_RING_MAX_BYTES
        };
        {
            let mut vrb = self.video_rb.lock();
            vrb.set_max_seconds(max_secs);
            vrb.set_max_bytes(max_bytes);
        }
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

        if needs_restart {
            self.session_restart.store(true, Ordering::Relaxed);
        }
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

    pub fn active_game_name(&self) -> Option<String> {
        self.active_game.lock().as_ref().map(|g| g.game_name.clone())
    }

    pub fn shutdown(&self) {
        self.stop_all.store(true, Ordering::Relaxed);
    }

    fn game_watch_loop(self: Arc<Self>) {
        let mut session_stop: Option<Arc<AtomicBool>> = None;
        let mut video_thread: Option<JoinHandle<()>> = None;
        let mut current_hwnd: Option<isize> = None;

        let stop_previous = |stop_opt: &mut Option<Arc<AtomicBool>>,
                             handle_opt: &mut Option<JoinHandle<()>>| {
            if let Some(stop) = stop_opt.take() {
                stop.store(true, Ordering::Relaxed);
            }
            if let Some(handle) = handle_opt.take() {
                let _ = handle.join();
            }
        };

        while !self.stop_all.load(Ordering::Relaxed) {
            let restart_now = self.session_restart.swap(false, Ordering::Relaxed);
            if restart_now {
                stop_previous(&mut session_stop, &mut video_thread);
                current_hwnd = None;
            }

            let aliases = self.config.lock().capture.game_aliases.clone();
            let detected = detect_active_game(&aliases);

            match (detected, current_hwnd) {
                (Some(game), Some(prev_hwnd)) if game.hwnd == prev_hwnd => {
                    // Still capturing same game
                }
                (Some(game), _) => {
                    stop_previous(&mut session_stop, &mut video_thread);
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

                    video_thread = Some(self.start_game_session(game, stop));
                }
                (None, Some(_)) => {
                    stop_previous(&mut session_stop, &mut video_thread);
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

            std::thread::sleep(Duration::from_millis(1200));
        }

        stop_previous(&mut session_stop, &mut video_thread);
    }

    fn start_game_session(&self, game: DetectedGame, stop: Arc<AtomicBool>) -> JoinHandle<()> {
        let cfg = self.config.lock().clone();
        let ffmpeg_path = self.ffmpeg_path.clone();
        let enc = encoder_name(cfg.video.encoder, &self.detected_encoder);
        let fps = cfg.video.fps.clamp(30, 120);
        let resolution = cfg.video.resolution;
        let user_bitrate = cfg.video.bitrate_kbps;
        let perf_profile = cfg.performance.profile;
        let low_priority = perf_profile.low_priority_ffmpeg();

        let video_rb = self.video_rb.clone();
        let latest_frame = self.latest_frame.clone();
        let status_ref = self.status.clone();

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

        let use_ddagrab = self.ddagrab_available && (enc == "h264_nvenc" || enc == "hevc_nvenc");
        if use_ddagrab {
            // PRIMARY PATH: 100% GPU zero-copy DXGI Desktop Duplication (ddagrab) -> D3D11 -> NVENC
            // Zero continuous WGC thread, zero raw BGRA pipe, zero CPU swscale, zero RAM frame copies!
            let stop_video = stop.clone();
            std::thread::spawn(move || {
                let crop_region = if !game.is_fullscreen_or_borderless {
                    let ox = (game.window_left - game.monitor_left).max(0);
                    let oy = (game.window_top - game.monitor_top).max(0);
                    let max_w = game.monitor_width.saturating_sub(ox as u32);
                    let max_h = game.monitor_height.saturating_sub(oy as u32);
                    let w = game.width.min(max_w);
                    let h = game.height.min(max_h);
                    if w >= 320 && h >= 240 {
                        Some((ox, oy, w, h))
                    } else {
                        None
                    }
                } else {
                    None
                };

                let src_h = crop_region.map(|(_, _, _, h)| h).unwrap_or(game.monitor_height);
                let color_mode = detect_display_color_mode(&ffmpeg_path, game.monitor_output_idx);
                let args = build_ddagrab_ffmpeg_args(
                    game.monitor_output_idx,
                    crop_region,
                    src_h,
                    fps,
                    resolution,
                    user_bitrate,
                    &enc,
                    perf_profile,
                    color_mode,
                );

                let mut cmd = Command::new(&ffmpeg_path);
                configure_capture_command(&mut cmd, low_priority);
                cmd.args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        let mut st = status_ref.lock();
                        st.state = CaptureState::Error;
                        st.last_error = Some(format!("Impossible de lancer FFmpeg ddagrab: {e}"));
                        return;
                    }
                };

                let stdout = child.stdout.take();
                let mut guard = ChildGuard::new(child);
                let stop_reader = stop_video.clone();
                let rb_reader = video_rb.clone();

                let reader_handle = stdout.map(|out| {
                    std::thread::spawn(move || {
                        read_mpegts_into_ring_buffer(out, rb_reader, stop_reader);
                    })
                });

                // Poll stop flag cleanly; terminate ffmpeg immediately when game closes or config changes
                while !stop_video.load(Ordering::Relaxed) {
                    if let Some(ref mut c) = guard.0 {
                        if let Ok(Some(_)) = c.try_wait() {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }

                guard.kill_and_wait();
                if let Some(rh) = reader_handle {
                    let _ = rh.join();
                }
            })
        } else {
            // FALLBACK PATH: Rate-limited WGC (strictly capped to target_fps) + bounded pipe (-thread_queue_size 4)
            let session_frame: Arc<Mutex<Option<Arc<CapturedFrame>>>> = Arc::new(Mutex::new(None));
            let stop_wgc = stop.clone();
            let sf_writer = session_frame.clone();
            let lf_wgc = latest_frame;
            let st_wgc = status_ref.clone();
            let hwnd = game.hwnd;
            std::thread::spawn(move || {
                let res =
                    run_wgc_window_capture(hwnd, fps, stop_wgc.clone(), lf_wgc, move |frame| {
                        *sf_writer.lock() = Some(frame);
                    });
                if let Err(e) = res {
                    let mut st = st_wgc.lock();
                    st.state = CaptureState::Error;
                    st.last_error = Some(e.to_string());
                    stop_wgc.store(true, Ordering::Relaxed);
                }
            });

            let stop_pacer = stop;
            std::thread::spawn(move || {
                let frame_interval = Duration::from_secs_f64(1.0 / fps as f64);
                let mut active_enc: Option<(u32, u32, ChildGuard, ChildStdin, Arc<AtomicBool>)> =
                    None;
                let mut next_tick = Instant::now();

                while !stop_pacer.load(Ordering::Relaxed) {
                    let frame_opt = session_frame.lock().clone();
                    let Some(frame) = frame_opt else {
                        std::thread::sleep(Duration::from_millis(8));
                        next_tick = Instant::now();
                        continue;
                    };

                    let needs_spawn = match &active_enc {
                        Some((w, h, _, _, _)) => *w != frame.width || *h != frame.height,
                        None => true,
                    };
                    if needs_spawn {
                        if let Some((_, _, mut old_guard, old_stdin, old_stop)) = active_enc.take()
                        {
                            old_stop.store(true, Ordering::Relaxed);
                            drop(old_stdin);
                            old_guard.kill_and_wait();
                        }

                        match spawn_rawvideo_fallback_encoder(
                            &ffmpeg_path,
                            frame.width,
                            frame.height,
                            fps,
                            resolution,
                            user_bitrate,
                            &enc,
                            perf_profile,
                            video_rb.clone(),
                            stop_pacer.clone(),
                        ) {
                            Ok((guard, stdin, reader_stop)) => {
                                active_enc =
                                    Some((frame.width, frame.height, guard, stdin, reader_stop));
                                next_tick = Instant::now();
                            }
                            Err(err) => {
                                status_ref.lock().last_error = Some(err);
                                std::thread::sleep(Duration::from_millis(500));
                                continue;
                            }
                        }
                    }

                    let now = Instant::now();
                    if now < next_tick {
                        std::thread::sleep(next_tick - now);
                    }

                    if let Some((_, _, _, ref mut stdin, _)) = active_enc {
                        if stdin.write_all(&frame.bgra).is_err() {
                            if let Some((_, _, mut old_guard, old_stdin, old_stop)) =
                                active_enc.take()
                            {
                                old_stop.store(true, Ordering::Relaxed);
                                drop(old_stdin);
                                old_guard.kill_and_wait();
                            }
                            continue;
                        }
                    }

                    let after = Instant::now();
                    next_tick += frame_interval;
                    if next_tick + frame_interval < after {
                        next_tick = after;
                    }
                }

                if let Some((_, _, mut guard, stdin, reader_stop)) = active_enc.take() {
                    reader_stop.store(true, Ordering::Relaxed);
                    drop(stdin);
                    guard.kill_and_wait();
                }
            })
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
        let timestamp_label = format_title_timestamp(&cfg.system.timezone);
        let live_game_name = detect_active_game(&cfg.capture.game_aliases)
            .map(|g| g.game_name)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| game.game_name.clone());

        match action {
            HotkeyAction::Screenshot => {
                // Immediate non-blocking confirmation sound on hotkey receipt
                play_feedback_sound(
                    FeedbackSound::Screenshot,
                    cfg.feedback.sounds_enabled,
                    cfg.feedback.sound_volume,
                );

                // Use cached non-black frame if WGC fallback is active, otherwise grab a single frame on demand
                let cached = self.latest_frame.lock().clone().filter(|f| {
                    !is_frame_all_black(&f.bgra, f.width, f.height)
                });
                let frame = match cached {
                    Some(arc_f) => (*arc_f).clone(),
                    None => match capture_single_wgc_frame(game.hwnd, Duration::from_millis(600)) {
                        Ok(f) => f,
                        Err(_) => {
                            play_feedback_sound(
                                FeedbackSound::Error,
                                cfg.feedback.sounds_enabled,
                                cfg.feedback.sound_volume,
                            );
                            return;
                        }
                    },
                };

                let ext = match cfg.capture.screenshot_format {
                    ScreenshotFormat::Png => "png",
                    ScreenshotFormat::Webp => "webp",
                };
                let out_path = temp_dir.join(format!("{id}.{ext}"));
                let thumb_path = temp_dir.join(format!("{id}_thumb.jpg"));
                if save_screenshot_frame(&frame, &out_path, cfg.capture.screenshot_format).is_err()
                {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }
                let _ = save_screenshot_thumbnail(&frame, &thumb_path, 640);
                let file_size_bytes = std::fs::metadata(&out_path)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);

                let _ = artifact_tx.send(CapturedArtifact {
                    id,
                    temp_file_path: out_path,
                    temp_thumbnail_path: thumb_path,
                    media_type: MediaType::Screenshot,
                    title: format!("{} — Capture {}", live_game_name, timestamp_label),
                    game_name: live_game_name,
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

                let (video_bytes, extracted_ms) =
                    match self.video_rb.lock().extract_last_seconds_with_duration(secs) {
                        Ok((b, ms)) if !b.is_empty() => (b, ms),
                        _ => {
                            play_feedback_sound(
                                FeedbackSound::Error,
                                cfg.feedback.sounds_enabled,
                                cfg.feedback.sound_volume,
                            );
                            return;
                        }
                    };

                // Immediate non-blocking confirmation sound on hotkey receipt
                play_feedback_sound(
                    sound,
                    cfg.feedback.sounds_enabled,
                    cfg.feedback.sound_volume,
                );

                // Snapshot PCM slices quickly under short locks (encode WAV headers outside lock)
                let (game_pcm, game_sr, game_ch) = {
                    let rb = self.game_audio_rb.lock();
                    (rb.extract_last_ms(extracted_ms), rb.sample_rate, rb.channels)
                };
                let (mic_pcm, mic_sr, mic_ch) = {
                    let rb = self.mic_audio_rb.lock();
                    (rb.extract_last_ms(extracted_ms), rb.sample_rate, rb.channels)
                };
                let (disc_pcm, disc_sr, disc_ch) = {
                    let rb = self.discord_audio_rb.lock();
                    (rb.extract_last_ms(extracted_ms), rb.sample_rate, rb.channels)
                };

                let ts_path = temp_dir.join(format!("{id}_raw.ts"));
                let g_path = temp_dir.join(format!("{id}_game.wav"));
                let m_path = temp_dir.join(format!("{id}_mic.wav"));
                let d_path = temp_dir.join(format!("{id}_discord.wav"));
                let mp4_path = temp_dir.join(format!("{id}.mp4"));
                let thumb_path = temp_dir.join(format!("{id}_thumb.jpg"));

                if std::fs::write(&ts_path, &video_bytes).is_err() {
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }

                // Refine audio trim to exact probed TS video duration so A/V match 1:1
                let exact_audio_ms = probe_media(&self.ffprobe_path, &ts_path)
                    .ok()
                    .map(|(dur, _, _, _)| (dur * 1000.0).round() as u64)
                    .filter(|&ms| ms >= 500)
                    .unwrap_or(extracted_ms);

                let trim_pcm_tail = |pcm: &[i16], sr: u32, ch: u16, target_ms: u64| -> Vec<i16> {
                    let frames = ((target_ms as u128 * sr as u128) / 1000) as usize;
                    let wanted = frames * (ch as usize);
                    if pcm.len() >= wanted {
                        pcm[pcm.len() - wanted..].to_vec()
                    } else {
                        let mut out = vec![0i16; wanted - pcm.len()];
                        out.extend_from_slice(pcm);
                        out
                    }
                };

                let game_wav = encode_pcm_i16_to_wav(
                    &trim_pcm_tail(&game_pcm, game_sr, game_ch, exact_audio_ms),
                    game_sr,
                    game_ch,
                );
                let mic_wav = encode_pcm_i16_to_wav(
                    &trim_pcm_tail(&mic_pcm, mic_sr, mic_ch, exact_audio_ms),
                    mic_sr,
                    mic_ch,
                );
                let disc_wav = encode_pcm_i16_to_wav(
                    &trim_pcm_tail(&disc_pcm, disc_sr, disc_ch, exact_audio_ms),
                    disc_sr,
                    disc_ch,
                );

                let write_ok = std::fs::write(&g_path, &game_wav).is_ok()
                    && std::fs::write(&m_path, &mic_wav).is_ok()
                    && std::fs::write(&d_path, &disc_wav).is_ok();

                if !write_ok {
                    let _ = std::fs::remove_file(&ts_path);
                    play_feedback_sound(
                        FeedbackSound::Error,
                        cfg.feedback.sounds_enabled,
                        cfg.feedback.sound_volume,
                    );
                    return;
                }

                // Pure stream-copy video muxing (-c:v copy, zero video re-encoding)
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

                let (probed_dur, probed_w, probed_h, probed_audio) =
                    probe_media(&self.ffprobe_path, &mp4_path).unwrap_or((
                        exact_audio_ms as f64 / 1000.0,
                        game.width,
                        game.height,
                        4,
                    ));

                if !thumb_path.exists()
                    || std::fs::metadata(&thumb_path)
                        .map(|m| m.len() < 256)
                        .unwrap_or(true)
                {
                    let _ = generate_clip_thumbnail(
                        &self.ffmpeg_path,
                        &mp4_path,
                        probed_dur,
                        &thumb_path,
                    );
                }

                let file_size_bytes = std::fs::metadata(&mp4_path)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);

                let _ = artifact_tx.send(CapturedArtifact {
                    id,
                    temp_file_path: mp4_path,
                    temp_thumbnail_path: thumb_path,
                    media_type: MediaType::Clip,
                    title: format!("{} — {}", live_game_name, timestamp_label),
                    game_name: live_game_name,
                    duration_ms: Some((probed_dur * 1000.0).round() as i64),
                    file_size_bytes,
                    width: probed_w as i32,
                    height: probed_h as i32,
                    fps: Some(cfg.video.fps as f32),
                    audio_tracks: probed_audio.max(1) as i32,
                });
            }
        }
    }
}

fn read_mpegts_into_ring_buffer<R: Read>(
    mut out: R,
    video_rb: Arc<Mutex<VideoRingBuffer>>,
    stop_flag: Arc<AtomicBool>,
) {
    const TS_PKT: usize = 188;
    let mut buf = vec![0u8; 64 * 1024];
    let mut pending: Vec<u8> = Vec::with_capacity(256 * 1024);
    let mut last_flush = Instant::now();

    while !stop_flag.load(Ordering::Relaxed) {
        match out.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                pending.extend_from_slice(&buf[..n]);
                let aligned_len = (pending.len() / TS_PKT) * TS_PKT;
                if aligned_len >= TS_PKT && last_flush.elapsed() >= Duration::from_millis(300) {
                    let elapsed_ms = last_flush.elapsed().as_millis() as u32;
                    let remainder = pending.split_off(aligned_len);
                    let chunk_bytes = std::mem::replace(&mut pending, remainder);
                    let is_kf = ts_chunk_contains_keyframe(&chunk_bytes);
                    video_rb.lock().push(EncodedChunk {
                        timestamp: Instant::now(),
                        duration_ms: elapsed_ms.max(50),
                        is_keyframe: is_kf,
                        bytes: chunk_bytes,
                    });
                    last_flush = Instant::now();
                }
            }
            Err(_) => break,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_rawvideo_fallback_encoder(
    ffmpeg_path: &str,
    src_w: u32,
    src_h: u32,
    fps: u32,
    resolution: shared::VideoResolution,
    user_bitrate_kbps: u32,
    enc: &str,
    perf_profile: shared::PerformanceProfile,
    video_rb: Arc<Mutex<VideoRingBuffer>>,
    session_stop: Arc<AtomicBool>,
) -> Result<(ChildGuard, ChildStdin, Arc<AtomicBool>), String> {
    let (target_kbps, maxrate_kbps, bufsize_kbps, cq) =
        live_capture_bitrate_plan_for_profile(resolution, fps, user_bitrate_kbps, perf_profile);
    let mut vf_parts = vec!["setpts=PTS-STARTPTS".to_string()];
    if let Some(scale) = resolution_scale_filter(resolution, src_w, src_h) {
        vf_parts.push(format!(
            "{scale}:in_range=full:out_range=tv:out_color_matrix=bt709"
        ));
    } else {
        vf_parts.push("scale=in_range=full:out_range=tv:out_color_matrix=bt709".to_string());
    }
    vf_parts.push("format=yuv420p".to_string());
    vf_parts.push(BT709_SETPARAMS_FILTER.to_string());

    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-thread_queue_size".to_string(),
        "4".to_string(),
        "-use_wallclock_as_timestamps".to_string(),
        "1".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "bgra".to_string(),
        "-s".to_string(),
        format!("{src_w}x{src_h}"),
        "-i".to_string(),
        "pipe:0".to_string(),
        "-vf".to_string(),
        vf_parts.join(","),
        "-c:v".to_string(),
        enc.to_string(),
    ];
    args.extend(encoder_live_capture_args(
        enc,
        target_kbps,
        maxrate_kbps,
        bufsize_kbps,
        cq,
    ));
    args.extend(BT709_COLOR_OUTPUT_ARGS.iter().map(|s| (*s).to_string()));
    args.extend([
        "-fps_mode".to_string(),
        "cfr".to_string(),
        "-r".to_string(),
        fps.to_string(),
        "-g".to_string(),
        (fps * 2).to_string(),
        "-keyint_min".to_string(),
        fps.to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-mpegts_flags".to_string(),
        "+resend_headers".to_string(),
        "-f".to_string(),
        "mpegts".to_string(),
        "pipe:1".to_string(),
    ]);

    let mut cmd = Command::new(ffmpeg_path);
    configure_capture_command(&mut cmd, perf_profile.low_priority_ffmpeg());
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Impossible de lancer l'encodeur FFmpeg: {e}"))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Pipe stdin FFmpeg indisponible".to_string())?;
    let stdout = child.stdout.take();
    let reader_stop = Arc::new(AtomicBool::new(false));

    if let Some(out) = stdout {
        let stop_r = reader_stop.clone();
        let stop_s = session_stop;
        std::thread::spawn(move || {
            let combined = Arc::new(AtomicBool::new(false));
            let c_clone = combined.clone();
            let sr = stop_r.clone();
            let ss = stop_s.clone();
            std::thread::spawn(move || {
                while !sr.load(Ordering::Relaxed) && !ss.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                c_clone.store(true, Ordering::Relaxed);
            });
            read_mpegts_into_ring_buffer(out, video_rb, combined);
        });
    }

    Ok((ChildGuard::new(child), stdin, reader_stop))
}

/// Formats `DD/MM HH:MM` in the user's configured IANA timezone (or local system timezone if `"auto"`).
fn format_title_timestamp(timezone: &str) -> String {
    let tz_trimmed = timezone.trim();
    if !tz_trimmed.is_empty() && !tz_trimmed.eq_ignore_ascii_case("auto") {
        if let Ok(tz) = tz_trimmed.parse::<chrono_tz::Tz>() {
            return Utc::now().with_timezone(&tz).format("%d/%m %H:%M").to_string();
        }
    }
    Local::now().format("%d/%m %H:%M").to_string()
}
