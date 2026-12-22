use async_trait::async_trait;
use axum::body::Body;
use axum::http::StatusCode;
use chrono::{Duration, Utc};
use futures_util::TryStreamExt;
use serde::Deserialize;
use shared::{DriveQuota, DEFAULT_DRIVE_LIMIT_BYTES};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::config::ServerConfig;
use crate::error::{ApiError, ApiResult};
use crate::security::{decrypt_secret, encrypt_secret};

pub const GOOGLE_DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

pub struct DriveStreamResponse {
    pub status: StatusCode,
    pub content_type: String,
    pub content_length: Option<u64>,
    pub content_range: Option<String>,
    pub body: Body,
}

#[async_trait]
pub trait DriveStorage: Send + Sync {
    fn build_oauth_authorize_url(&self, state_token: &str) -> ApiResult<String>;
    async fn exchange_oauth_code(&self, code: &str) -> ApiResult<DriveQuota>;
    async fn create_resumable_upload(
        &self,
        filename: &str,
        mime_type: &str,
        file_size_bytes: i64,
        replace_drive_file_id: Option<&str>,
    ) -> ApiResult<String>;
    async fn delete_file(&self, drive_file_id: &str) -> ApiResult<()>;
    async fn stream_file(
        &self,
        drive_file_id: &str,
        range_header: Option<&str>,
    ) -> ApiResult<DriveStreamResponse>;
    async fn get_quota(&self) -> ApiResult<DriveQuota>;
}

pub struct GoogleDriveClient {
    pool: SqlitePool,
    config: ServerConfig,
    http: reqwest::Client,
}

impl GoogleDriveClient {
    pub fn new(pool: SqlitePool, config: ServerConfig) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("ClipThat-Server/0.1")
            .build()
            .expect("reqwest client build");
        Self { pool, config, http }
    }

    async fn get_valid_access_token(&self) -> ApiResult<String> {
        let row: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT refresh_token_enc, access_token_enc, access_token_expires_at FROM drive_credentials WHERE id = 1",
        )
        .fetch_optional(&self.pool)
        .await?;

        let Some((refresh_enc, access_enc, expires_at)) = row else {
            return Err(ApiError::BadRequest(
                "Google Drive n'est pas encore connecté. Connectez-le depuis les Paramètres."
                    .to_string(),
            ));
        };

        if let (Some(acc_enc), Some(exp_str)) = (access_enc, expires_at) {
            if let Ok(exp) = chrono::DateTime::parse_from_rfc3339(&exp_str) {
                if exp.with_timezone(&Utc) > Utc::now() + Duration::seconds(60) {
                    if let Ok(token) = decrypt_secret(&self.config.app_secret, &acc_enc) {
                        return Ok(token);
                    }
                }
            }
        }

        let refresh_token = decrypt_secret(&self.config.app_secret, &refresh_enc)?;
        #[derive(Deserialize)]
        struct TokenResp {
            access_token: String,
            expires_in: i64,
        }

        let resp = self
            .http
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("client_id", self.config.google_client_id.as_str()),
                ("client_secret", self.config.google_client_secret.as_str()),
                ("refresh_token", refresh_token.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("Google token refresh failed: {e}")))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!(
                "Google OAuth refresh rejected: {txt}"
            )));
        }

        let token_data: TokenResp = resp
            .json()
            .await
            .map_err(|e| ApiError::Internal(format!("Parse Google token failed: {e}")))?;

        let new_exp = (Utc::now() + Duration::seconds(token_data.expires_in)).to_rfc3339();
        let new_acc_enc = encrypt_secret(&self.config.app_secret, &token_data.access_token)?;
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            "UPDATE drive_credentials SET access_token_enc = ?, access_token_expires_at = ?, updated_at = ? WHERE id = 1",
        )
        .bind(new_acc_enc)
        .bind(new_exp)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(token_data.access_token)
    }
}

