use capture_engine::{
    configure_rl_stats_api_ini, demux_audio_tracks, generate_clip_thumbnail, generate_filmstrip,
    list_audio_devices as engine_list_audio, play_feedback_sound, probe_media, run_edit_job,
    CaptureManager, FeedbackSound, RlStatsClient,
};
use parking_lot::Mutex;
use serde::Deserialize;
use shared::{
    AudioDeviceInfo, CaptureStatus, DemuxedTracksInfo, EditJobSpec, LocalConfig, MediaType,
    RlApiConnectionState, RlApiSetupResult, UploadQueueStatus,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::clipboard::copy_file_to_clipboard;
use crate::config_store::save_local_config as persist_config;
use crate::credentials;
use crate::local_media::editor_temp_root;
use crate::tray::update_tray_and_window_title;
use crate::upload_queue::{PendingUploadItem, UploadQueue};

pub struct DesktopState {
    pub config: Arc<Mutex<LocalConfig>>,
    pub app_title: Arc<Mutex<String>>,
    pub allow_exit: Arc<AtomicBool>,
    pub pending_update_check: Arc<AtomicBool>,
    pub capture: Arc<CaptureManager>,
    pub rl_stats: Arc<RlStatsClient>,
    pub upload_queue: Arc<UploadQueue>,
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub local_media_port: u16,
    pub http: reqwest::Client,
}

#[tauri::command]
pub async fn save_session_token(token: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || credentials::save_session_token(&token))
        .await
        .map_err(|e| format!("Keyring task failed: {e}"))?
}

#[tauri::command]
pub async fn get_session_token() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(credentials::get_session_token)
        .await
        .map_err(|e| format!("Keyring task failed: {e}"))?
}

#[tauri::command]
pub async fn clear_session_token() -> Result<(), String> {
    tokio::task::spawn_blocking(credentials::clear_session_token)
        .await
        .map_err(|e| format!("Keyring task failed: {e}"))?
}

#[tauri::command]
pub fn set_profile_branding(
    app: AppHandle,
    state: State<'_, DesktopState>,
    app_title: String,
) -> Result<(), String> {
    *state.app_title.lock() = app_title.clone();
    update_tray_and_window_title(&app, &app_title);
    Ok(())
}

#[tauri::command]
pub fn get_local_config(state: State<'_, DesktopState>) -> LocalConfig {
    state.config.lock().clone()
}

#[tauri::command]
pub async fn save_local_config(
    state: State<'_, DesktopState>,
    config: LocalConfig,
) -> Result<(), String> {
    let cfg_disk = config.clone();
    tokio::task::spawn_blocking(move || persist_config(&cfg_disk))
        .await
        .map_err(|e| format!("Config save task failed: {e}"))??;
    *state.config.lock() = config.clone();
    state.capture.update_config(config);
    state.upload_queue.notify_config_changed();
    Ok(())
}

#[tauri::command]
pub fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    engine_list_audio().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_capture_status(state: State<'_, DesktopState>) -> CaptureStatus {
    let pending = state.upload_queue.status().pending_count;
    state.capture.status(pending)
}

#[tauri::command]
pub fn get_upload_queue_status(state: State<'_, DesktopState>) -> UploadQueueStatus {
    state.upload_queue.status()
}

#[tauri::command]
pub fn force_upload_queue_now(state: State<'_, DesktopState>) -> Result<(), String> {
    state.upload_queue.force_send_now();
    Ok(())
}

#[tauri::command]
pub fn consume_pending_update_check(state: State<'_, DesktopState>) -> bool {
    state.pending_update_check.swap(false, Ordering::SeqCst)
}

#[tauri::command]
pub async fn configure_rl_stats_api() -> Result<RlApiSetupResult, String> {
    tokio::task::spawn_blocking(configure_rl_stats_api_ini)
        .await
        .map_err(|e| format!("Tâche configuration API Rocket League échouée: {e}"))?
}

#[tauri::command]
pub fn get_rl_api_state(state: State<'_, DesktopState>) -> RlApiConnectionState {
    state.rl_stats.state()
}

#[tauri::command]
pub fn test_feedback_sound(state: State<'_, DesktopState>, kind: String) -> Result<(), String> {
    let cfg = state.config.lock().clone();
    let cue = match kind.as_str() {
        "short" => FeedbackSound::ShortClip,
        "long" => FeedbackSound::LongClip,
        "screenshot" => FeedbackSound::Screenshot,
        _ => FeedbackSound::Error,
    };
    play_feedback_sound(cue, true, cfg.feedback.sound_volume);
    Ok(())
}

#[tauri::command]
pub fn window_minimize(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.minimize();
    }
    Ok(())
}

