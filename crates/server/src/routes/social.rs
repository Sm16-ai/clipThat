use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{Html, Response};
use axum::Json;
use chrono::Utc;
use serde_json::json;
use shared::{
    Comment, CreateCommentRequest, ReactionSummary, ShareLink, ShareLinkResponse,
    ToggleReactionRequest, ToggleReactionResponse, ALLOWED_REACTIONS,
};
use std::collections::HashMap;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::routes::media::{serve_thumbnail_by_media_id, stream_drive_by_media_id};
use crate::security::generate_random_token;
use crate::state::AppState;

pub async fn toggle_reaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
    Json(req): Json<ToggleReactionRequest>,
) -> ApiResult<Json<ToggleReactionResponse>> {
    if !ALLOWED_REACTIONS.contains(&req.emoji.as_str()) {
        return Err(ApiError::BadRequest("Réaction non autorisée.".to_string()));
    }

    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM media_items WHERE id = ?")
        .bind(&media_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    }

    let existing: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM reactions WHERE media_id = ? AND user_id = ? AND emoji = ?",
    )
    .bind(&media_id)
    .bind(&auth.profile.id)
    .bind(&req.emoji)
    .fetch_optional(&state.pool)
    .await?;

    if let Some((rid,)) = existing {
        sqlx::query("DELETE FROM reactions WHERE id = ?")
            .bind(rid)
            .execute(&state.pool)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO reactions (id, media_id, user_id, emoji, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(&media_id)
        .bind(&auth.profile.id)
        .bind(&req.emoji)
        .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .execute(&state.pool)
        .await?;
    }

    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT emoji, user_id FROM reactions WHERE media_id = ?")
            .bind(&media_id)
            .fetch_all(&state.pool)
            .await?;

    let mut counts: HashMap<String, (i64, bool)> = HashMap::new();
    for (emoji, uid) in rows {
        let entry = counts.entry(emoji).or_insert((0, false));
        entry.0 += 1;
        if uid == auth.profile.id {
            entry.1 = true;
        }
    }
    let mut reactions: Vec<ReactionSummary> = counts
        .into_iter()
        .map(|(emoji, (count, reacted_by_me))| ReactionSummary {
            emoji,
            count,
            reacted_by_me,
        })
        .collect();
    reactions.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.emoji.cmp(&b.emoji)));

    Ok(Json(ToggleReactionResponse { reactions }))
}

pub async fn list_comments(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<Vec<Comment>>> {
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

    Ok(Json(
        rows.into_iter()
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
            .collect(),
    ))
}

pub async fn create_comment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
    Json(req): Json<CreateCommentRequest>,
) -> ApiResult<Json<Comment>> {
    let body = req.body.trim();
    if body.is_empty() || body.len() > 1000 {
        return Err(ApiError::BadRequest(
            "Le commentaire doit contenir entre 1 et 1000 caractères.".to_string(),
        ));
    }

    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM media_items WHERE id = ?")
        .bind(&media_id)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_none() {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    }

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    sqlx::query(
        "INSERT INTO comments (id, media_id, author_id, body, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&media_id)
    .bind(&auth.profile.id)
    .bind(body)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok(Json(Comment {
        id,
        media_id,
        author_id: auth.profile.id,
        author_display_name: auth.profile.display_name,
        body: body.to_string(),
        created_at: now,
    }))
}

pub async fn delete_comment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(comment_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT author_id FROM comments WHERE id = ?")
        .bind(&comment_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some((author_id,)) = row else {
        return Err(ApiError::NotFound("Commentaire introuvable.".to_string()));
    };
    if author_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Vous ne pouvez supprimer que vos propres commentaires.".to_string(),
        ));
    }

    sqlx::query("DELETE FROM comments WHERE id = ?")
        .bind(&comment_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true })))
}

