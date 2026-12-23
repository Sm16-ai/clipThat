use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
    RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use shared::{
    AssignAlbumsRequest, Comment, ConfirmUploadRequest, FavoriteToggleResponse, MediaDetailResponse,
    MediaFilterQuery, MediaItem, MediaListResponse, MediaType, ReactionSummary,
    ResumableUploadInitRequest, ResumableUploadInitResponse, UpdateMediaRequest,
};
use std::collections::HashMap;
use uuid::Uuid;

use crate::auth::{extract_raw_token, resolve_session, AuthUser};
use crate::error::{ApiError, ApiResult};
use crate::security::{sign_media_url, verify_media_sig};
use crate::state::AppState;

const SIGNED_URL_TTL_SECS: i64 = 21_600; // 6 hours

pub fn build_signed_thumb_url(secret: &str, media_id: &str, user_id: &str) -> String {
    let (exp, sig) = sign_media_url(secret, media_id, "thumb", user_id, SIGNED_URL_TTL_SECS);
    format!(
        "/api/media/{}/thumbnail?exp={}&uid={}&sig={}",
        media_id, exp, user_id, sig
    )
}

pub fn build_signed_stream_url(secret: &str, media_id: &str, user_id: &str) -> String {
    let (exp, sig) = sign_media_url(secret, media_id, "stream", user_id, SIGNED_URL_TTL_SECS);
    format!(
        "/api/media/{}/stream?exp={}&uid={}&sig={}",
        media_id, exp, user_id, sig
    )
}

pub fn build_signed_download_url(secret: &str, media_id: &str, user_id: &str) -> String {
    let (exp, sig) = sign_media_url(secret, media_id, "download", user_id, SIGNED_URL_TTL_SECS);
    format!(
        "/api/media/{}/download?exp={}&uid={}&sig={}",
        media_id, exp, user_id, sig
    )
}

#[derive(sqlx::FromRow)]
struct MediaRow {
    id: String,
    owner_id: String,
    owner_display_name: String,
    media_type: String,
    title: String,
    game_name: String,
    duration_ms: Option<i64>,
    file_size_bytes: i64,
    width: i32,
    height: i32,
    fps: Option<f32>,
    audio_tracks: i32,
    drive_file_id: String,
    created_at: String,
    updated_at: String,
    share_token: Option<String>,
}