#[async_trait]
impl DriveStorage for GoogleDriveClient {
    fn build_oauth_authorize_url(&self, state_token: &str) -> ApiResult<String> {
        if self.config.google_client_id.is_empty() {
            return Err(ApiError::BadRequest(
                "GOOGLE_CLIENT_ID manquant dans la configuration serveur (.env).".to_string(),
            ));
        }
        let url = format!(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}",
            urlencoding::encode(&self.config.google_client_id),
            urlencoding::encode(&self.config.google_redirect_uri),
            urlencoding::encode(GOOGLE_DRIVE_SCOPE),
            urlencoding::encode(state_token),
        );
        Ok(url)
    }

    async fn exchange_oauth_code(&self, code: &str) -> ApiResult<DriveQuota> {
        #[derive(Deserialize)]
        struct ExchangeResp {
            access_token: String,
            refresh_token: Option<String>,
            expires_in: i64,
        }

        let resp = self
            .http
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("code", code),
                ("client_id", self.config.google_client_id.as_str()),
                ("client_secret", self.config.google_client_secret.as_str()),
                ("redirect_uri", self.config.google_redirect_uri.as_str()),
                ("grant_type", "authorization_code"),
            ])
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("OAuth exchange request failed: {e}")))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(ApiError::BadRequest(format!(
                "Échec échange OAuth Google Drive: {txt}"
            )));
        }

        let data: ExchangeResp = resp
            .json()
            .await
            .map_err(|e| ApiError::Internal(format!("OAuth exchange JSON error: {e}")))?;

        let existing_refresh: Option<(String,)> =
            sqlx::query_as("SELECT refresh_token_enc FROM drive_credentials WHERE id = 1")
                .fetch_optional(&self.pool)
                .await?;

        let refresh_enc = match data.refresh_token {
            Some(rt) => encrypt_secret(&self.config.app_secret, &rt)?,
            None => existing_refresh
                .map(|r| r.0)
                .ok_or_else(|| {
                    ApiError::BadRequest(
                        "Google n'a pas renvoyé de refresh_token. Révoquez l'accès puis reconnectez."
                            .to_string(),
                    )
                })?,
        };

        let acc_enc = encrypt_secret(&self.config.app_secret, &data.access_token)?;
        let exp = (Utc::now() + Duration::seconds(data.expires_in)).to_rfc3339();
        let now = Utc::now().to_rfc3339();

        sqlx::query(
            "INSERT INTO drive_credentials (id, refresh_token_enc, access_token_enc, access_token_expires_at, updated_at)
             VALUES (1, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
               refresh_token_enc = excluded.refresh_token_enc,
               access_token_enc = excluded.access_token_enc,
               access_token_expires_at = excluded.access_token_expires_at,
               updated_at = excluded.updated_at",
        )
        .bind(refresh_enc)
        .bind(acc_enc)
        .bind(exp)
        .bind(now)
        .execute(&self.pool)
        .await?;

        let quota = self.get_quota().await?;
        if let Some(email) = &quota.account_email {
            let _ = sqlx::query("UPDATE drive_credentials SET account_email = ? WHERE id = 1")
                .bind(email)
                .execute(&self.pool)
                .await;
        }
        Ok(quota)
    }

    async fn create_resumable_upload(
        &self,
        filename: &str,
        mime_type: &str,
        file_size_bytes: i64,
        replace_drive_file_id: Option<&str>,
    ) -> ApiResult<String> {
        let token = self.get_valid_access_token().await?;

        let req = if let Some(file_id) = replace_drive_file_id {
            let url = format!(
                "https://www.googleapis.com/upload/drive/v3/files/{}?uploadType=resumable",
                urlencoding::encode(file_id)
            );
            self.http
                .patch(url)
                .bearer_auth(&token)
                .header("X-Upload-Content-Type", mime_type)
                .header("X-Upload-Content-Length", file_size_bytes.to_string())
                .json(&serde_json::json!({ "name": filename }))
        } else {
            let url = "https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable";
            let mut metadata = serde_json::json!({ "name": filename });
            if !self.config.google_drive_folder_id.is_empty() {
                metadata["parents"] = serde_json::json!([self.config.google_drive_folder_id]);
            }
            self.http
                .post(url)
                .bearer_auth(&token)
                .header("X-Upload-Content-Type", mime_type)
                .header("X-Upload-Content-Length", file_size_bytes.to_string())
                .json(&metadata)
        };

        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("Drive resumable init failed: {e}")))?;

        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!(
                "Drive resumable init rejected: {txt}"
            )));
        }

        let location = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                ApiError::Internal("Google Drive n'a pas renvoyé d'en-tête Location".to_string())
            })?;

        Ok(location.to_string())
    }

    async fn delete_file(&self, drive_file_id: &str) -> ApiResult<()> {
        let token = self.get_valid_access_token().await?;
        let url = format!(
            "https://www.googleapis.com/drive/v3/files/{}",
            urlencoding::encode(drive_file_id)
        );
        let resp = self
            .http
            .delete(url)
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("Drive delete failed: {e}")))?;

        if !resp.status().is_success() && resp.status() != reqwest::StatusCode::NOT_FOUND {
            let txt = resp.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!("Drive delete rejected: {txt}")));
        }
        Ok(())
    }

    async fn stream_file(
        &self,
        drive_file_id: &str,
        range_header: Option<&str>,
    ) -> ApiResult<DriveStreamResponse> {
        let token = self.get_valid_access_token().await?;
        let url = format!(
            "https://www.googleapis.com/drive/v3/files/{}?alt=media",
            urlencoding::encode(drive_file_id)
        );
        let mut req = self.http.get(url).bearer_auth(&token);
        if let Some(range) = range_header {
            req = req.header("Range", range);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("Drive stream request failed: {e}")))?;

        let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::OK);
        if !status.is_success() && status != StatusCode::PARTIAL_CONTENT {
            return Err(ApiError::NotFound(
                "Fichier introuvable sur Google Drive".to_string(),
            ));
        }

        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_string();
        let content_length = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        let content_range = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let byte_stream = resp
            .bytes_stream()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e));
        let body = Body::from_stream(byte_stream);

        Ok(DriveStreamResponse {
            status,
            content_type,
            content_length,
            content_range,
            body,
        })
    }

    async fn get_quota(&self) -> ApiResult<DriveQuota> {
        let token = match self.get_valid_access_token().await {
            Ok(t) => t,
            Err(_) => {
                return Ok(DriveQuota {
                    used_bytes: 0,
                    limit_bytes: DEFAULT_DRIVE_LIMIT_BYTES,
                    connected: false,
                    account_email: None,
                });
            }
        };

        #[derive(Deserialize)]
        struct AboutResp {
            #[serde(rename = "storageQuota")]
            storage_quota: Option<QuotaFields>,
            user: Option<UserFields>,
        }
        #[derive(Deserialize)]
        struct QuotaFields {
            usage: Option<String>,
            limit: Option<String>,
        }
        #[derive(Deserialize)]
        struct UserFields {
            #[serde(rename = "emailAddress")]
            email_address: Option<String>,
        }

        let resp = self
            .http
            .get("https://www.googleapis.com/drive/v3/about?fields=storageQuota,user(emailAddress)")
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| ApiError::Internal(format!("Drive quota request failed: {e}")))?;

        if !resp.status().is_success() {
            return Ok(DriveQuota {
                used_bytes: 0,
                limit_bytes: DEFAULT_DRIVE_LIMIT_BYTES,
                connected: true,
                account_email: None,
            });
        }

        let about: AboutResp = resp
            .json()
            .await
            .map_err(|e| ApiError::Internal(format!("Drive quota JSON error: {e}")))?;

        let used_bytes = about
            .storage_quota
            .as_ref()
            .and_then(|q| q.usage.as_deref())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        let limit_bytes = about
            .storage_quota
            .as_ref()
            .and_then(|q| q.limit.as_deref())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(DEFAULT_DRIVE_LIMIT_BYTES);

        Ok(DriveQuota {
            used_bytes,
            limit_bytes,
            connected: true,
            account_email: about.user.and_then(|u| u.email_address),
        })
    }
}

