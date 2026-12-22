use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub public_base_url: String,
    pub cookie_secure: bool,
    pub app_secret: String,
    pub sm16_initial_password: String,
    pub tm26_initial_password: String,
    pub google_client_id: String,
    pub google_client_secret: String,
    pub google_redirect_uri: String,
    pub google_drive_folder_id: String,
}

impl ServerConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = std::env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let data_dir = PathBuf::from(
            std::env::var("DATA_DIR").unwrap_or_else(|_| "./data".to_string()),
        );
        let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
            let db_path = data_dir.join("clipthat.db");
            format!("sqlite://{}?mode=rwc", db_path.to_string_lossy().replace('\\', "/"))
        });
        let static_dir = PathBuf::from(
            std::env::var("STATIC_DIR").unwrap_or_else(|_| "./apps/web/dist".to_string()),
        );
        let public_base_url = std::env::var("PUBLIC_BASE_URL")
            .unwrap_or_else(|_| format!("http://127.0.0.1:{}", port))
            .trim_end_matches('/')
            .to_string();
        let cookie_secure = std::env::var("COOKIE_SECURE")
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or_else(|_| public_base_url.starts_with("https://"));
        let app_secret = std::env::var("APP_SECRET").unwrap_or_else(|_| {
            "clipthat-dev-secret-change-me-in-production-32bytes!".to_string()
        });
        let sm16_initial_password = std::env::var("SM16_INITIAL_PASSWORD")
            .unwrap_or_else(|_| "Sm16ChangeMe!".to_string());
        let tm26_initial_password = std::env::var("TM26_INITIAL_PASSWORD")
            .unwrap_or_else(|_| "Tm26ChangeMe!".to_string());
        let google_client_id = std::env::var("GOOGLE_CLIENT_ID").unwrap_or_default();
        let google_client_secret = std::env::var("GOOGLE_CLIENT_SECRET").unwrap_or_default();
        let google_redirect_uri = std::env::var("GOOGLE_REDIRECT_URI")
            .unwrap_or_else(|_| format!("{}/api/admin/drive/callback", public_base_url));
        let google_drive_folder_id = std::env::var("GOOGLE_DRIVE_FOLDER_ID").unwrap_or_default();

        Self {
            host,
            port,
            database_url,
            data_dir,
            static_dir,
            public_base_url,
            cookie_secure,
            app_secret,
            sm16_initial_password,
            tm26_initial_password,
            google_client_id,
            google_client_secret,
            google_redirect_uri,
            google_drive_folder_id,
        }
    }

    pub fn thumbnails_dir(&self) -> PathBuf {
        self.data_dir.join("thumbnails")
    }
}