async fn hydrate_media_items(
    state: &AppState,
    rows: Vec<MediaRow>,
    viewer_id: &str,
) -> ApiResult<Vec<MediaItem>> {
    if rows.is_empty() {
        return Ok(vec![]);
    }

    let fav_rows: Vec<(String,)> =
        sqlx::query_as("SELECT media_id FROM favorites WHERE user_id = ?")
            .bind(viewer_id)
            .fetch_all(&state.pool)
            .await?;
    let fav_set: std::collections::HashSet<String> = fav_rows.into_iter().map(|r| r.0).collect();

    let album_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT media_id, album_id FROM media_albums")
            .fetch_all(&state.pool)
            .await?;
    let mut album_map: HashMap<String, Vec<String>> = HashMap::new();
    for (mid, aid) in album_rows {
        album_map.entry(mid).or_default().push(aid);
    }

    let reaction_rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT media_id, emoji, user_id FROM reactions")
            .fetch_all(&state.pool)
            .await?;
    let mut reaction_map: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (mid, emoji, uid) in reaction_rows {
        reaction_map.entry(mid).or_default().push((emoji, uid));
    }

    let comment_counts: Vec<(String, i64)> =
        sqlx::query_as("SELECT media_id, COUNT(*) FROM comments GROUP BY media_id")
            .fetch_all(&state.pool)
            .await?;
    let comment_map: HashMap<String, i64> = comment_counts.into_iter().collect();

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let mut emoji_counts: HashMap<String, (i64, bool)> = HashMap::new();
        if let Some(list) = reaction_map.get(&r.id) {
            for (emoji, uid) in list {
                let entry = emoji_counts.entry(emoji.clone()).or_insert((0, false));
                entry.0 += 1;
                if uid == viewer_id {
                    entry.1 = true;
                }
            }
        }
        let mut reactions: Vec<ReactionSummary> = emoji_counts
            .into_iter()
            .map(|(emoji, (count, reacted_by_me))| ReactionSummary {
                emoji,
                count,
                reacted_by_me,
            })
            .collect();
        reactions.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.emoji.cmp(&b.emoji)));

        let thumbnail_url = build_signed_thumb_url(&state.config.app_secret, &r.id, viewer_id);
        let stream_url = build_signed_stream_url(&state.config.app_secret, &r.id, viewer_id);
        let download_url = build_signed_download_url(&state.config.app_secret, &r.id, viewer_id);

        let share_token = if r.owner_id == viewer_id {
            r.share_token
        } else {
            None
        };

        out.push(MediaItem {
            id: r.id.clone(),
            owner_id: r.owner_id,
            owner_display_name: r.owner_display_name,
            media_type: MediaType::from_db(&r.media_type),
            title: r.title,
            game_name: r.game_name,
            duration_ms: r.duration_ms,
            file_size_bytes: r.file_size_bytes,
            width: r.width,
            height: r.height,
            fps: r.fps,
            audio_tracks: r.audio_tracks,
            drive_file_id: r.drive_file_id,
            thumbnail_url,
            stream_url,
            download_url,
            created_at: r.created_at,
            updated_at: r.updated_at,
            is_favorite: fav_set.contains(&r.id),
            album_ids: album_map.remove(&r.id).unwrap_or_default(),
            reactions,
            comment_count: comment_map.get(&r.id).copied().unwrap_or(0),
            share_token,
        });
    }
    Ok(out)
}

pub async fn upload_init(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ResumableUploadInitRequest>,
) -> ApiResult<Json<ResumableUploadInitResponse>> {
    if req.filename.trim().is_empty() || req.file_size_bytes < 0 {
        return Err(ApiError::BadRequest(
            "Paramètres d'upload invalides.".to_string(),
        ));
    }

    if let Some(replace_id) = &req.replace_media_id {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT owner_id, drive_file_id FROM media_items WHERE id = ?")
                .bind(replace_id)
                .fetch_optional(&state.pool)
                .await?;
        let Some((owner_id, drive_file_id)) = row else {
            return Err(ApiError::NotFound("Média à remplacer introuvable.".to_string()));
        };
        if owner_id != auth.profile.id {
            return Err(ApiError::Forbidden(
                "Vous ne pouvez pas remplacer un média appartenant à l'autre profil.".to_string(),
            ));
        }
        let upload_url = state
            .drive
            .create_resumable_upload(
                &req.filename,
                &req.mime_type,
                req.file_size_bytes,
                Some(&drive_file_id),
            )
            .await?;

        return Ok(Json(ResumableUploadInitResponse {
            media_id: replace_id.clone(),
            upload_url,
            drive_file_id: Some(drive_file_id),
            replace_existing: true,
        }));
    }

    let media_id = Uuid::new_v4().to_string();
    let upload_url = state
        .drive
        .create_resumable_upload(&req.filename, &req.mime_type, req.file_size_bytes, None)
        .await?;

    Ok(Json(ResumableUploadInitResponse {
        media_id,
        upload_url,
        drive_file_id: None,
        replace_existing: false,
    }))
}

