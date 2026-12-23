use chrono::Utc;
use shared::{USER_SM16, USER_TM26};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::str::FromStr;
use uuid::Uuid;

use crate::config::ServerConfig;
use crate::error::ApiResult;
use crate::security::hash_password;

const DEFAULT_KEYWORDS: &[&str] = &["Double", "Flip Reset", "Musty", "Air Dribble", "Clutch"];

pub async fn init_db(config: &ServerConfig) -> ApiResult<SqlitePool> {
    tokio::fs::create_dir_all(&config.data_dir)
        .await
        .map_err(|e| crate::error::ApiError::Internal(format!("Create data_dir failed: {e}")))?;
    tokio::fs::create_dir_all(config.thumbnails_dir())
        .await
        .map_err(|e| {
            crate::error::ApiError::Internal(format!("Create thumbnails_dir failed: {e}"))
        })?;

    let opts = SqliteConnectOptions::from_str(&config.database_url)?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal);

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|e| crate::error::ApiError::Internal(format!("Migration failed: {e}")))?;

    seed_user(&pool, USER_SM16, "Sm16", "Sm16", &config.sm16_initial_password, "sm16").await?;
    seed_user(&pool, USER_TM26, "Tm26", "Tm26", &config.tm26_initial_password, "tm26").await?;

    Ok(pool)
}

async fn seed_user(
    pool: &SqlitePool,
    id: &str,
    username: &str,
    display_name: &str,
    initial_password: &str,
    accent_theme: &str,
) -> ApiResult<()> {
    let exists: Option<(String,)> = sqlx::query_as("SELECT id FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;

    if exists.is_some() {
        return Ok(());
    }

    let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let password_hash = hash_password(initial_password)?;

    sqlx::query(
        "INSERT INTO users (id, username, display_name, password_hash, accent_theme, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(username)
    .bind(display_name)
    .bind(password_hash)
    .bind(accent_theme)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    for (idx, kw) in DEFAULT_KEYWORDS.iter().enumerate() {
        sqlx::query(
            "INSERT OR IGNORE INTO user_keywords (id, owner_id, label, sort_order, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(id)
        .bind(kw)
        .bind(idx as i32)
        .bind(&now)
        .execute(pool)
        .await?;
    }

    tracing::info!("Seeded private user account: {}", display_name);
    Ok(())
}
