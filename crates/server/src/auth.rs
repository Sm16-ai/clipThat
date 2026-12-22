use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
use chrono::Utc;
use shared::{app_title_for_user, other_user_info, UserProfile};

use crate::error::ApiError;
use crate::security::hash_token;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub profile: UserProfile,
    pub session_token_hash: String,
}

pub fn extract_raw_token(headers: &axum::http::HeaderMap) -> Option<String> {
    if let Some(auth_val) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth_val.strip_prefix("Bearer ") {
            let t = bearer.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(cookie_hdr) = headers.get(COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix("clipthat_session=") {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

pub async fn resolve_session(state: &AppState, raw_token: &str) -> Result<AuthUser, ApiError> {
    let token_hash = hash_token(raw_token);
    let row: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT u.id, u.username, u.display_name, u.accent_theme, s.expires_at
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?",
    )
    .bind(&token_hash)
    .fetch_optional(&state.pool)
    .await?;

    let Some((id, username, display_name, accent_theme, expires_at)) = row else {
        return Err(ApiError::Unauthorized("Session invalide ou expirée".to_string()));
    };

    if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&expires_at) {
        if exp.with_timezone(&Utc) < Utc::now() {
            let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
                .bind(&token_hash)
                .execute(&state.pool)
                .await;
            return Err(ApiError::Unauthorized("Session expirée".to_string()));
        }
    }

    let (other_id, other_name) = other_user_info(&id);
    Ok(AuthUser {
        profile: UserProfile {
            app_title: app_title_for_user(&id).to_string(),
            id,
            username,
            display_name,
            accent_theme,
            other_user_id: other_id.to_string(),
            other_display_name: other_name.to_string(),
        },
        session_token_hash: token_hash,
    })
}

#[async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let raw_token = extract_raw_token(&parts.headers)
            .ok_or_else(|| ApiError::Unauthorized("Authentification requise".to_string()))?;
        resolve_session(state, &raw_token).await
    }
}