pub async fn confirm_upload(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ConfirmUploadRequest>,
) -> ApiResult<Json<MediaItem>> {
    let title = req.title.trim();
    if title.is_empty() || req.drive_file_id.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "Titre et drive_file_id requis.".to_string(),
        ));
    }

    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut thumb_rel: Option<String> = None;

    if let Some(b64) = &req.thumbnail_base64 {
        if !b64.is_empty() {
            let bytes = STANDARD
                .decode(b64)
                .map_err(|e| ApiError::BadRequest(format!("Miniature base64 invalide: {e}")))?;
            let ext = match req.thumbnail_ext.as_deref() {
                Some("jpg") | Some("jpeg") => "jpg",
                Some("png") => "png",
                _ => "webp",
            };
            let filename = format!("{}.{}", req.media_id, ext);
            let full_path = state.config.thumbnails_dir().join(&filename);
            tokio::fs::write(&full_path, bytes)
                .await
                .map_err(|e| ApiError::Internal(format!("Écriture miniature échouée: {e}")))?;
            thumb_rel = Some(filename);
        }
    }

    if req.replace_existing {
        let existing: Option<(String,)> =
            sqlx::query_as("SELECT owner_id FROM media_items WHERE id = ?")
                .bind(&req.media_id)
                .fetch_optional(&state.pool)
                .await?;
        let Some((owner_id,)) = existing else {
            return Err(ApiError::NotFound("Média à remplacer introuvable.".to_string()));
        };
        if owner_id != auth.profile.id {
            return Err(ApiError::Forbidden(
                "Interdit de remplacer le média de l'autre profil.".to_string(),
            ));
        }

        sqlx::query(
            "UPDATE media_items
             SET title = ?, game_name = ?, duration_ms = ?, file_size_bytes = ?,
                 width = ?, height = ?, fps = ?, audio_tracks = ?,
                 drive_file_id = ?, thumbnail_rel_path = COALESCE(?, thumbnail_rel_path),
                 updated_at = ?
             WHERE id = ?",
        )
        .bind(title)
        .bind(req.game_name.trim())
        .bind(req.duration_ms)
        .bind(req.file_size_bytes)
        .bind(req.width)
        .bind(req.height)
        .bind(req.fps)
        .bind(req.audio_tracks)
        .bind(req.drive_file_id.trim())
        .bind(&thumb_rel)
        .bind(&now)
        .bind(&req.media_id)
        .execute(&state.pool)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO media_items (
                id, owner_id, media_type, title, game_name, duration_ms, file_size_bytes,
                width, height, fps, audio_tracks, drive_file_id, thumbnail_rel_path,
                created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&req.media_id)
        .bind(&auth.profile.id)
        .bind(req.media_type.as_str())
        .bind(title)
        .bind(req.game_name.trim())
        .bind(req.duration_ms)
        .bind(req.file_size_bytes)
        .bind(req.width)
        .bind(req.height)
        .bind(req.fps)
        .bind(req.audio_tracks)
        .bind(req.drive_file_id.trim())
        .bind(&thumb_rel)
        .bind(&now)
        .bind(&now)
        .execute(&state.pool)
        .await?;
    }

    let item = fetch_single_media(&state, &req.media_id, &auth.profile.id).await?;
    Ok(Json(item))
}

