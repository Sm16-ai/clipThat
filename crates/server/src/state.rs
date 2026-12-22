use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::config::ServerConfig;
use crate::drive::DriveStorage;
use crate::security::LoginRateLimiter;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: ServerConfig,
    pub drive: Arc<dyn DriveStorage>,
    pub login_limiter: Arc<LoginRateLimiter>,
    pub oauth_states: Arc<Mutex<HashMap<String, Instant>>>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: ServerConfig, drive: Arc<dyn DriveStorage>) -> Self {
        Self {
            pool,
            config,
            drive,
            login_limiter: Arc::new(LoginRateLimiter::new(5, 60)),
            oauth_states: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}
