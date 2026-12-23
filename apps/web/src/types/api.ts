export type MediaType = 'clip' | 'screenshot';

export interface UserProfile {
  id: string;
  username: string;
  display_name: string;
  accent_theme: 'sm16' | 'tm26' | string;
  app_title: string;
  other_user_id: string;
  other_display_name: string;
}

export interface LoginResponse {
  user: UserProfile;
  token: string | null;
}

export interface ReactionSummary {
  emoji: string;
  count: number;
  reacted_by_me: boolean;
}

export interface MediaItem {
  id: string;
  owner_id: string;
  owner_display_name: string;
  media_type: MediaType;
  title: string;
  game_name: string;
  duration_ms: number | null;
  file_size_bytes: number;
  width: number;
  height: number;
  fps: number | null;
  audio_tracks: number;
  drive_file_id: string;
  thumbnail_url: string;
  stream_url: string;
  download_url: string;
  created_at: string;
  updated_at: string;
  is_favorite: boolean;
  album_ids: string[];
  reactions: ReactionSummary[];
  comment_count: number;
  share_token: string | null;
}

export interface MediaListResponse {
  items: MediaItem[];
  total: number;
}

export interface Comment {
  id: string;
  media_id: string;
  author_id: string;
  author_display_name: string;
  body: string;
  created_at: string;
}

export interface MediaDetailResponse {
  item: MediaItem;
  comments: Comment[];
}

export interface Album {
  id: string;
  owner_id: string;
  name: string;
  item_count: number;
  cover_media_id: string | null;
  cover_thumbnail_url: string | null;
  created_at: string;
  updated_at: string;
}

export interface KeywordTag {
  id: string;
  owner_id: string;
  label: string;
  sort_order: number;
  created_at: string;
}

export interface ShareLink {
  token: string;
  media_id: string;
  owner_id: string;
  created_at: string;
  revoked_at: string | null;
  public_url: string;
}

export interface DriveQuota {
  used_bytes: number;
  limit_bytes: number;
  connected: boolean;
  account_email: string | null;
}

export interface LibraryCounts {
  clips: number;
  screenshots: number;
  favorites: number;
}

export interface AppBootstrapResponse {
  user: UserProfile;
  my_counts: LibraryCounts;
  other_counts: LibraryCounts;
  my_albums: Album[];
  other_albums: Album[];
  my_keywords: KeywordTag[];
  games: string[];
  drive_quota: DriveQuota;
}

export type VideoResolution = 'p720' | 'p1080' | 'p1440' | 'native';
export type VideoEncoderChoice = 'auto' | 'nvenc' | 'amf' | 'qsv' | 'x264';
export type ScreenshotFormat = 'png' | 'webp';
export type PerformanceProfile = 'eco' | 'balanced' | 'max' | 'custom';
export type RlApiConnectionState = 'not_detected' | 'menu_or_freeplay' | 'in_match';

export interface RlApiSetupResult {
  ini_path: string;
  already_configured: boolean;
  restart_required: boolean;
}

export interface LocalConfig {
  server_url: string;
  video: {
    resolution: VideoResolution;
    fps: number;
    bitrate_kbps: number;
    encoder: VideoEncoderChoice;
  };
  audio: {
    mic_device_id: string | null;
    game_output_device_id: string | null;
    discord_process_name: string;
    capture_game_audio: boolean;
    capture_mic_audio: boolean;
    capture_discord_audio: boolean;
  };
  capture: {
    short_clip_secs: number;
    long_clip_secs: number;
    hotkey_short_clip: string;
    hotkey_long_clip: string;
    hotkey_screenshot: string;
    screenshot_format: ScreenshotFormat;
    game_aliases: Record<string, string>;
  };
  feedback: {
    sounds_enabled: boolean;
    sound_volume: number;
  };
  system: {
    auto_start_windows: boolean;
    minimize_to_tray_on_close: boolean;
    timezone: string;
  };
  performance: {
    profile: PerformanceProfile;
    pause_uploads_while_gaming: boolean;
    custom_upload_limit_mbps: number;
    pause_uploads_in_rl_match: boolean;
  };
}

export interface CaptureStatus {
  state: 'idle' | 'recording' | 'saving' | 'error';
  active_game: string | null;
  active_process: string | null;
  buffer_seconds: number;
  encoder_in_use: string;
  pending_uploads: number;
  last_error: string | null;
}

export interface UploadQueueStatus {
  pending_count: number;
  active_upload_title: string | null;
  last_error: string | null;
  paused_for_game: boolean;
  active_game_name: string | null;
  active_progress_percent: number | null;
  rate_limit_kbps: number | null;
  bytes_sent: number;
  total_bytes: number;
  current_speed_bps: number;
  pause_reason: string | null;
  rl_api_state: RlApiConnectionState;
  queue_index: number;
  queue_total: number;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  kind: 'input' | 'output';
}

export interface TimeRange {
  start_sec: number;
  end_sec: number;
}

export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
  aspect_ratio: string | null;
}

export interface AudioMixConfig {
  game_volume: number;
  game_muted: boolean;
  mic_volume: number;
  mic_muted: boolean;
  discord_volume: number;
  discord_muted: boolean;
}

export interface EditJobSpec {
  media_id: string;
  input_path: string;
  output_path: string;
  trim_start_sec: number;
  trim_end_sec: number;
  removed_segments: TimeRange[];
  speed_segments: Array<{
    start_sec: number;
    end_sec: number;
    speed: number;
    mute_audio: boolean;
  }>;
  global_speed: number;
  preserve_pitch: boolean;
  mute_audio: boolean;
  crop: CropRect | null;
  audio_mix: AudioMixConfig;
  discord_export: boolean;
  encoder: VideoEncoderChoice;
}

export interface EditProgressEvent {
  job_id: string;
  percent: number;
  stage: string;
  done: boolean;
  error: string | null;
}

export interface DemuxedTracksInfo {
  media_id: string;
  local_video_path: string;
  local_video_url: string;
  duration_sec: number;
  width: number;
  height: number;
  audio_track_count: number;
  filmstrip_urls: string[];
  game_track_url: string | null;
  mic_track_url: string | null;
  discord_track_url: string | null;
}

export const ALLOWED_REACTIONS = ['😂', '🔥', '👍', '🤯', '💀'] as const;