pub async fn fetch_single_media(
    state: &AppState,
    media_id: &str,
    viewer_id: &str,
) -> ApiResult<MediaItem> {
    let row: Option<MediaRow> = sqlx::query_as(
        "SELECT m.id, m.owner_id, u.display_name as owner_display_name, m.media_type,
                m.title, m.game_name, m.duration_ms, m.file_size_bytes, m.width, m.height,
                m.fps, m.audio_tracks, m.drive_file_id, m.created_at, m.updated_at,
                (SELECT s.token FROM share_links s WHERE s.media_id = m.id AND s.revoked_at IS NULL) as share_token
         FROM media_items m
         JOIN users u ON u.id = m.owner_id
         WHERE m.id = ?",
    )
    .bind(media_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some(r) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    let mut items = hydrate_media_items(state, vec![r], viewer_id).await?;
    Ok(items.remove(0))
}

pub async fn list_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<MediaFilterQuery>,
) -> ApiResult<Json<MediaListResponse>> {
    let target_owner = match q.owner.as_deref() {
        Some("other") => auth.profile.other_user_id.as_str(),
        Some(o) if o == auth.profile.other_user_id => auth.profile.other_user_id.as_str(),
        _ => auth.profile.id.as_str(),
    };

    let rows: Vec<MediaRow> = sqlx::query_as(
        "SELECT m.id, m.owner_id, u.display_name as owner_display_name, m.media_type,
                m.title, m.game_name, m.duration_ms, m.file_size_bytes, m.width, m.height,
                m.fps, m.audio_tracks, m.drive_file_id, m.created_at, m.updated_at,
                (SELECT s.token FROM share_links s WHERE s.media_id = m.id AND s.revoked_at IS NULL) as share_token
         FROM media_items m
         JOIN users u ON u.id = m.owner_id
         WHERE m.owner_id = ?
         ORDER BY m.created_at DESC",
    )
    .bind(target_owner)
    .fetch_all(&state.pool)
    .await?;

    let mut items = hydrate_media_items(&state, rows, &auth.profile.id).await?;

    if let Some(mt) = q.media_type.as_deref().filter(|s| !s.is_empty()) {
        items.retain(|i| i.media_type.as_str() == mt);
    }
    if let Some(game) = q.game.as_deref().filter(|s| !s.is_empty()) {
        items.retain(|i| i.game_name.eq_ignore_ascii_case(game));
    }
    if let Some(kw) = q.keyword.as_deref().filter(|s| !s.is_empty()) {
        let kw_low = kw.to_lowercase();
        items.retain(|i| i.title.to_lowercase().contains(&kw_low));
    }
    if let Some(aid) = q.album_id.as_deref().filter(|s| !s.is_empty()) {
        items.retain(|i| i.album_ids.iter().any(|a| a == aid));
    }
    if q.favorites_only == Some(true) {
        items.retain(|i| i.is_favorite);
    }
    if let Some(search) = q.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let s_low = search.to_lowercase();
        items.retain(|i| {
            i.title.to_lowercase().contains(&s_low) || i.game_name.to_lowercase().contains(&s_low)
        });
    }

    match q.sort.as_deref() {
        Some("oldest") => items.sort_by(|a, b| a.created_at.cmp(&b.created_at)),
        Some("largest") => items.sort_by(|a, b| b.file_size_bytes.cmp(&a.file_size_bytes)),
        _ => items.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
    }

    let total = items.len();
    Ok(Json(MediaListResponse { items, total }))
}

pub async fn get_media_detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<MediaDetailResponse>> {
    let item = fetch_single_media(&state, &media_id, &auth.profile.id).await?;
    let rows: Vec<(String, String, String, String, String, String)> = sqlx::query_as(
        "SELECT c.id, c.media_id, c.author_id, u.display_name, c.body, c.created_at
         FROM comments c
         JOIN users u ON u.id = c.author_id
         WHERE c.media_id = ?
         ORDER BY c.created_at ASC",
    )
    .bind(&media_id)
    .fetch_all(&state.pool)
    .await?;

    let comments = rows
        .into_iter()
        .map(
            |(id, media_id, author_id, author_display_name, body, created_at)| Comment {
                id,
                media_id,
                author_id,
                author_display_name,
                body,
                created_at,
            },
        )
        .collect();

    Ok(Json(MediaDetailResponse { item, comments }))
}

pub async fn update_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
    Json(req): Json<UpdateMediaRequest>,
) -> ApiResult<Json<MediaItem>> {
    let existing: Option<(String, String, String)> =
        sqlx::query_as("SELECT owner_id, title, game_name FROM media_items WHERE id = ?")
            .bind(&media_id)
            .fetch_optional(&state.pool)
            .await?;

    let Some((owner_id, cur_title, cur_game)) = existing else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas modifier le contenu de l'autre profil.".to_string(),
        ));
    }

    let new_title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cur_title);
    let new_game = req
        .game_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cur_game);

    sqlx::query("UPDATE media_items SET title = ?, game_name = ?, updated_at = ? WHERE id = ?")
        .bind(new_title)
        .bind(new_game)
        .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .bind(&media_id)
        .execute(&state.pool)
        .await?;

    let item = fetch_single_media(&state, &media_id, &auth.profile.id).await?;
    Ok(Json(item))
}

