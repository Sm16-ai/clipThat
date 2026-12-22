use server::config::ServerConfig;
use server::db::init_db;
use server::drive::GoogleDriveClient;
use server::state::AppState;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = ServerConfig::from_env();
    let pool = init_db(&config).await?;
    let drive = Arc::new(GoogleDriveClient::new(pool.clone(), config.clone()));
    let state = AppState::new(pool, config.clone(), drive);

    let app = server::build_router(state);
    let addr = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("ClipThat server listening on http://{}", addr);

    axum::serve(listener, app).await?;
    Ok(())
}
