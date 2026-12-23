use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use shared::{
    Album, AppBootstrapResponse, CreateAlbumRequest, CreateKeywordRequest, KeywordTag,
    LibraryCounts, RenameAlbumRequest, RenameKeywordRequest,
};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::routes::media::build_signed_thumb_url;
use crate::state::AppState;

async fn load_counts(state: &AppState, owner_id: &str, viewer_id: &str) -> ApiResult<LibraryCounts> {
    let (clips,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM media_items WHERE owner_id = ? AND media_type = 'clip'",
    )
    .bind(owner_id)
    .fetch_one(&state.pool)
    .await?;

    let (screenshots,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM media_items WHERE owner_id = ? AND media_type = 'screenshot'",
    )
    .bind(owner_id)
    .fetch_one(&state.pool)
    .await?;

    let (favorites,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM favorites f
         JOIN media_items m ON m.id = f.media_id
         WHERE f.user_id = ? AND m.owner_id = ?",
    )
    .bind(viewer_id)
    .bind(owner_id)
    .fetch_one(&state.pool)
    .await?;

    Ok(LibraryCounts {
        clips,
        screenshots,
        favorites,
    })
}

pub async fn load_albums_for_owner(
    state: &AppState,
    owner_id: &str,
    viewer_id: &str,
) -> ApiResult<Vec<Album>> {
    let rows: Vec<(String, String, String, String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT a.id, a.owner_id, a.name, a.created_at, a.updated_at,
                COUNT(ma.media_id) as item_count,
                (SELECT m.id FROM media_albums ma2
                 JOIN media_items m ON m.id = ma2.media_id
                 WHERE ma2.album_id = a.id
                 ORDER BY m.created_at DESC LIMIT 1) as cover_media_id
         FROM albums a
         LEFT JOIN media_albums ma ON ma.album_id = a.id
         WHERE a.owner_id = ?
         GROUP BY a.id
         ORDER BY a.name COLLATE NOCASE ASC",
    )
    .bind(owner_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, owner_id, name, created_at, updated_at, item_count, cover_media_id)| {
                let cover_thumbnail_url = cover_media_id
                    .as_deref()
                    .map(|mid| build_signed_thumb_url(&state.config.app_secret, mid, viewer_id));
                Album {
                    id,
                    owner_id,
                    name,
                    item_count,
                    cover_media_id,
                    cover_thumbnail_url,
                    created_at,
                    updated_at,
                }
            },
        )
        .collect())
}

pub async fn bootstrap(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<AppBootstrapResponse>> {
    let my_counts = load_counts(&state, &auth.profile.id, &auth.profile.id).await?;
    let other_counts =
        load_counts(&state, &auth.profile.other_user_id, &auth.profile.id).await?;
    let my_albums = load_albums_for_owner(&state, &auth.profile.id, &auth.profile.id).await?;
    let other_albums =
        load_albums_for_owner(&state, &auth.profile.other_user_id, &auth.profile.id).await?;

    let kw_rows: Vec<(String, String, String, i32, String)> = sqlx::query_as(
        "SELECT id, owner_id, label, sort_order, created_at
         FROM user_keywords
         WHERE owner_id = ?
         ORDER BY sort_order ASC, label COLLATE NOCASE ASC",
    )
    .bind(&auth.profile.id)
    .fetch_all(&state.pool)
    .await?;

    let my_keywords = kw_rows
        .into_iter()
        .map(|(id, owner_id, label, sort_order, created_at)| KeywordTag {
            id,
            owner_id,
            label,
            sort_order,
            created_at,
        })
        .collect();

    let game_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT game_name FROM media_items WHERE game_name != '' ORDER BY game_name COLLATE NOCASE ASC",
    )
    .fetch_all(&state.pool)
    .await?;
    let games = game_rows.into_iter().map(|r| r.0).collect();

    let drive_quota = state.drive.get_quota().await?;

    Ok(Json(AppBootstrapResponse {
        user: auth.profile,
        my_counts,
        other_counts,
        my_albums,
        other_albums,
        my_keywords,
        games,
        drive_quota,
    }))
}

#[derive(Deserialize)]
pub struct OwnerQuery {
    pub owner: Option<String>,
}

pub async fn list_albums(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<OwnerQuery>,
) -> ApiResult<Json<Vec<Album>>> {
    let target_owner = match q.owner.as_deref() {
        Some("other") => auth.profile.other_user_id.as_str(),
        Some(o) if o == auth.profile.other_user_id => auth.profile.other_user_id.as_str(),
        _ => auth.profile.id.as_str(),
    };
    let albums = load_albums_for_owner(&state, target_owner, &auth.profile.id).await?;
    Ok(Json(albums))
}