pub async fn delete_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let existing: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT owner_id, drive_file_id, thumbnail_rel_path FROM media_items WHERE id = ?",
    )
    .bind(&media_id)
    .fetch_optional(&state.pool)
    .await?;

    let Some((owner_id, drive_file_id, thumb_rel)) = existing else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas supprimer le contenu de l'autre profil.".to_string(),
        ));
    }

    state.drive.delete_file(&drive_file_id).await?;

    if let Some(rel) = thumb_rel {
        let _ = tokio::fs::remove_file(state.config.thumbnails_dir().join(rel)).await;
    }

    sqlx::query("DELETE FROM media_items WHERE id = ?")
        .bind(&media_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn toggle_favorite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<FavoriteToggleResponse>> {
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM media_items WHERE id = ?")
        .bind(&media_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    }

    let existing: Option<(String,)> =
        sqlx::query_as("SELECT media_id FROM favorites WHERE user_id = ? AND media_id = ?")
            .bind(&auth.profile.id)
            .bind(&media_id)
            .fetch_optional(&state.pool)
            .await?;

    if existing.is_some() {
        sqlx::query("DELETE FROM favorites WHERE user_id = ? AND media_id = ?")
            .bind(&auth.profile.id)
            .bind(&media_id)
            .execute(&state.pool)
            .await?;
        Ok(Json(FavoriteToggleResponse { is_favorite: false }))
    } else {
        sqlx::query("INSERT INTO favorites (user_id, media_id, created_at) VALUES (?, ?, ?)")
            .bind(&auth.profile.id)
            .bind(&media_id)
            .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .execute(&state.pool)
            .await?;
        Ok(Json(FavoriteToggleResponse { is_favorite: true }))
    }
}

pub async fn assign_albums(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
    Json(req): Json<AssignAlbumsRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let existing: Option<(String,)> =
        sqlx::query_as("SELECT owner_id FROM media_items WHERE id = ?")
            .bind(&media_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((owner_id,)) = existing else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas modifier les albums du contenu de l'autre profil.".to_string(),
        ));
    }

    for aid in &req.album_ids {
        let alb: Option<(String,)> = sqlx::query_as("SELECT owner_id FROM albums WHERE id = ?")
            .bind(aid)
            .fetch_optional(&state.pool)
            .await?;
        let Some((alb_owner,)) = alb else {
            return Err(ApiError::NotFound(format!("Album introuvable : {aid}")));
        };
        if alb_owner != auth.profile.id {
            return Err(ApiError::Forbidden(
                "Interdit d'assigner à un album appartenant à l'autre profil.".to_string(),
            ));
        }
    }

    sqlx::query("DELETE FROM media_albums WHERE media_id = ?")
        .bind(&media_id)
        .execute(&state.pool)
        .await?;

    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    for aid in &req.album_ids {
        sqlx::query(
            "INSERT OR IGNORE INTO media_albums (media_id, album_id, added_at) VALUES (?, ?, ?)",
        )
        .bind(&media_id)
        .bind(aid)
        .bind(&now)
        .execute(&state.pool)
        .await?;
    }

    Ok(Json(json!({ "ok": true, "album_ids": req.album_ids })))
}

#[derive(Deserialize)]
pub struct SignedQuery {
    pub exp: Option<i64>,
    pub uid: Option<String>,
    pub sig: Option<String>,
}

async fn authorize_media_access(
    state: &AppState,
    headers: &HeaderMap,
    q: &SignedQuery,
    media_id: &str,
    kind: &str,
) -> ApiResult<()> {
    if let (Some(exp), Some(uid), Some(sig)) = (q.exp, q.uid.as_deref(), q.sig.as_deref()) {
        if verify_media_sig(&state.config.app_secret, media_id, kind, uid, exp, sig) {
            return Ok(());
        }
    }
    if let Some(raw) = extract_raw_token(headers) {
        let _ = resolve_session(state, &raw).await?;
        return Ok(());
    }
    Err(ApiError::Unauthorized(
        "Authentification ou signature média invalide.".to_string(),
    ))
}

