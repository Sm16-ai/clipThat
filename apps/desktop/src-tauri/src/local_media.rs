use axum::Router;
use std::path::PathBuf;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

pub fn editor_temp_root() -> PathBuf {
    std::env::temp_dir().join("ClipThat").join("editor")
}

/// Starts a tiny loopback-only (`127.0.0.1:0`) static file server for `%TEMP%\ClipThat\editor`
/// so the WebView editor `<video>`, Web Audio API tracks, and filmstrip `<img>` load reliably with Range support.
pub async fn start_local_editor_media_server() -> Result<u16, String> {
    let root = editor_temp_root();
    std::fs::create_dir_all(&root).map_err(|e| format!("Create editor temp root failed: {e}"))?;

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .nest_service("/editor", ServeDir::new(root))
        .layer(cors);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Bind local editor server failed: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Local addr failed: {e}"))?
        .port();

    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("Local editor media server stopped: {e}");
        }
    });

    Ok(port)
}