pub async fn create_album(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateAlbumRequest>,
) -> ApiResult<Json<Album>> {
    let name = req.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(ApiError::BadRequest(
            "Le nom de l'album doit contenir entre 1 et 80 caractères.".to_string(),
        ));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    sqlx::query(
        "INSERT INTO albums (id, owner_id, name, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&auth.profile.id)
    .bind(name)
    .bind(&now)
    .bind(&now)
    .execute(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            ApiError::Conflict("Un album avec ce nom existe déjà.".to_string())
        }
        other => ApiError::Database(other),
    })?;

    Ok(Json(Album {
        id,
        owner_id: auth.profile.id,
        name: name.to_string(),
        item_count: 0,
        cover_media_id: None,
        cover_thumbnail_url: None,
        created_at: now.clone(),
        updated_at: now,
    }))
}

pub async fn rename_album(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(album_id): Path<String>,
    Json(req): Json<RenameAlbumRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let name = req.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(ApiError::BadRequest("Nom d'album invalide.".to_string()));
    }

    let row: Option<(String,)> = sqlx::query_as("SELECT owner_id FROM albums WHERE id = ?")
        .bind(&album_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some((owner_id,)) = row else {
        return Err(ApiError::NotFound("Album introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas modifier l'album de l'autre profil.".to_string(),
        ));
    }

    sqlx::query("UPDATE albums SET name = ?, updated_at = ? WHERE id = ?")
        .bind(name)
        .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .bind(&album_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true, "id": album_id, "name": name })))
}

pub async fn delete_album(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(album_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT owner_id FROM albums WHERE id = ?")
        .bind(&album_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some((owner_id,)) = row else {
        return Err(ApiError::NotFound("Album introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas supprimer l'album de l'autre profil.".to_string(),
        ));
    }

    sqlx::query("DELETE FROM albums WHERE id = ?")
        .bind(&album_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn list_keywords(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<KeywordTag>>> {
    let rows: Vec<(String, String, String, i32, String)> = sqlx::query_as(
        "SELECT id, owner_id, label, sort_order, created_at
         FROM user_keywords WHERE owner_id = ? ORDER BY sort_order ASC, label COLLATE NOCASE ASC",
    )
    .bind(&auth.profile.id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|(id, owner_id, label, sort_order, created_at)| KeywordTag {
                id,
                owner_id,
                label,
                sort_order,
                created_at,
            })
            .collect(),
    ))
}

pub async fn create_keyword(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateKeywordRequest>,
) -> ApiResult<Json<KeywordTag>> {
    let label = req.label.trim();
    if label.is_empty() || label.len() > 40 {
        return Err(ApiError::BadRequest(
            "Le mot-clé doit contenir entre 1 et 40 caractères.".to_string(),
        ));
    }

    let (max_order,): (Option<i32>,) =
        sqlx::query_as("SELECT MAX(sort_order) FROM user_keywords WHERE owner_id = ?")
            .bind(&auth.profile.id)
            .fetch_one(&state.pool)
            .await?;

    let id = Uuid::new_v4().to_string();
    let sort_order = max_order.unwrap_or(-1) + 1;
    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    sqlx::query(
        "INSERT INTO user_keywords (id, owner_id, label, sort_order, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&auth.profile.id)
    .bind(label)
    .bind(sort_order)
    .bind(&now)
    .execute(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
            ApiError::Conflict("Ce mot-clé existe déjà.".to_string())
        }
        other => ApiError::Database(other),
    })?;

    Ok(Json(KeywordTag {
        id,
        owner_id: auth.profile.id,
        label: label.to_string(),
        sort_order,
        created_at: now,
    }))
}

pub async fn rename_keyword(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(keyword_id): Path<String>,
    Json(req): Json<RenameKeywordRequest>,
) -> ApiResult<Json<KeywordTag>> {
    let label = req.label.trim();
    if label.is_empty() || label.len() > 40 {
        return Err(ApiError::BadRequest(
            "Le mot-clé doit contenir entre 1 et 40 caractères.".to_string(),
        ));
    }

    let row: Option<(String, i32, String)> = sqlx::query_as(
        "SELECT owner_id, sort_order, created_at FROM user_keywords WHERE id = ?",
    )
    .bind(&keyword_id)
    .fetch_optional(&state.pool)
    .await?;
    let Some((owner_id, sort_order, created_at)) = row else {
        return Err(ApiError::NotFound("Mot-clé introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas modifier un mot-clé de l'autre profil.".to_string(),
        ));
    }

    sqlx::query("UPDATE user_keywords SET label = ? WHERE id = ?")
        .bind(label)
        .bind(&keyword_id)
        .execute(&state.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
                ApiError::Conflict("Ce mot-clé existe déjà.".to_string())
            }
            other => ApiError::Database(other),
        })?;

    Ok(Json(KeywordTag {
        id: keyword_id,
        owner_id,
        label: label.to_string(),
        sort_order,
        created_at,
    }))
}

pub async fn delete_keyword(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(keyword_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT owner_id FROM user_keywords WHERE id = ?")
            .bind(&keyword_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((owner_id,)) = row else {
        return Err(ApiError::NotFound("Mot-clé introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez pas supprimer un mot-clé de l'autre profil.".to_string(),
        ));
    }

    sqlx::query("DELETE FROM user_keywords WHERE id = ?")
        .bind(&keyword_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true })))
}
