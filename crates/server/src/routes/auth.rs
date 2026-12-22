use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::IntoResponse;
use axum::Json;
use chrono::{Duration, Utc};
use serde_json::json;
use shared::{
    app_title_for_user, other_user_info, ChangePasswordRequest, LoginRequest, LoginResponse,
    UserProfile,
};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::security::{
    build_session_cookie, clear_session_cookie, generate_random_token, hash_password, hash_token,
    verify_password,
};
use crate::state::AppState;

const SESSION_DAYS: i64 = 30;

fn extract_client_ip(headers: &HeaderMap) -> String {
    if let Some(ip) = headers
        .get("cf-connecting-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ip.to_string();
    }
    if let Some(xff) = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return xff.to_string();
    }
    "local".to_string()
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> ApiResult<impl IntoResponse> {
    let client_ip = extract_client_ip(&headers);
    state.login_limiter.check(&client_ip)?;

    let username_clean = req.username.trim();
    if username_clean.is_empty() || req.password.is_empty() {
        return Err(ApiError::BadRequest(
            "Identifiant et mot de passe requis".to_string(),
        ));
    }

    let row: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT id, username, display_name, password_hash, accent_theme
         FROM users WHERE lower(username) = lower(?)",
    )
    .bind(username_clean)
    .fetch_optional(&state.pool)
    .await?;

    let Some((id, username, display_name, password_hash, accent_theme)) = row else {
        state.login_limiter.record_failure(&client_ip);
        return Err(ApiError::Unauthorized(
            "Identifiants invalides".to_string(),
        ));
    };

    if !verify_password(&req.password, &password_hash) {
        state.login_limiter.record_failure(&client_ip);
        return Err(ApiError::Unauthorized(
            "Identifiants invalides".to_string(),
        ));
    }

    state.login_limiter.reset(&client_ip);

    let raw_token = generate_random_token(32);
    let token_hash = hash_token(&raw_token);
    let now = Utc::now();
    let expires_at = (now + Duration::days(SESSION_DAYS)).to_rfc3339();
    let client_type = if req.client_type == "desktop" {
        "desktop"
    } else {
        "web"
    };

    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, client_type, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&id)
    .bind(&token_hash)
    .bind(client_type)
    .bind(&expires_at)
    .bind(now.to_rfc3339())
    .execute(&state.pool)
    .await?;

    let (other_id, other_name) = other_user_info(&id);
    let profile = UserProfile {
        app_title: app_title_for_user(&id).to_string(),
        id,
        username,
        display_name,
        accent_theme,
        other_user_id: other_id.to_string(),
        other_display_name: other_name.to_string(),
    };

    let cookie = build_session_cookie(
        &raw_token,
        state.config.cookie_secure,
        SESSION_DAYS * 86_400,
    );
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie)
            .map_err(|e| ApiError::Internal(format!("Invalid cookie header: {e}")))?,
    );

    let token_for_body = if client_type == "desktop" {
        Some(raw_token)
    } else {
        None
    };

    Ok((
        resp_headers,
        Json(LoginResponse {
            user: profile,
            token: token_for_body,
        }),
    ))
}

pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<impl IntoResponse> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(&auth.session_token_hash)
        .execute(&state.pool)
        .await?;

    let cookie = clear_session_cookie(state.config.cookie_secure);
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie)
            .map_err(|e| ApiError::Internal(format!("Invalid cookie header: {e}")))?,
    );
    Ok((resp_headers, Json(json!({ "ok": true }))))
}

pub async fn me(auth: AuthUser) -> Json<UserProfile> {
    Json(auth.profile)
}

pub async fn change_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    if req.new_password.len() < 8 {
        return Err(ApiError::BadRequest(
            "Le nouveau mot de passe doit contenir au moins 8 caractères.".to_string(),
        ));
    }

    let (current_hash,): (String,) =
        sqlx::query_as("SELECT password_hash FROM users WHERE id = ?")
            .bind(&auth.profile.id)
            .fetch_one(&state.pool)
            .await?;

    if !verify_password(&req.current_password, &current_hash) {
        return Err(ApiError::Unauthorized(
            "Mot de passe actuel incorrect.".to_string(),
        ));
    }

    let new_hash = hash_password(&req.new_password)?;
    let now = Utc::now().to_rfc3339();

    sqlx::query("UPDATE users SET password_hash = ?, updated_at = ? WHERE id = ?")
        .bind(new_hash)
        .bind(now)
        .bind(&auth.profile.id)
        .execute(&state.pool)
        .await?;

    // Invalidate other sessions of this user
    sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token_hash != ?")
        .bind(&auth.profile.id)
        .bind(&auth.session_token_hash)
        .execute(&state.pool)
        .await?;

    Ok(Json(json!({ "ok": true })))
}