/// In-memory mock Google Drive backend for deterministic integration tests.
#[derive(Default)]
pub struct MockDriveClient {
    files: Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>,
}

impl MockDriveClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_mock_file(&self, drive_file_id: &str, content_type: &str, data: Vec<u8>) {
        let mut map = self.files.lock().unwrap();
        map.insert(
            drive_file_id.to_string(),
            (content_type.to_string(), data),
        );
    }

    pub fn has_file(&self, drive_file_id: &str) -> bool {
        self.files.lock().unwrap().contains_key(drive_file_id)
    }
}

#[async_trait]
impl DriveStorage for MockDriveClient {
    fn build_oauth_authorize_url(&self, state_token: &str) -> ApiResult<String> {
        Ok(format!("https://mock-google.local/oauth?state={state_token}"))
    }

    async fn exchange_oauth_code(&self, _code: &str) -> ApiResult<DriveQuota> {
        self.get_quota().await
    }

    async fn create_resumable_upload(
        &self,
        filename: &str,
        _mime_type: &str,
        _file_size_bytes: i64,
        replace_drive_file_id: Option<&str>,
    ) -> ApiResult<String> {
        let target = replace_drive_file_id.unwrap_or("new");
        Ok(format!(
            "https://mock-drive.local/upload?target={target}&name={}",
            urlencoding::encode(filename)
        ))
    }

    async fn delete_file(&self, drive_file_id: &str) -> ApiResult<()> {
        self.files.lock().unwrap().remove(drive_file_id);
        Ok(())
    }

    async fn stream_file(
        &self,
        drive_file_id: &str,
        range_header: Option<&str>,
    ) -> ApiResult<DriveStreamResponse> {
        let map = self.files.lock().unwrap();
        let Some((ct, data)) = map.get(drive_file_id) else {
            return Err(ApiError::NotFound("Mock file not found".to_string()));
        };
        let total = data.len();

        if let Some(range) = range_header.and_then(|r| r.strip_prefix("bytes=")) {
            let parts: Vec<&str> = range.split('-').collect();
            if parts.len() == 2 {
                let start: usize = parts[0].parse().unwrap_or(0);
                let end: usize = if parts[1].is_empty() {
                    total.saturating_sub(1)
                } else {
                    parts[1].parse().unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))
                };
                if start <= end && start < total {
                    let slice = data[start..=end].to_vec();
                    let len = slice.len() as u64;
                    return Ok(DriveStreamResponse {
                        status: StatusCode::PARTIAL_CONTENT,
                        content_type: ct.clone(),
                        content_length: Some(len),
                        content_range: Some(format!("bytes {start}-{end}/{total}")),
                        body: Body::from(slice),
                    });
                }
            }
        }

        Ok(DriveStreamResponse {
            status: StatusCode::OK,
            content_type: ct.clone(),
            content_length: Some(total as u64),
            content_range: None,
            body: Body::from(data.clone()),
        })
    }

    async fn get_quota(&self) -> ApiResult<DriveQuota> {
        let total: usize = self.files.lock().unwrap().values().map(|(_, v)| v.len()).sum();
        Ok(DriveQuota {
            used_bytes: total as i64,
            limit_bytes: DEFAULT_DRIVE_LIMIT_BYTES,
            connected: true,
            account_email: Some("drive-test@example.com".to_string()),
        })
    }
}