pub async fn create_share_link(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<ShareLinkResponse>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT owner_id FROM media_items WHERE id = ?")
        .bind(&media_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some((owner_id,)) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Seul le propriétaire peut générer un lien de partage.".to_string(),
        ));
    }

    // If active link exists, return it
    let existing: Option<(String, String)> = sqlx::query_as(
        "SELECT token, created_at FROM share_links WHERE media_id = ? AND revoked_at IS NULL",
    )
    .bind(&media_id)
    .fetch_optional(&state.pool)
    .await?;

    let (token, created_at) = if let Some(pair) = existing {
        pair
    } else {
        let new_token = generate_random_token(18);
        let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        sqlx::query("DELETE FROM share_links WHERE media_id = ?")
            .bind(&media_id)
            .execute(&state.pool)
            .await?;
        sqlx::query(
            "INSERT INTO share_links (token, media_id, owner_id, created_at, revoked_at) VALUES (?, ?, ?, ?, NULL)",
        )
        .bind(&new_token)
        .bind(&media_id)
        .bind(&auth.profile.id)
        .bind(&now)
        .execute(&state.pool)
        .await?;
        (new_token, now)
    };

    let base = state.config.public_base_url.trim_end_matches('/');
    let public_url = format!("{base}/s/{token}");
    Ok(Json(ShareLinkResponse {
        share: Some(ShareLink {
            token,
            media_id,
            owner_id,
            created_at,
            revoked_at: None,
            public_url,
        }),
    }))
}