#[tauri::command]
pub fn window_toggle_maximize(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let is_max = win.is_maximized().unwrap_or(false);
        if is_max {
            let _ = win.unmaximize();
        } else {
            let _ = win.maximize();
        }
    }
    Ok(())
}

/// Allows the Tauri updater / relaunch flow to close and restart the application cleanly.
#[tauri::command]
pub fn prepare_app_restart(state: State<'_, DesktopState>) -> Result<(), String> {
    state.allow_exit.store(true, Ordering::SeqCst);
    state.capture.shutdown();
    Ok(())
}

/// Restores tray close protection if an update installation fails before restart.
#[tauri::command]
pub fn cancel_app_restart(state: State<'_, DesktopState>) -> Result<(), String> {
    state.allow_exit.store(false, Ordering::SeqCst);
    Ok(())
}

/// Destroys WebView2 completely so the app consumes minimal RAM in the System Tray while gaming.
#[tauri::command]
pub fn window_close_to_tray(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    if state.config.lock().system.minimize_to_tray_on_close {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.destroy();
        }
    } else {
        state.allow_exit.store(true, Ordering::SeqCst);
        state.capture.shutdown();
        app.exit(0);
    }
    Ok(())
}

/// Downloads a clip into `%TEMP%\ClipThat\editor\<media_id>\`, generates filmstrip thumbnails,
/// and demuxes Tracks 2/3/4 with `-c copy` for live Web Audio API mixer preview.
#[tauri::command]
pub async fn prepare_clip_for_editor(
    state: State<'_, DesktopState>,
    media_id: String,
    stream_url: String,
) -> Result<DemuxedTracksInfo, String> {
    let work_dir = editor_temp_root().join(&media_id);
    tokio::fs::create_dir_all(&work_dir)
        .await
        .map_err(|e| format!("Création dossier éditeur échouée: {e}"))?;

    let local_video_path = work_dir.join("source.mp4");
    let full_url = if stream_url.starts_with("http://") || stream_url.starts_with("https://") {
        stream_url
    } else {
        let base = state.config.lock().server_url.trim_end_matches('/').to_string();
        format!("{base}{stream_url}")
    };

    if !local_video_path.exists() {
        let mut req = state.http.get(&full_url);
        if let Ok(Some(tok)) = credentials::get_session_token() {
            req = req.bearer_auth(tok);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Téléchargement clip éditeur échoué: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Téléchargement clip refusé (HTTP {})",
                resp.status()
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Lecture flux vidéo échouée: {e}"))?;
        tokio::fs::write(&local_video_path, &bytes)
            .await
            .map_err(|e| format!("Écriture vidéo temporaire échouée: {e}"))?;
    }

    let ffmpeg = state.ffmpeg_path.clone();
    let ffprobe = state.ffprobe_path.clone();
    let vid_path = local_video_path.clone();
    let wd = work_dir.clone();
    let port = state.local_media_port;
    let mid = media_id.clone();

    tokio::task::spawn_blocking(move || {
        let (duration_sec, width, height, audio_track_count) =
            probe_media(&ffprobe, &vid_path).unwrap_or((30.0, 1920, 1080, 1));

        let strip_files =
            generate_filmstrip(&ffmpeg, &vid_path, &wd, duration_sec, 14).unwrap_or_default();
        let filmstrip_urls: Vec<String> = strip_files
            .iter()
            .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
            .map(|fname| format!("http://127.0.0.1:{port}/editor/{mid}/{fname}"))
            .collect();

        let (game_p, mic_p, disc_p) = if audio_track_count >= 4 {
            demux_audio_tracks(&ffmpeg, &vid_path, &wd).unwrap_or((None, None, None))
        } else {
            (None, None, None)
        };

        let to_url = |opt: Option<PathBuf>| -> Option<String> {
            opt.and_then(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|f| format!("http://127.0.0.1:{port}/editor/{mid}/{f}"))
            })
        };

        Ok(DemuxedTracksInfo {
            media_id: mid.clone(),
            local_video_path: vid_path.to_string_lossy().to_string(),
            local_video_url: format!("http://127.0.0.1:{port}/editor/{mid}/source.mp4"),
            duration_sec,
            width,
            height,
            audio_track_count,
            filmstrip_urls,
            game_track_url: to_url(game_p),
            mic_track_url: to_url(mic_p),
            discord_track_url: to_url(disc_p),
        })
    })
    .await
    .map_err(|e| format!("Tâche éditeur interrompue: {e}"))?
}

#[derive(Deserialize)]
pub struct SaveEditedDriveRequest {
    pub spec: EditJobSpec,
    pub title: String,
    pub game_name: String,
    pub replace_existing: bool,
}

