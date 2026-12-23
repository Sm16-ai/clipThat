use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use server::config::ServerConfig;
use server::db::init_db;
use server::drive::MockDriveClient;
use server::state::AppState;
use std::sync::Arc;
use tempfile::TempDir;
use tower::ServiceExt;

async fn setup_test_app() -> (axum::Router, Arc<MockDriveClient>, TempDir) {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("test.db");
    let config = ServerConfig {
        host: "127.0.0.1".to_string(),
        port: 8080,
        database_url: format!("sqlite://{}?mode=rwc", db_path.to_string_lossy().replace('\\', "/")),
        data_dir: dir.path().to_path_buf(),
        static_dir: dir.path().join("static"),
        public_base_url: "https://clips.example.com".to_string(),
        cookie_secure: false,
        app_secret: "test-secret-key-32-bytes-minimum-ok!".to_string(),
        sm16_initial_password: "Sm16Password123".to_string(),
        tm26_initial_password: "Tm26Password123".to_string(),
        google_client_id: "cid".to_string(),
        google_client_secret: "csec".to_string(),
        google_redirect_uri: "https://clips.example.com/api/admin/drive/callback".to_string(),
        google_drive_folder_id: "folder-1".to_string(),
    };

    let pool = init_db(&config).await.unwrap();
    let drive = Arc::new(MockDriveClient::new());
    let state = AppState::new(pool, config, drive.clone());
    (server::build_router(state), drive, dir)
}