pub async fn stream_media(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(media_id): Path<String>,
    Query(q): Query<SignedQuery>,
) -> ApiResult<Response> {
    authorize_media_access(&state, &headers, &q, &media_id, "stream").await?;
    stream_drive_by_media_id(&state, &media_id, &headers, None).await
}

pub async fn download_media(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(media_id): Path<String>,
    Query(q): Query<SignedQuery>,
) -> ApiResult<Response> {
    authorize_media_access(&state, &headers, &q, &media_id, "download").await?;
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT title, media_type FROM media_items WHERE id = ?")
            .bind(&media_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((title, media_type)) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    let ext = if media_type == "screenshot" {
        "png"
    } else {
        "mp4"
    };
    let safe_name: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!("{}.{}", safe_name.trim(), ext);
    stream_drive_by_media_id(&state, &media_id, &headers, Some(filename)).await
}

pub async fn stream_drive_by_media_id(
    state: &AppState,
    media_id: &str,
    headers: &HeaderMap,
    download_filename: Option<String>,
) -> ApiResult<Response> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT drive_file_id, media_type FROM media_items WHERE id = ?")
            .bind(media_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((drive_file_id, media_type)) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };

    let range_hdr = headers.get(RANGE).and_then(|v| v.to_str().ok());
    let drive_resp = state.drive.stream_file(&drive_file_id, range_hdr).await?;

    let mut resp_builder = Response::builder().status(drive_resp.status);
    let ct = if drive_resp.content_type == "application/octet-stream" {
        if media_type == "screenshot" {
            "image/png"
        } else {
            "video/mp4"
        }
    } else {
        drive_resp.content_type.as_str()
    };
    resp_builder = resp_builder
        .header(CONTENT_TYPE, ct)
        .header(ACCEPT_RANGES, "bytes");
    if let Some(len) = drive_resp.content_length {
        resp_builder = resp_builder.header(CONTENT_LENGTH, len.to_string());
    }
    if let Some(cr) = drive_resp.content_range {
        resp_builder = resp_builder.header(CONTENT_RANGE, cr);
    }
    if let Some(fname) = download_filename {
        resp_builder = resp_builder.header(
            CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", fname),
        );
    }

    resp_builder
        .body(drive_resp.body)
        .map_err(|e| ApiError::Internal(format!("Stream response build failed: {e}")))
}

pub async fn get_thumbnail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(media_id): Path<String>,
    Query(q): Query<SignedQuery>,
) -> ApiResult<Response> {
    authorize_media_access(&state, &headers, &q, &media_id, "thumb").await?;
    serve_thumbnail_by_media_id(&state, &media_id).await
}

pub async fn serve_thumbnail_by_media_id(state: &AppState, media_id: &str) -> ApiResult<Response> {
    let row: Option<(Option<String>, String)> =
        sqlx::query_as("SELECT thumbnail_rel_path, media_type FROM media_items WHERE id = ?")
            .bind(media_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((thumb_rel, media_type)) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };

    if let Some(rel) = thumb_rel {
        let path = state.config.thumbnails_dir().join(&rel);
        if let Ok(bytes) = tokio::fs::read(&path).await {
            if !bytes.is_empty() {
                let ct = if rel.ends_with(".jpg") || rel.ends_with(".jpeg") {
                    "image/jpeg"
                } else if rel.ends_with(".png") {
                    "image/png"
                } else {
                    "image/webp"
                };
                return Ok((
                    StatusCode::OK,
                    [
                        (CONTENT_TYPE, HeaderValue::from_static(ct)),
                        (
                            CACHE_CONTROL,
                            HeaderValue::from_static("private, max-age=3600"),
                        ),
                    ],
                    Body::from(bytes),
                )
                    .into_response());
            }
        }
    }

    // Fallback for screenshots: stream the image directly from Google Drive if cached thumbnail is absent
    if media_type == "screenshot" {
        let empty_headers = HeaderMap::new();
        return stream_drive_by_media_id(state, media_id, &empty_headers, None).await;
    }

    Err(ApiError::NotFound("Miniature introuvable.".to_string()))
}
