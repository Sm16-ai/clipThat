pub mod auth;
pub mod config;
pub mod db;
pub mod drive;
pub mod error;
pub mod routes;
pub mod security;
pub mod state;

use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderValue, Method, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

use crate::state::AppState;

async fn security_headers_middleware(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert(
        "referrer-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("camera=(), microphone=()"),
    );
    resp
}

pub fn build_router(state: AppState) -> Router {
    let static_dir = state.config.static_dir.clone();
    let index_html = static_dir.join("index.html");

    let api = Router::new()
        // Auth (NO /register route!)
        .route("/auth/login", post(routes::auth::login))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/me", get(routes::auth::me))
        .route("/auth/change-password", post(routes::auth::change_password))
        // Bootstrap & Drive Quota
        .route("/bootstrap", get(routes::collections::bootstrap))
        .route("/drive/quota", get(routes::drive_admin::drive_quota))
        // Admin Drive OAuth
        .route("/admin/drive/connect", get(routes::drive_admin::drive_connect))
        .route(
            "/admin/drive/callback",
            get(routes::drive_admin::drive_callback),
        )
        // Media CRUD & Streaming
        .route("/media/upload-init", post(routes::media::upload_init))
        .route(
            "/media/confirm",
            post(routes::media::confirm_upload)
                .layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/media", get(routes::media::list_media))
        .route(
            "/media/:id",
            get(routes::media::get_media_detail)
                .patch(routes::media::update_media)
                .delete(routes::media::delete_media),
        )
        .route("/media/:id/favorite", post(routes::media::toggle_favorite))
        .route("/media/:id/albums", put(routes::media::assign_albums))
        .route("/media/:id/stream", get(routes::media::stream_media))
        .route("/media/:id/thumbnail", get(routes::media::get_thumbnail))
        .route("/media/:id/download", get(routes::media::download_media))
        // Reactions, Comments & Share Links
        .route("/media/:id/reactions", post(routes::social::toggle_reaction))
        .route(
            "/media/:id/comments",
            get(routes::social::list_comments).post(routes::social::create_comment),
        )
        .route("/comments/:id", delete(routes::social::delete_comment))
        .route(
            "/media/:id/share",
            post(routes::social::create_share_link).delete(routes::social::revoke_share_link),
        )
        // Albums & Keywords
        .route(
            "/albums",
            get(routes::collections::list_albums).post(routes::collections::create_album),
        )
        .route(
            "/albums/:id",
            patch(routes::collections::rename_album).delete(routes::collections::delete_album),
        )
        .route(
            "/keywords",
            get(routes::collections::list_keywords).post(routes::collections::create_keyword),
        )
        .route(
            "/keywords/:id",
            patch(routes::collections::rename_keyword).delete(routes::collections::delete_keyword),
        )
        .fallback(|| async {
            error::ApiError::NotFound("Route API introuvable.".to_string())
        });

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
            HeaderValue::from_static("http://tauri.localhost"),
            HeaderValue::from_static("https://tauri.localhost"),
            HeaderValue::from_static("tauri://localhost"),
        ]))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .allow_credentials(true);

    let spa_service = ServeDir::new(static_dir).fallback(ServeFile::new(index_html));

    Router::new()
        .nest("/api", api)
        .route("/s/:token", get(routes::social::public_share_page))
        .route("/s/:token/stream", get(routes::social::public_share_stream))
        .route(
            "/s/:token/thumbnail",
            get(routes::social::public_share_thumbnail),
        )
        .fallback_service(spa_service)
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(cors)
        .with_state(state)
}
