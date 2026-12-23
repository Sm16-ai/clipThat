use serde::{Deserialize, Serialize};

use crate::UserProfile;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MediaType {
    Clip,
    Screenshot,
}

impl MediaType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaType::Clip => "clip",
            MediaType::Screenshot => "screenshot",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "screenshot" => MediaType::Screenshot,
            _ => MediaType::Clip,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: String,
    pub owner_id: String,
    pub owner_display_name: String,
    pub media_type: MediaType,
    pub title: String,
    pub game_name: String,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub fps: Option<f32>,
    pub audio_tracks: i32,
    pub drive_file_id: String,
    pub thumbnail_url: String,
    pub stream_url: String,
    pub download_url: String,
    pub created_at: String,
    pub updated_at: String,
    pub is_favorite: bool,
    pub album_ids: Vec<String>,
    pub reactions: Vec<ReactionSummary>,
    pub comment_count: i64,
    pub share_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub item_count: i64,
    pub cover_media_id: Option<String>,
    pub cover_thumbnail_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeywordTag {
    pub id: String,
    pub owner_id: String,
    pub label: String,
    pub sort_order: i32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub id: String,
    pub media_id: String,
    pub user_id: String,
    pub emoji: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReactionSummary {
    pub emoji: String,
    pub count: i64,
    pub reacted_by_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub media_id: String,
    pub author_id: String,
    pub author_display_name: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareLink {
    pub token: String,
    pub media_id: String,
    pub owner_id: String,
    pub created_at: String,
    pub revoked_at: Option<String>,
    pub public_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareLinkResponse {
    pub share: Option<ShareLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveQuota {
    pub used_bytes: i64,
    pub limit_bytes: i64,
    pub connected: bool,
    pub account_email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumableUploadInitRequest {
    pub filename: String,
    pub mime_type: String,
    pub file_size_bytes: i64,
    pub media_type: MediaType,
    /// When set, replaces an existing clip's Drive file in-place (must be owned by caller).
    pub replace_media_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumableUploadInitResponse {
    pub media_id: String,
    pub upload_url: String,
    pub drive_file_id: Option<String>,
    pub replace_existing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmUploadRequest {
    pub media_id: String,
    pub drive_file_id: String,
    pub media_type: MediaType,
    pub title: String,
    pub game_name: String,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub fps: Option<f32>,
    pub audio_tracks: i32,
    pub thumbnail_base64: Option<String>,
    pub thumbnail_ext: Option<String>,
    #[serde(default)]
    pub replace_existing: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaFilterQuery {
    pub owner: Option<String>,
    pub media_type: Option<String>,
    pub game: Option<String>,
    pub keyword: Option<String>,
    pub album_id: Option<String>,
    pub favorites_only: Option<bool>,
    pub search: Option<String>,
    pub sort: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaListResponse {
    pub items: Vec<MediaItem>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaDetailResponse {
    pub item: MediaItem,
    pub comments: Vec<Comment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMediaRequest {
    pub title: Option<String>,
    pub game_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAlbumRequest {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameAlbumRequest {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignAlbumsRequest {
    pub album_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateKeywordRequest {
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameKeywordRequest {
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleReactionRequest {
    pub emoji: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleReactionResponse {
    pub reactions: Vec<ReactionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCommentRequest {
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FavoriteToggleResponse {
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryCounts {
    pub clips: i64,
    pub screenshots: i64,
    pub favorites: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppBootstrapResponse {
    pub user: UserProfile,
    pub my_counts: LibraryCounts,
    pub other_counts: LibraryCounts,
    pub my_albums: Vec<Album>,
    pub other_albums: Vec<Album>,
    pub my_keywords: Vec<KeywordTag>,
    pub games: Vec<String>,
    pub drive_quota: DriveQuota,
}
