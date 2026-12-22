use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
};
use axum::http::{HeaderValue, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::Router;
use std::path::PathBuf;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

pub fn editor_temp_root() -> PathBuf {
    std::env::temp_dir().join("ClipThat").join("editor")
}

async fn no_store_middleware(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

pub fn build_local_media_router(root: PathBuf) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers([ACCEPT_RANGES, CONTENT_RANGE, CONTENT_LENGTH, CONTENT_TYPE]);

    Router::new()
        .nest_service("/editor", ServeDir::new(root))
        .layer(middleware::from_fn(no_store_middleware))
        .layer(cors)
}

/// Starts a tiny loopback-only (`127.0.0.1:0`) static file server for `%TEMP%\ClipThat\editor`
/// so the WebView editor `<video>`, Web Audio API tracks, and filmstrip `<img>` load reliably
/// with full HTTP Range (`206 Partial Content`) and CORS support.
pub async fn start_local_editor_media_server() -> Result<u16, String> {
    let root = editor_temp_root();
    std::fs::create_dir_all(&root).map_err(|e| format!("Create editor temp root failed: {e}"))?;

    let app = build_local_media_router(root);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn loopback_media_server_supports_range_206_and_cors() {
        let dir = std::env::temp_dir().join(format!(
            "clipthat_local_media_test_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let payload: Vec<u8> = (0u8..128u8).collect();
        std::fs::write(dir.join("clip.mp4"), &payload).unwrap();

        let app = build_local_media_router(dir.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let resp = client
            .get(format!("http://127.0.0.1:{port}/editor/clip.mp4"))
            .header("Origin", "http://localhost:5173")
            .header("Range", "bytes=10-25")
            .send()
            .await
            .unwrap();

        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers()
                .get("accept-ranges")
                .and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        assert_eq!(
            resp.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
            Some("bytes 10-25/128")
        );
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );
        let body = resp.bytes().await.unwrap();
        assert_eq!(body.as_ref(), &payload[10..=25]);

        handle.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