async fn json_body(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn login_desktop(app: &axum::Router, username: &str, password: &str, ip: &str) -> String {
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", ip)
        .body(Body::from(
            json!({
                "username": username,
                "password": password,
                "client_type": "desktop"
            })
            .to_string(),
        ))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    body["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn auth_no_register_and_rate_limiting() {
    let (app, _drive, _dir) = setup_test_app().await;

    // /register must NOT exist
    let reg_req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/register")
        .body(Body::empty())
        .unwrap();
    let reg_resp = app.clone().oneshot(reg_req).await.unwrap();
    assert_eq!(reg_resp.status(), StatusCode::NOT_FOUND);

    // 5 failed login attempts allowed, 6th returns 429
    for i in 0..5 {
        let req = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", "203.0.113.10")
            .body(Body::from(
                json!({
                    "username": "Sm16",
                    "password": format!("wrong-{i}"),
                    "client_type": "web"
                })
                .to_string(),
            ))
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    let req6 = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", "203.0.113.10")
        .body(Body::from(
            json!({
                "username": "Sm16",
                "password": "Sm16Password123",
                "client_type": "web"
            })
            .to_string(),
        ))
        .unwrap();
    let resp6 = app.clone().oneshot(req6).await.unwrap();
    assert_eq!(resp6.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn strict_owner_permissions_streaming_reactions_comments_and_share() {
    let (app, drive, _dir) = setup_test_app().await;

    let sm16_token = login_desktop(&app, "Sm16", "Sm16Password123", "10.0.0.1").await;
    let tm26_token = login_desktop(&app, "Tm26", "Tm26Password123", "10.0.0.2").await;

    // Sm16 initiates upload & confirms clip
    let init_req = Request::builder()
        .method(Method::POST)
        .uri("/api/media/upload-init")
        .header("authorization", format!("Bearer {sm16_token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "filename": "clip.mp4",
                "mime_type": "video/mp4",
                "file_size_bytes": 64,
                "media_type": "clip",
                "replace_media_id": null
            })
            .to_string(),
        ))
        .unwrap();
    let init_resp = app.clone().oneshot(init_req).await.unwrap();
    assert_eq!(init_resp.status(), StatusCode::OK);
    let init_json = json_body(init_resp).await;
    let media_id = init_json["media_id"].as_str().unwrap().to_string();

    let mock_video_bytes: Vec<u8> = (0u8..64u8).collect();
    drive.insert_mock_file("drive-file-1", "video/mp4", mock_video_bytes.clone());

    let confirm_req = Request::builder()
        .method(Method::POST)
        .uri("/api/media/confirm")
        .header("authorization", format!("Bearer {sm16_token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "media_id": media_id,
                "drive_file_id": "drive-file-1",
                "media_type": "clip",
                "title": "Double Flip Reset",
                "game_name": "Rocket League",
                "duration_ms": 30000,
                "file_size_bytes": 64,
                "width": 1920,
                "height": 1080,
                "fps": 60.0,
                "audio_tracks": 4,
                "thumbnail_base64": null,
                "thumbnail_ext": null,
                "replace_existing": false
            })
            .to_string(),
        ))
        .unwrap();
    let confirm_resp = app.clone().oneshot(confirm_req).await.unwrap();
    assert_eq!(confirm_resp.status(), StatusCode::OK);
    let clip_json = json_body(confirm_resp).await;
    let signed_stream_url = clip_json["stream_url"].as_str().unwrap().to_string();

    // Tm26 can stream with Range -> 206 Partial Content (even via signed URL without Bearer)
    let stream_req = Request::builder()
        .method(Method::GET)
        .uri(&signed_stream_url)
        .header("range", "bytes=0-15")
        .body(Body::empty())
        .unwrap();
    let stream_resp = app.clone().oneshot(stream_req).await.unwrap();
    assert_eq!(stream_resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        stream_resp.headers().get("content-range").unwrap(),
        "bytes 0-15/64"
    );
    let chunk = stream_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(chunk.as_ref(), &mock_video_bytes[0..=15]);

    // Tm26 CANNOT rename Sm16's clip -> 403 Forbidden
    let rename_req = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/media/{media_id}"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "title": "Hacked" }).to_string()))
        .unwrap();
    let rename_resp = app.clone().oneshot(rename_req).await.unwrap();
    assert_eq!(rename_resp.status(), StatusCode::FORBIDDEN);

    // Tm26 CANNOT delete Sm16's clip -> 403 Forbidden
    let del_req = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/media/{media_id}"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .body(Body::empty())
        .unwrap();
    let del_resp = app.clone().oneshot(del_req).await.unwrap();
    assert_eq!(del_resp.status(), StatusCode::FORBIDDEN);

    // Tm26 CANNOT replace Sm16's clip on Drive -> 403 Forbidden
    let rep_req = Request::builder()
        .method(Method::POST)
        .uri("/api/media/upload-init")
        .header("authorization", format!("Bearer {tm26_token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "filename": "clip.mp4",
                "mime_type": "video/mp4",
                "file_size_bytes": 64,
                "media_type": "clip",
                "replace_media_id": media_id
            })
            .to_string(),
        ))
        .unwrap();
    let rep_resp = app.clone().oneshot(rep_req).await.unwrap();
    assert_eq!(rep_resp.status(), StatusCode::FORBIDDEN);

    // Tm26 CAN favorite, react, and comment on Sm16's clip
    let fav_req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/media/{media_id}/favorite"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .body(Body::empty())
        .unwrap();
    let fav_resp = app.clone().oneshot(fav_req).await.unwrap();
    assert_eq!(fav_resp.status(), StatusCode::OK);
    assert_eq!(json_body(fav_resp).await["is_favorite"], true);

    let react_req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/media/{media_id}/reactions"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "emoji": "🔥" }).to_string()))
        .unwrap();
    let react_resp = app.clone().oneshot(react_req).await.unwrap();
    assert_eq!(react_resp.status(), StatusCode::OK);
    let react_body = json_body(react_resp).await;
    assert_eq!(react_body["reactions"][0]["emoji"], "🔥");
    assert_eq!(react_body["reactions"][0]["count"], 1);

    let com_req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/media/{media_id}/comments"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "body": "Propre ce clip !" }).to_string()))
        .unwrap();
    let com_resp = app.clone().oneshot(com_req).await.unwrap();
    assert_eq!(com_resp.status(), StatusCode::OK);
    let comment_id = json_body(com_resp).await["id"].as_str().unwrap().to_string();

    // Sm16 CANNOT delete Tm26's comment -> 403 Forbidden
    let del_com_sm16 = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/comments/{comment_id}"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(del_com_sm16).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    // Tm26 CAN delete own comment
    let del_com_tm26 = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/comments/{comment_id}"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(del_com_tm26).await.unwrap().status(),
        StatusCode::OK
    );

    // Share link: Tm26 forbidden, Sm16 allowed, OpenGraph HTML served, revoke returns 404
    let share_tm26 = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/media/{media_id}/share"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(share_tm26).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    let share_sm16 = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/media/{media_id}/share"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .body(Body::empty())
        .unwrap();
    let share_resp = app.clone().oneshot(share_sm16).await.unwrap();
    assert_eq!(share_resp.status(), StatusCode::OK);
    let token = json_body(share_resp).await["share"]["token"]
        .as_str()
        .unwrap()
        .to_string();

    let og_req = Request::builder()
        .method(Method::GET)
        .uri(format!("/s/{token}"))
        .body(Body::empty())
        .unwrap();
    let og_resp = app.clone().oneshot(og_req).await.unwrap();
    assert_eq!(og_resp.status(), StatusCode::OK);
    let og_html = String::from_utf8(
        og_resp.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(og_html.contains("og:video"));
    assert!(og_html.contains("og:video:secure_url"));
    assert!(og_html.contains("og:video:type"));
    assert!(og_html.contains("og:url"));
    assert!(og_html.contains("og:image:width"));
    assert!(og_html.contains("twitter:player:stream"));
    assert!(og_html.contains("og:image"));
    assert!(og_html.contains("Double Flip Reset"));

    // Revoke share link
    let revoke_req = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/media/{media_id}/share"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(revoke_req).await.unwrap().status(),
        StatusCode::OK
    );

    let og_after = Request::builder()
        .method(Method::GET)
        .uri(format!("/s/{token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(og_after).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn change_password_works() {
    let (app, _drive, _dir) = setup_test_app().await;
    let token = login_desktop(&app, "Sm16", "Sm16Password123", "10.0.0.9").await;

    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/change-password")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "current_password": "Sm16Password123",
                "new_password": "NewSuperPassword99!"
            })
            .to_string(),
        ))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::OK
    );

    // New password works
    let _new_tok = login_desktop(&app, "Sm16", "NewSuperPassword99!", "10.0.0.10").await;
}

