use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use shared::DriveQuota;
use std::time::{Duration, Instant};

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::security::generate_random_token;
use crate::state::AppState;

pub async fn drive_connect(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    let oauth_state = generate_random_token(24);
    {
        let mut states = state.oauth_states.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        states.retain(|_, created| now.duration_since(*created) < Duration::from_secs(600));
        states.insert(oauth_state.clone(), now);
    }

    let authorize_url = state.drive.build_oauth_authorize_url(&oauth_state)?;
    Ok(Json(json!({ "authorize_url": authorize_url })))
}

#[derive(Deserialize)]
pub struct DriveCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub async fn drive_callback(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<DriveCallbackQuery>,
) -> ApiResult<impl IntoResponse> {
    if let Some(err) = q.error {
        return Err(ApiError::BadRequest(format!(
            "Autorisation Google Drive refusée : {err}"
        )));
    }
    let oauth_state = q
        .state
        .ok_or_else(|| ApiError::BadRequest("Paramètre OAuth state manquant".to_string()))?;
    let code = q
        .code
        .ok_or_else(|| ApiError::BadRequest("Code OAuth manquant".to_string()))?;

    let valid_state = {
        let mut states = state.oauth_states.lock().unwrap_or_else(|e| e.into_inner());
        states.remove(&oauth_state).is_some()
    };
    if !valid_state {
        return Err(ApiError::BadRequest(
            "État OAuth invalide ou expiré. Réessayez depuis les Paramètres.".to_string(),
        ));
    }

    let _quota = state.drive.exchange_oauth_code(&code).await?;
    Ok(Redirect::to("/?settings=drive_connected"))
}

pub async fn drive_quota(
    State(state): State<AppState>,
    _auth: AuthUser,
) -> ApiResult<Json<DriveQuota>> {
    let quota = state.drive.get_quota().await?;
    Ok(Json(quota))
}
