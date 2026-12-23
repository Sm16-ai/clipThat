use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use bytes::Bytes;
use capture_engine::{CaptureManager, CapturedArtifact, RlStatsClient};
use futures_util::stream;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use shared::{
    ConfirmUploadRequest, LocalConfig, MediaType, ResumableUploadInitRequest,
    ResumableUploadInitResponse, RlApiConnectionState, UploadQueueStatus,
};
use std::collections::VecDeque;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::Notify;

use crate::credentials::get_session_token;

const PAUSED_FOR_GAME_SENTINEL: &str = "__PAUSED_FOR_GAME__";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingUploadItem {
    pub id: String,
    pub temp_file_path: PathBuf,
    pub temp_thumbnail_path: Option<PathBuf>,
    pub media_type: MediaType,
    pub title: String,
    pub game_name: String,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub fps: Option<f32>,
    pub audio_tracks: i32,
    pub replace_media_id: Option<String>,
    /// Persisted Google Drive resumable upload URL for seamless resume across disconnects
    pub resumable_url: Option<String>,
    pub assigned_media_id: Option<String>,
    pub assigned_drive_file_id: Option<String>,
}

fn queue_file_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("ClipThat");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("pending_uploads.json")
}

pub struct UploadQueue {
    items: Mutex<VecDeque<PendingUploadItem>>,
    active_title: Mutex<Option<String>>,
    active_progress_pct: Mutex<Option<u8>>,
    last_error: Mutex<Option<String>>,
    pause_reason: Mutex<Option<String>>,
    paused_for_game: AtomicBool,
    force_send_once: AtomicBool,
    /// Dynamic hot-swappable rate limit in bytes/sec (`0` = unlimited).
    rate_limit_bps: Arc<AtomicU64>,
    bytes_sent: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    current_speed_bps: Arc<AtomicU64>,
    batch_total: AtomicUsize,
    batch_done: AtomicUsize,
    config: Arc<Mutex<LocalConfig>>,
    capture: Arc<CaptureManager>,
    rl_stats: Arc<RlStatsClient>,
    app_handle: AppHandle,
    notify: Notify,
    http: reqwest::Client,
}