#[tokio::test]
async fn keywords_crud_including_rename_and_owner_isolation() {
    let (app, _drive, _dir) = setup_test_app().await;
    let sm16_token = login_desktop(&app, "Sm16", "Sm16Password123", "10.0.0.21").await;
    let tm26_token = login_desktop(&app, "Tm26", "Tm26Password123", "10.0.0.22").await;

    // Create two keywords
    let create_req = |label: &str| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/keywords")
            .header("authorization", format!("Bearer {sm16_token}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({ "label": label }).to_string()))
            .unwrap()
    };
    let resp1 = app.clone().oneshot(create_req("Ceiling Shot")).await.unwrap();
    assert_eq!(resp1.status(), StatusCode::OK);
    let kw1_id = json_body(resp1).await["id"].as_str().unwrap().to_string();

    let resp2 = app.clone().oneshot(create_req("Breezi")).await.unwrap();
    assert_eq!(resp2.status(), StatusCode::OK);

    // Tm26 cannot rename Sm16's keyword -> 403
    let forbidden_rename = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/keywords/{kw1_id}"))
        .header("authorization", format!("Bearer {tm26_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "label": "Hacked" }).to_string()))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(forbidden_rename).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    // Duplicate rename -> 409 Conflict
    let dup_rename = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/keywords/{kw1_id}"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "label": "Breezi" }).to_string()))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(dup_rename).await.unwrap().status(),
        StatusCode::CONFLICT
    );

    // Owner rename succeeds -> 200
    let ok_rename = Request::builder()
        .method(Method::PATCH)
        .uri(format!("/api/keywords/{kw1_id}"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "label": "Ceiling Pinch" }).to_string()))
        .unwrap();
    let ok_resp = app.clone().oneshot(ok_rename).await.unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    assert_eq!(json_body(ok_resp).await["label"], "Ceiling Pinch");

    // Delete succeeds -> 200
    let del_req = Request::builder()
        .method(Method::DELETE)
        .uri(format!("/api/keywords/{kw1_id}"))
        .header("authorization", format!("Bearer {sm16_token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(del_req).await.unwrap().status(),
        StatusCode::OK
    );
}