#[tauri::command]
pub async fn save_edited_clip_to_drive(
    app: AppHandle,
    state: State<'_, DesktopState>,
    req: SaveEditedDriveRequest,
) -> Result<String, String> {
    let job_id = Uuid::new_v4().to_string();
    let out_dir = editor_temp_root().join("renders");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_path = out_dir.join(format!("{job_id}.mp4"));
    let thumb_path = out_dir.join(format!("{job_id}_thumb.jpg"));

    let orig_media_id = req.spec.media_id.clone();
    let mut spec = req.spec;
    spec.output_path = out_path.to_string_lossy().to_string();
    spec.discord_export = false;

    let ffmpeg = state.ffmpeg_path.clone();
    let ffprobe = state.ffprobe_path.clone();
    let auto_enc = state.capture.detected_encoder().to_string();
    let app_ev = app.clone();
    let jid = job_id.clone();

    let (dur_sec, width, height, audio_tracks) = tokio::task::spawn_blocking(move || {
        let (_, _, _, in_audio) =
            probe_media(&ffprobe, PathBuf::from(&spec.input_path).as_path())
                .unwrap_or((30.0, 1920, 1080, 4));
        run_edit_job(&ffmpeg, &jid, &spec, in_audio, &auto_enc, |ev| {
            let _ = app_ev.emit("editor-progress", ev);
        })
        .map_err(|e| e.to_string())?;

        let probed = probe_media(&ffprobe, &out_path).unwrap_or((
            (spec.trim_end_sec - spec.trim_start_sec).max(1.0),
            1920,
            1080,
            in_audio,
        ));

        // Generate fresh representative non-black thumbnail for edited clip
        let _ = generate_clip_thumbnail(&ffmpeg, &out_path, probed.0, &thumb_path);

        Ok::<_, String>(probed)
    })
    .await
    .map_err(|e| e.to_string())??;

    let final_path = editor_temp_root()
        .join("renders")
        .join(format!("{job_id}.mp4"));
    let final_thumb = editor_temp_root()
        .join("renders")
        .join(format!("{job_id}_thumb.jpg"));
    let file_size = std::fs::metadata(&final_path)
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    state.upload_queue.enqueue(PendingUploadItem {
        id: job_id.clone(),
        temp_file_path: final_path,
        temp_thumbnail_path: if final_thumb.exists() {
            Some(final_thumb)
        } else {
            None
        },
        media_type: MediaType::Clip,
        title: req.title,
        game_name: req.game_name,
        duration_ms: Some((dur_sec * 1000.0) as i64),
        file_size_bytes: file_size,
        width: width as i32,
        height: height as i32,
        fps: Some(60.0),
        audio_tracks: audio_tracks as i32,
        replace_media_id: if req.replace_existing {
            Some(orig_media_id)
        } else {
            None
        },
        resumable_url: None,
        assigned_media_id: None,
        assigned_drive_file_id: None,
    });

    Ok(job_id)
}

#[derive(Deserialize)]
pub struct DiscordExportRequest {
    pub spec: EditJobSpec,
    pub title: String,
    pub copy_to_clipboard: bool,
}

#[tauri::command]
pub async fn export_discord_clip(
    app: AppHandle,
    state: State<'_, DesktopState>,
    req: DiscordExportRequest,
) -> Result<String, String> {
    let job_id = Uuid::new_v4().to_string();
    let export_dir = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::temp_dir().join("ClipThat"));
    let _ = std::fs::create_dir_all(&export_dir);

    let safe_title: String = req
        .title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let out_path = export_dir.join(format!("{}_discord.mp4", safe_title.trim()));

    let mut spec = req.spec;
    spec.output_path = out_path.to_string_lossy().to_string();
    spec.discord_export = true;

    let ffmpeg = state.ffmpeg_path.clone();
    let ffprobe = state.ffprobe_path.clone();
    let auto_enc = state.capture.detected_encoder().to_string();
    let app_ev = app.clone();
    let out_clone = out_path.clone();
    let copy_clip = req.copy_to_clipboard;

    tokio::task::spawn_blocking(move || {
        let (_, _, _, in_audio) =
            probe_media(&ffprobe, PathBuf::from(&spec.input_path).as_path())
                .unwrap_or((30.0, 1920, 1080, 4));
        run_edit_job(&ffmpeg, &job_id, &spec, in_audio, &auto_enc, |ev| {
            let _ = app_ev.emit("editor-progress", ev);
        })
        .map_err(|e| e.to_string())?;

        if copy_clip {
            copy_file_to_clipboard(&out_clone)?;
        }
        Ok::<_, String>(out_clone.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cleanup_editor_temp(media_id: String) -> Result<(), String> {
    let dir = editor_temp_root().join(media_id);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}