pub async fn revoke_share_link(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(media_id): Path<String>,
) -> ApiResult<Json<ShareLinkResponse>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT owner_id FROM media_items WHERE id = ?")
        .bind(&media_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some((owner_id,)) = row else {
        return Err(ApiError::NotFound("Média introuvable.".to_string()));
    };
    if owner_id != auth.profile.id {
        return Err(ApiError::Forbidden(
            "Seul le propriétaire peut révoquer un lien de partage.".to_string(),
        ));
    }

    sqlx::query("UPDATE share_links SET revoked_at = ? WHERE media_id = ? AND revoked_at IS NULL")
        .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .bind(&media_id)
        .execute(&state.pool)
        .await?;

    Ok(Json(ShareLinkResponse { share: None }))
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub async fn public_share_page(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Html<String>> {
    let row: Option<(String, String, String, String, i32, i32, String)> = sqlx::query_as(
        "SELECT m.id, m.title, m.game_name, m.media_type, m.width, m.height, u.display_name
         FROM share_links s
         JOIN media_items m ON m.id = s.media_id
         JOIN users u ON u.id = m.owner_id
         WHERE s.token = ? AND s.revoked_at IS NULL",
    )
    .bind(&token)
    .fetch_optional(&state.pool)
    .await?;

    let Some((_media_id, title, game_name, media_type, width, height, owner_name)) = row else {
        return Err(ApiError::NotFound("Lien de partage introuvable ou révoqué.".to_string()));
    };

    let base = state.config.public_base_url.trim_end_matches('/');
    let page_url = format!("{base}/s/{token}");
    let stream_url = format!("{base}/s/{token}/stream");
    let thumb_url = format!("{base}/s/{token}/thumbnail");
    let safe_title = escape_html(&title);
    let safe_game = escape_html(&game_name);
    let safe_owner = escape_html(&owner_name);
    let safe_desc = if game_name.trim().is_empty() {
        format!("Partagé par {safe_owner}")
    } else {
        format!("{safe_game} • Partagé par {safe_owner}")
    };
    let w = if width > 0 { width } else { 1920 };
    let h = if height > 0 { height } else { 1080 };

    let og_extra = if media_type == "clip" {
        format!(
            r#"<meta property="og:type" content="video.other" />
    <meta property="og:video" content="{stream_url}" />
    <meta property="og:video:url" content="{stream_url}" />
    <meta property="og:video:secure_url" content="{stream_url}" />
    <meta property="og:video:type" content="video/mp4" />
    <meta property="og:video:width" content="{w}" />
    <meta property="og:video:height" content="{h}" />
    <meta name="twitter:card" content="player" />
    <meta name="twitter:title" content="{safe_title}" />
    <meta name="twitter:description" content="{safe_desc}" />
    <meta name="twitter:image" content="{thumb_url}" />
    <meta name="twitter:player" content="{stream_url}" />
    <meta name="twitter:player:stream" content="{stream_url}" />
    <meta name="twitter:player:stream:content_type" content="video/mp4" />
    <meta name="twitter:player:width" content="{w}" />
    <meta name="twitter:player:height" content="{h}" />"#
        )
    } else {
        format!(
            r#"<meta property="og:type" content="website" />
    <meta name="twitter:card" content="summary_large_image" />
    <meta name="twitter:title" content="{safe_title}" />
    <meta name="twitter:description" content="{safe_desc}" />
    <meta name="twitter:image" content="{thumb_url}" />"#
        )
    };

    let body_media = if media_type == "clip" {
        format!(
            r#"<video controls playsinline preload="metadata" poster="{thumb_url}" src="{stream_url}"></video>"#
        )
    } else {
        format!(r#"<img src="{stream_url}" alt="{safe_title}" />"#)
    };

    let html = format!(
        r#"<!doctype html>
<html lang="fr">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>{safe_title} — {safe_owner} Clip That</title>
    <meta property="og:site_name" content="{safe_owner} Clip That" />
    <meta property="og:url" content="{page_url}" />
    <meta property="og:title" content="{safe_title}" />
    <meta property="og:description" content="{safe_desc}" />
    <meta property="og:image" content="{thumb_url}" />
    <meta property="og:image:width" content="{w}" />
    <meta property="og:image:height" content="{h}" />
    {og_extra}
    <style>
      body {{ margin: 0; background: #0B0B0D; color: #F4F4F5; font-family: Inter, system-ui, sans-serif; display: flex; flex-direction: column; min-height: 100vh; align-items: center; justify-content: center; padding: 24px; }}
      .card {{ width: 100%; max-width: 960px; background: #16161A; border: 1px solid #222227; border-radius: 8px; overflow: hidden; }}
      video, img {{ width: 100%; max-height: 75vh; display: block; background: #000; object-fit: contain; }}
      .meta {{ padding: 14px 18px; display: flex; justify-content: space-between; align-items: center; gap: 12px; border-top: 1px solid #222227; }}
      .title {{ font-size: 15px; font-weight: 600; }}
      .sub {{ font-size: 12px; color: #A1A1AA; margin-top: 2px; }}
      .btn {{ background: #1C1C22; color: #F4F4F5; border: 1px solid #222227; border-radius: 6px; padding: 7px 12px; font-size: 12px; text-decoration: none; }}
    </style>
  </head>
  <body>
    <div class="card">
      {body_media}
      <div class="meta">
        <div>
          <div class="title">{safe_title}</div>
          <div class="sub">{safe_game} • {safe_owner} Clip That</div>
        </div>
        <a class="btn" href="{stream_url}" download>Télécharger</a>
      </div>
    </div>
  </body>
</html>"#
    );

    Ok(Html(html))
}

pub async fn public_share_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> ApiResult<Response> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT media_id FROM share_links WHERE token = ? AND revoked_at IS NULL")
            .bind(&token)
            .fetch_optional(&state.pool)
            .await?;
    let Some((media_id,)) = row else {
        return Err(ApiError::NotFound("Lien de partage introuvable ou révoqué.".to_string()));
    };
    stream_drive_by_media_id(&state, &media_id, &headers, None).await
}

pub async fn public_share_thumbnail(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Response> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT media_id FROM share_links WHERE token = ? AND revoked_at IS NULL")
            .bind(&token)
            .fetch_optional(&state.pool)
            .await?;
    let Some((media_id,)) = row else {
        return Err(ApiError::NotFound("Lien de partage introuvable ou révoqué.".to_string()));
    };
    let mut resp = serve_thumbnail_by_media_id(&state, &media_id).await?;
    resp.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    Ok(resp)
}
