use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use capture_engine::CapturedArtifact;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use shared::{
    ConfirmUploadRequest, LocalConfig, MediaType, ResumableUploadInitRequest,
    ResumableUploadInitResponse, UploadQueueStatus,
};
use std::collections::VecDeque;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::Notify;

use crate::credentials::get_session_token;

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
    last_error: Mutex<Option<String>>,
    config: Arc<Mutex<LocalConfig>>,
    notify: Notify,
    http: reqwest::Client,
}

impl UploadQueue {
    pub fn new(
        config: Arc<Mutex<LocalConfig>>,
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

        let q = Arc::new(Self {
            items: Mutex::new(initial),
            active_title: Mutex::new(None),
            last_error: Mutex::new(None),
            config,
            notify: Notify::new(),
            http: reqwest::Client::builder()
                .user_agent("ClipThat-Desktop/0.1")
                .build()
                .expect("reqwest desktop client"),
        });

        let q_worker = q.clone();
        runtime_handle.spawn(async move {
            q_worker.worker_loop().await;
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
            list.push_back(item);
            self.persist_locked(&list);
        }
        self.notify.notify_one();
    }

    pub fn status(&self) -> UploadQueueStatus {
        UploadQueueStatus {
            pending_count: self.items.lock().len(),
            active_upload_title: self.active_title.lock().clone(),
            last_error: self.last_error.lock().clone(),
        }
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
                *self.active_title.lock() = None;
                self.notify.notified().await;
                continue;
            };

            if !item.temp_file_path.exists() {
                let mut list = self.items.lock();
                list.pop_front();
                self.persist_locked(&list);
                continue;
            }

            *self.active_title.lock() = Some(item.title.clone());
            match self.process_item(&mut item).await {
                Ok(()) => {
                    backoff_secs = 5;
                    *self.last_error.lock() = None;
                    // Immediately delete local temporary files upon server 200 OK confirmation!
                    let _ = std::fs::remove_file(&item.temp_file_path);
                    if let Some(ref tp) = item.temp_thumbnail_path {
                        let _ = std::fs::remove_file(tp);
                    }
                    let mut list = self.items.lock();
                    list.pop_front();
                    self.persist_locked(&list);
                    tracing::info!("Uploaded & purged temp media: {}", item.title);
                }
                Err(err) => {
                    tracing::warn!("Upload failed (retrying in {}s): {}", backoff_secs, err);
                    *self.last_error.lock() = Some(err);
                    // Persist updated resumable URL if we got one
                    {
                        let mut list = self.items.lock();
                        if let Some(front) = list.front_mut() {
                            *front = item;
                        }
                        self.persist_locked(&list);
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)) => {}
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

        // Step 2: Stream file directly from disk in 4 MiB chunks to Google Drive resumable URL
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

        // Probe current uploaded offset if resuming after a disconnect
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

        // Stream directly from disk in 4 MiB chunks (multiple of 256 KiB as required by Google Drive API)
        let mut file = tokio::fs::File::open(file_path)
            .await
            .map_err(|e| format!("Ouverture fichier temporaire échouée: {e}"))?;
        if offset > 0 {
            file.seek(SeekFrom::Start(offset as u64))
                .await
                .map_err(|e| format!("Seek fichier temporaire échoué: {e}"))?;
        }

        const CHUNK_SIZE: usize = 4 * 1024 * 1024;
        while offset < total {
            let chunk_len = (total - offset).min(CHUNK_SIZE);
            let mut chunk = vec![0u8; chunk_len];
            file.read_exact(&mut chunk)
                .await
                .map_err(|e| format!("Lecture chunk disque échouée: {e}"))?;
            let end = offset + chunk_len;
            let content_range = format!("bytes {}-{}/{}", offset, end - 1, total);

            let resp = self
                .http
                .put(upload_url)
                .header("Content-Type", mime_type)
                .header("Content-Range", content_range)
                .body(chunk)
                .send()
                .await
                .map_err(|e| format!("Envoi chunk Google Drive échoué: {e}"))?;

            let status = resp.status().as_u16();
            if status == 308 {
                offset = end;
                continue;
            }
            if status == 200 || status == 201 {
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