impl UploadQueue {
    pub fn new(
        app_handle: AppHandle,
        config: Arc<Mutex<LocalConfig>>,
        capture: Arc<CaptureManager>,
        rl_stats: Arc<RlStatsClient>,
        runtime_handle: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let mut initial = VecDeque::new();
        if let Ok(text) = std::fs::read_to_string(queue_file_path()) {
            if let Ok(saved) = serde_json::from_str::<Vec<PendingUploadItem>>(&text) {
                for item in saved {
                    if item.temp_file_path.exists() {
                        initial.push_back(item);
                    }
                }
            }
        }
        let initial_len = initial.len();
        let initial_rate = config
            .lock()
            .performance
            .effective_upload_rate_limit_bytes_per_sec()
            .unwrap_or(0);

        let q = Arc::new(Self {
            items: Mutex::new(initial),
            active_title: Mutex::new(None),
            active_progress_pct: Mutex::new(None),
            last_error: Mutex::new(None),
            pause_reason: Mutex::new(None),
            paused_for_game: AtomicBool::new(false),
            force_send_once: AtomicBool::new(false),
            rate_limit_bps: Arc::new(AtomicU64::new(initial_rate)),
            bytes_sent: Arc::new(AtomicU64::new(0)),
            total_bytes: Arc::new(AtomicU64::new(0)),
            current_speed_bps: Arc::new(AtomicU64::new(0)),
            batch_total: AtomicUsize::new(initial_len),
            batch_done: AtomicUsize::new(0),
            config,
            capture,
            rl_stats: rl_stats.clone(),
            app_handle,
            notify: Notify::new(),
            http: reqwest::Client::builder()
                .user_agent(concat!("ClipThat-Desktop/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("reqwest desktop client"),
        });

        let q_worker = q.clone();
        runtime_handle.spawn(async move {
            q_worker.worker_loop().await;
        });

        // Watch Rocket League Stats API transitions to wake/pause uploads and notify UI immediately
        let q_rl = q.clone();
        let mut rl_rx = rl_stats.subscribe();
        runtime_handle.spawn(async move {
            while rl_rx.changed().await.is_ok() {
                q_rl.notify.notify_one();
                q_rl.emit_status();
            }
        });

        q
    }

    pub fn enqueue_artifact(&self, art: CapturedArtifact) {
        self.enqueue(PendingUploadItem {
            id: art.id,
            temp_file_path: art.temp_file_path,
            temp_thumbnail_path: Some(art.temp_thumbnail_path),
            media_type: art.media_type,
            title: art.title,
            game_name: art.game_name,
            duration_ms: art.duration_ms,
            file_size_bytes: art.file_size_bytes,
            width: art.width,
            height: art.height,
            fps: art.fps,
            audio_tracks: art.audio_tracks,
            replace_media_id: None,
            resumable_url: None,
            assigned_media_id: None,
            assigned_drive_file_id: None,
        });
    }

    pub fn enqueue(&self, item: PendingUploadItem) {
        {
            let mut list = self.items.lock();
            if list.is_empty() {
                self.batch_done.store(0, Ordering::SeqCst);
                self.batch_total.store(1, Ordering::SeqCst);
            } else {
                self.batch_total.fetch_add(1, Ordering::SeqCst);
            }
            list.push_back(item);
            self.persist_locked(&list);
        }
        self.notify.notify_one();
        self.emit_status();
    }

    /// Hot-updates the live upload rate limit and pause state without interrupting any active transfer.
    pub fn notify_config_changed(&self) {
        let new_bps = self
            .config
            .lock()
            .performance
            .effective_upload_rate_limit_bytes_per_sec()
            .unwrap_or(0);
        self.rate_limit_bps.store(new_bps, Ordering::Relaxed);
        self.notify.notify_one();
        self.emit_status();
    }

    pub fn force_send_now(&self) {
        self.force_send_once.store(true, Ordering::SeqCst);
        self.paused_for_game.store(false, Ordering::SeqCst);
        *self.pause_reason.lock() = None;
        self.notify.notify_one();
        self.emit_status();
    }

    fn evaluate_pause_reason(&self) -> Option<String> {
        if self.force_send_once.load(Ordering::SeqCst) {
            return None;
        }
        let perf = self.config.lock().performance.clone();
        if perf.pause_uploads_in_rl_match && self.rl_stats.state() == RlApiConnectionState::InMatch
        {
            return Some("En match Rocket League".to_string());
        }
        if perf.pause_uploads_while_gaming {
            if let Some(game) = self.capture.active_game_name() {
                return Some(format!("Jeu en cours ({game})"));
            }
        }
        None
    }

    pub fn status(&self) -> UploadQueueStatus {
        let pending_count = self.items.lock().len();
        let rate_limit_kbps = self
            .config
            .lock()
            .performance
            .effective_upload_rate_limit_kbps();
        let done = self.batch_done.load(Ordering::Relaxed);
        let total_batch = self.batch_total.load(Ordering::Relaxed).max(pending_count);
        let queue_index = if pending_count > 0 {
            (done + 1).min(total_batch.max(1))
        } else {
            0
        };

        UploadQueueStatus {
            pending_count,
            active_upload_title: self.active_title.lock().clone(),
            last_error: self.last_error.lock().clone(),
            paused_for_game: self.paused_for_game.load(Ordering::SeqCst),
            active_game_name: self.capture.active_game_name(),
            active_progress_percent: *self.active_progress_pct.lock(),
            rate_limit_kbps,
            bytes_sent: self.bytes_sent.load(Ordering::Relaxed),
            total_bytes: self.total_bytes.load(Ordering::Relaxed),
            current_speed_bps: self.current_speed_bps.load(Ordering::Relaxed),
            pause_reason: self.pause_reason.lock().clone(),
            rl_api_state: self.rl_stats.state(),
            queue_index,
            queue_total: if pending_count > 0 { total_batch } else { 0 },
        }
    }

    pub fn emit_status(&self) {
        let _ = self.app_handle.emit("upload-progress", self.status());
    }

    fn persist_locked(&self, list: &VecDeque<PendingUploadItem>) {
        let vec: Vec<&PendingUploadItem> = list.iter().collect();
        if let Ok(json) = serde_json::to_string_pretty(&vec) {
            let _ = std::fs::write(queue_file_path(), json);
        }
    }

    async fn worker_loop(self: Arc<Self>) {
        let mut backoff_secs = 5u64;

        loop {
            let next = self.items.lock().front().cloned();
            let Some(mut item) = next else {
                self.force_send_once.store(false, Ordering::SeqCst);
                self.paused_for_game.store(false, Ordering::SeqCst);
                self.batch_done.store(0, Ordering::SeqCst);
                self.batch_total.store(0, Ordering::SeqCst);
                self.bytes_sent.store(0, Ordering::Relaxed);
                self.total_bytes.store(0, Ordering::Relaxed);
                self.current_speed_bps.store(0, Ordering::Relaxed);
                *self.active_title.lock() = None;
                *self.active_progress_pct.lock() = None;
                *self.pause_reason.lock() = None;
                self.emit_status();
                self.notify.notified().await;
                continue;
            };

            if !item.temp_file_path.exists() {
                let mut list = self.items.lock();
                list.pop_front();
                self.persist_locked(&list);
                self.emit_status();
                continue;
            }

            if let Some(reason) = self.evaluate_pause_reason() {
                self.paused_for_game.store(true, Ordering::SeqCst);
                self.current_speed_bps.store(0, Ordering::Relaxed);
                *self.pause_reason.lock() = Some(reason);
                *self.active_title.lock() = Some(item.title.clone());
                self.emit_status();
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(1200)) => {}
                    _ = self.notify.notified() => {}
                }
                continue;
            }

            self.paused_for_game.store(false, Ordering::SeqCst);
            *self.pause_reason.lock() = None;
            *self.active_title.lock() = Some(item.title.clone());
            *self.active_progress_pct.lock() = Some(0);
            self.bytes_sent.store(0, Ordering::Relaxed);
            self.total_bytes
                .store(item.file_size_bytes.max(0) as u64, Ordering::Relaxed);
            self.emit_status();

            match self.process_item(&mut item).await {
                Ok(()) => {
                    backoff_secs = 5;
                    *self.last_error.lock() = None;
                    *self.active_progress_pct.lock() = Some(100);
                    self.current_speed_bps.store(0, Ordering::Relaxed);
                    // Immediately delete local temporary files upon server 200 OK confirmation!
                    let _ = std::fs::remove_file(&item.temp_file_path);
                    if let Some(ref tp) = item.temp_thumbnail_path {
                        let _ = std::fs::remove_file(tp);
                    }
                    let mut list = self.items.lock();
                    list.pop_front();
                    self.batch_done.fetch_add(1, Ordering::SeqCst);
                    self.persist_locked(&list);
                    drop(list);
                    self.emit_status();
                    tracing::info!("Uploaded & purged temp media: {}", item.title);
                }
                Err(err) if err == PAUSED_FOR_GAME_SENTINEL => {
                    let reason = self
                        .evaluate_pause_reason()
                        .unwrap_or_else(|| "En jeu".to_string());
                    self.paused_for_game.store(true, Ordering::SeqCst);
                    self.current_speed_bps.store(0, Ordering::Relaxed);
                    *self.pause_reason.lock() = Some(reason);
                    // Persist resumable URL so upload resumes from exact byte offset once game/match ends
                    {
                        let mut list = self.items.lock();
                        if let Some(front) = list.front_mut() {
                            *front = item;
                        }
                        self.persist_locked(&list);
                    }
                    self.emit_status();
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(1200)) => {}
                        _ = self.notify.notified() => {}
                    }
                }
                Err(err) => {
                    tracing::warn!("Upload failed (retrying in {}s): {}", backoff_secs, err);
                    *self.last_error.lock() = Some(err);
                    *self.active_progress_pct.lock() = None;
                    self.current_speed_bps.store(0, Ordering::Relaxed);
                    // Persist updated resumable URL if we got one
                    {
                        let mut list = self.items.lock();
                        if let Some(front) = list.front_mut() {
                            *front = item;
                        }
                        self.persist_locked(&list);
                    }
                    self.emit_status();
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
                        _ = self.notify.notified() => {}
                    }
                    backoff_secs = (backoff_secs * 2).min(60);
                }
            }
        }
    }

    async fn process_item(&self, item: &mut PendingUploadItem) -> Result<(), String> {
        let token = get_session_token()?
            .ok_or_else(|| "Non connecté : en attente d'authentification".to_string())?;
        let server_url = self
            .config
            .lock()
            .server_url
            .trim_end_matches('/')
            .to_string();

        let total_size = tokio::fs::metadata(&item.temp_file_path)
            .await
            .map_err(|e| format!("Lecture métadonnées fichier temporaire échouée: {e}"))?
            .len() as i64;
        item.file_size_bytes = total_size;
        self.total_bytes
            .store(total_size.max(0) as u64, Ordering::Relaxed);

        let (mime_type, ext) = match item.media_type {
            MediaType::Clip => ("video/mp4", "mp4"),
            MediaType::Screenshot => {
                if item
                    .temp_file_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("webp"))
                    .unwrap_or(false)
                {
                    ("image/webp", "webp")
                } else {
                    ("image/png", "png")
                }
            }
        };

        // Step 1: Request resumable upload URL from ClipThat server
        if item.resumable_url.is_none() {
            let init_req = ResumableUploadInitRequest {
                filename: format!("{}.{}", item.id, ext),
                mime_type: mime_type.to_string(),
                file_size_bytes: total_size,
                media_type: item.media_type,
                replace_media_id: item.replace_media_id.clone(),
            };
            let resp = self
                .http
                .post(format!("{server_url}/api/media/upload-init"))
                .bearer_auth(&token)
                .json(&init_req)
                .send()
                .await
                .map_err(|e| format!("Connexion serveur échouée: {e}"))?;
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("upload-init refusé: {txt}"));
            }
            let init_resp: ResumableUploadInitResponse = resp
                .json()
                .await
                .map_err(|e| format!("JSON upload-init invalide: {e}"))?;
            item.resumable_url = Some(init_resp.upload_url);
            item.assigned_media_id = Some(init_resp.media_id);
            item.assigned_drive_file_id = init_resp.drive_file_id;
        }

        // Step 2: Stream file from disk with hot-swappable rate limiting (reads AtomicU64 on every slice)
        let upload_url = item.resumable_url.clone().unwrap();
        let drive_file_id = self
            .upload_to_drive_resumable(
                &upload_url,
                mime_type,
                &item.temp_file_path,
                total_size as usize,
            )
            .await?;

        // Step 3: Confirm metadata + thumbnail to ClipThat server
        let (thumb_b64, thumb_ext) = if let Some(ref tp) = item.temp_thumbnail_path {
            if let Ok(tb) = tokio::fs::read(tp).await {
                let te = tp
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("jpg")
                    .to_string();
                (Some(STANDARD.encode(tb)), Some(te))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let confirm_req = ConfirmUploadRequest {
            media_id: item
                .assigned_media_id
                .clone()
                .unwrap_or_else(|| item.id.clone()),
            drive_file_id,
            media_type: item.media_type,
            title: item.title.clone(),
            game_name: item.game_name.clone(),
            duration_ms: item.duration_ms,
            file_size_bytes: total_size,
            width: item.width,
            height: item.height,
            fps: item.fps,
            audio_tracks: item.audio_tracks,
            thumbnail_base64: thumb_b64,
            thumbnail_ext: thumb_ext,
            replace_existing: item.replace_media_id.is_some(),
        };

        let confirm_resp = self
            .http
            .post(format!("{server_url}/api/media/confirm"))
            .bearer_auth(&token)
            .json(&confirm_req)
            .send()
            .await
            .map_err(|e| format!("Confirmation serveur échouée: {e}"))?;

        if !confirm_resp.status().is_success() {
            let txt = confirm_resp.text().await.unwrap_or_default();
            return Err(format!("Confirmation serveur refusée: {txt}"));
        }

        Ok(())
    }

    async fn upload_to_drive_resumable(
        &self,
        upload_url: &str,
        mime_type: &str,
        file_path: &Path,
        total: usize,
    ) -> Result<String, String> {
        if total == 0 {
            return Err("Fichier vide".to_string());
        }

        // Probe current uploaded offset if resuming after a disconnect or game/match pause
        let mut offset = 0usize;
        if let Ok(probe) = self
            .http
            .put(upload_url)
            .header("Content-Range", format!("bytes */{total}"))
            .header("Content-Length", "0")
            .send()
            .await
        {
            if probe.status().as_u16() == 308 {
                if let Some(range) = probe.headers().get("range").and_then(|v| v.to_str().ok()) {
                    if let Some(end_str) = range.split('-').nth(1) {
                        if let Ok(end_pos) = end_str.parse::<usize>() {
                            offset = (end_pos + 1).min(total);
                        }
                    }
                }
            } else if probe.status().is_success() {
                let body: serde_json::Value = probe.json().await.unwrap_or_default();
                if let Some(id) = body["id"].as_str() {
                    return Ok(id.to_string());
                }
            }
        }

        let mut file = tokio::fs::File::open(file_path)
            .await
            .map_err(|e| format!("Ouverture fichier temporaire échouée: {e}"))?;
        if offset > 0 {
            file.seek(SeekFrom::Start(offset as u64))
                .await
                .map_err(|e| format!("Seek fichier temporaire échoué: {e}"))?;
            self.bytes_sent.store(offset as u64, Ordering::Relaxed);
            let pct = ((offset as u128 * 100) / (total as u128)).min(99) as u8;
            *self.active_progress_pct.lock() = Some(pct);
            self.emit_status();
        }

        while offset < total {
            if self.evaluate_pause_reason().is_some() {
                return Err(PAUSED_FOR_GAME_SENTINEL.to_string());
            }

            let cur_bps = self.rate_limit_bps.load(Ordering::Relaxed);
            // Google Drive resumable chunks MUST be multiples of 256 KiB (except final chunk).
            let chunk_size: usize = if cur_bps > 0 && cur_bps <= 300 * 1024 {
                256 * 1024 // Eco (~250 KiB/s)
            } else if cur_bps > 0 && cur_bps <= 2 * 1024 * 1024 {
                512 * 1024 // Balanced / moderate custom
            } else {
                2 * 1024 * 1024 // High custom / Max (still responsive to hot speed changes!)
            };

            let chunk_len = (total - offset).min(chunk_size);
            let mut chunk = vec![0u8; chunk_len];
            file.read_exact(&mut chunk)
                .await
                .map_err(|e| format!("Lecture chunk disque échouée: {e}"))?;
            let end = offset + chunk_len;
            let content_range = format!("bytes {}-{}/{}", offset, end - 1, total);

            // Stream every chunk in 16–32 KiB slices while reading `rate_limit_bps` dynamically!
            // Switching profile (e.g. Level 1 -> Level 4 5 Mo/s or Level 3 Max) takes effect
            // instantaneously on the very next slice WITHOUT aborting or restarting the upload.
            let rate_atomic = self.rate_limit_bps.clone();
            let bytes_sent_atomic = self.bytes_sent.clone();
            let speed_atomic = self.current_speed_bps.clone();
            let app_clone = self.app_handle.clone();
            let base_status = self.status();
            let chunk_start_offset = offset as u64;
            let total_u64 = total as u64;
            let bytes = Bytes::from(chunk);

            let init_state = (bytes, 0usize, Instant::now(), 0u64, Instant::now());
            let throttled_stream = stream::unfold(
                init_state,
                move |(buf, pos, mut win_start, mut win_bytes, mut last_emit)| {
                    let rate_atomic = rate_atomic.clone();
                    let bytes_sent_atomic = bytes_sent_atomic.clone();
                    let speed_atomic = speed_atomic.clone();
                    let app_clone = app_clone.clone();
                    let mut st_template = base_status.clone();
                    async move {
                        if pos >= buf.len() {
                            return None;
                        }
                        let bps = rate_atomic.load(Ordering::Relaxed);
                        let slice_size: usize = if bps > 0 && bps <= 400 * 1024 {
                            16 * 1024
                        } else {
                            32 * 1024
                        };
                        let next_end = (pos + slice_size).min(buf.len());
                        let piece = buf.slice(pos..next_end);
                        let piece_len = piece.len() as u64;

                        if pos > 0 && bps > 0 {
                            let delay_ms = ((piece_len * 1000) / bps.max(1)).max(1);
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }

                        let sent_now = chunk_start_offset + next_end as u64;
                        bytes_sent_atomic.store(sent_now, Ordering::Relaxed);
                        win_bytes += piece_len;
                        let elapsed = win_start.elapsed();
                        if elapsed >= Duration::from_millis(250) {
                            let spd = ((win_bytes as f64) / elapsed.as_secs_f64()).round() as u64;
                            speed_atomic.store(spd, Ordering::Relaxed);
                            win_start = Instant::now();
                            win_bytes = 0;
                        }

                        if last_emit.elapsed() >= Duration::from_millis(250) {
                            let pct = ((sent_now as u128 * 100) / (total_u64.max(1) as u128))
                                .min(99) as u8;
                            st_template.bytes_sent = sent_now;
                            st_template.total_bytes = total_u64;
                            st_template.active_progress_percent = Some(pct);
                            st_template.current_speed_bps = speed_atomic.load(Ordering::Relaxed);
                            let _ = app_clone.emit("upload-progress", &st_template);
                            last_emit = Instant::now();
                        }

                        Some((
                            Ok::<Bytes, std::io::Error>(piece),
                            (buf, next_end, win_start, win_bytes, last_emit),
                        ))
                    }
                },
            );

            let chunk_start = Instant::now();
            let resp = self
                .http
                .put(upload_url)
                .header("Content-Type", mime_type)
                .header("Content-Length", chunk_len.to_string())
                .header("Content-Range", content_range)
                .body(reqwest::Body::wrap_stream(throttled_stream))
                .send()
                .await
                .map_err(|e| format!("Envoi chunk Google Drive échoué: {e}"))?;

            let chunk_elapsed = chunk_start.elapsed().as_secs_f64().max(0.001);
            let measured_bps = (chunk_len as f64 / chunk_elapsed).round() as u64;
            self.current_speed_bps
                .store(measured_bps, Ordering::Relaxed);

            let status = resp.status().as_u16();
            if status == 308 {
                offset = end;
                self.bytes_sent.store(offset as u64, Ordering::Relaxed);
                let next_pct = ((offset as u128 * 100) / (total as u128)).min(99) as u8;
                *self.active_progress_pct.lock() = Some(next_pct);
                self.emit_status();
                continue;
            }
            if status == 200 || status == 201 {
                self.bytes_sent.store(total as u64, Ordering::Relaxed);
                let body: serde_json::Value = resp
                    .json()
                    .await
                    .map_err(|e| format!("Réponse JSON Drive invalide: {e}"))?;
                let id = body["id"]
                    .as_str()
                    .ok_or_else(|| "Google Drive n'a pas renvoyé d'ID fichier".to_string())?;
                return Ok(id.to_string());
            }
            let txt = resp.text().await.unwrap_or_default();
            return Err(format!("Google Drive upload erreur HTTP {status}: {txt}"));
        }

        Err("Upload Google Drive terminé sans réponse finale".to_string())
    }
}
