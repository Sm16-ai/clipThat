pub mod auth;
pub mod capture;
pub mod config;
pub mod editor;
pub mod media;

pub use auth::*;
pub use capture::*;
pub use config::*;
pub use editor::*;
pub use media::*;

pub const USER_SM16: &str = "sm16";
pub const USER_TM26: &str = "tm26";
pub const ALLOWED_REACTIONS: &[&str] = &["😂", "🔥", "👍", "🤯", "💀"];
pub const DEFAULT_DRIVE_LIMIT_BYTES: i64 = 5 * 1024 * 1024 * 1024 * 1024; // 5 TiB

pub fn app_title_for_user(user_id: &str) -> &'static str {
    if user_id.eq_ignore_ascii_case(USER_TM26) {
        "Tm26 Clip That"
    } else {
        "Sm16 Clip That"
    }
}

pub fn other_user_info(user_id: &str) -> (&'static str, &'static str) {
    if user_id.eq_ignore_ascii_case(USER_TM26) {
        (USER_SM16, "Sm16")
    } else {
        (USER_TM26, "Tm26")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_app_titles_match_profiles() {
        assert_eq!(app_title_for_user(USER_SM16), "Sm16 Clip That");
        assert_eq!(app_title_for_user("Sm16"), "Sm16 Clip That");
        assert_eq!(app_title_for_user(USER_TM26), "Tm26 Clip That");
        assert_eq!(app_title_for_user("Tm26"), "Tm26 Clip That");
        assert_eq!(other_user_info(USER_SM16), (USER_TM26, "Tm26"));
        assert_eq!(other_user_info(USER_TM26), (USER_SM16, "Sm16"));
    }

    #[test]
    fn local_config_round_trip_and_defaults() {
        let cfg = LocalConfig::default();
        assert_eq!(cfg.capture.short_clip_secs, 30);
        assert_eq!(cfg.capture.long_clip_secs, 60);
        assert_eq!(cfg.capture.hotkey_short_clip, "F8");
        assert_eq!(cfg.capture.hotkey_long_clip, "F9");
        assert_eq!(cfg.capture.hotkey_screenshot, "F7");
        assert!(cfg.system.minimize_to_tray_on_close);

        let json = serde_json::to_string(&cfg).expect("serialize LocalConfig");
        let parsed: LocalConfig = serde_json::from_str(&json).expect("deserialize LocalConfig");
        assert_eq!(parsed.capture.short_clip_secs, 30);
        assert_eq!(parsed.audio.discord_process_name, "Discord.exe");
        assert_eq!(parsed.performance.profile, PerformanceProfile::Balanced);
        assert!(!parsed.performance.pause_uploads_while_gaming);

        // Backward compatibility: legacy config.json without `performance` or `timezone` field
        let legacy_json = r#"{"server_url":"https://sm16.fun"}"#;
        let legacy: LocalConfig =
            serde_json::from_str(legacy_json).expect("deserialize legacy LocalConfig");
        assert_eq!(legacy.performance.profile, PerformanceProfile::Balanced);
        assert!(!legacy.performance.pause_uploads_while_gaming);
        assert!(!legacy.performance.pause_uploads_in_rl_match);
        assert_eq!(legacy.system.timezone, "auto");
        assert_eq!(
            PerformanceProfile::Eco.upload_rate_limit_bytes_per_sec(),
            Some(250 * 1024)
        );
        assert_eq!(
            PerformanceProfile::Balanced.upload_rate_limit_bytes_per_sec(),
            Some(1024 * 1024)
        );
        assert_eq!(
            PerformanceProfile::Max.upload_rate_limit_bytes_per_sec(),
            None
        );

        let custom_5 = PerformanceConfig {
            profile: PerformanceProfile::Custom,
            custom_upload_limit_mbps: 5.0,
            ..Default::default()
        };
        assert_eq!(
            custom_5.effective_upload_rate_limit_bytes_per_sec(),
            Some(5 * 1024 * 1024)
        );
        let custom_unlimited = PerformanceConfig {
            profile: PerformanceProfile::Custom,
            custom_upload_limit_mbps: 0.0,
            ..Default::default()
        };
        assert_eq!(custom_unlimited.effective_upload_rate_limit_bytes_per_sec(), None);
    }

    #[test]
    fn audio_mix_default_detection() {
        let mut mix = AudioMixConfig::default();
        assert!(mix.is_default());
        mix.mic_volume = 1.4;
        assert!(!mix.is_default());
        mix.mic_volume = 1.0;
        mix.discord_muted = true;
        assert!(!mix.is_default());
    }

    #[test]
    fn media_item_and_edit_spec_round_trip() {
        let item = MediaItem {
            id: "clip-1".to_string(),
            owner_id: USER_SM16.to_string(),
            owner_display_name: "Sm16".to_string(),
            media_type: MediaType::Clip,
            title: "Double Flip Reset".to_string(),
            game_name: "Rocket League".to_string(),
            duration_ms: Some(30_000),
            file_size_bytes: 56_600_000,
            width: 1920,
            height: 1080,
            fps: Some(60.0),
            audio_tracks: 4,
            drive_file_id: "drive-abc".to_string(),
            thumbnail_url: "/api/media/clip-1/thumbnail".to_string(),
            stream_url: "/api/media/clip-1/stream".to_string(),
            download_url: "/api/media/clip-1/download".to_string(),
            created_at: "2026-12-22T20:00:00Z".to_string(),
            updated_at: "2026-12-22T20:00:00Z".to_string(),
            is_favorite: true,
            album_ids: vec!["alb-1".to_string()],
            reactions: vec![ReactionSummary {
                emoji: "🔥".to_string(),
                count: 2,
                reacted_by_me: true,
            }],
            comment_count: 1,
            share_token: None,
        };
        let s = serde_json::to_string(&item).unwrap();
        let back: MediaItem = serde_json::from_str(&s).unwrap();
        assert_eq!(back.id, "clip-1");
        assert_eq!(back.media_type, MediaType::Clip);

        let spec = EditJobSpec {
            media_id: "clip-1".to_string(),
            input_path: "in.mp4".to_string(),
            output_path: "out.mp4".to_string(),
            trim_start_sec: 2.0,
            trim_end_sec: 25.0,
            removed_segments: vec![TimeRange {
                start_sec: 10.0,
                end_sec: 12.0,
            }],
            speed_segments: vec![],
            global_speed: 1.0,
            preserve_pitch: true,
            mute_audio: false,
            crop: Some(CropRect {
                x: 100,
                y: 0,
                width: 1080,
                height: 1080,
                aspect_ratio: Some("1:1".to_string()),
            }),
            audio_mix: AudioMixConfig::default(),
            discord_export: false,
            encoder: VideoEncoderChoice::Auto,
        };
        let js = serde_json::to_string(&spec).unwrap();
        let parsed: EditJobSpec = serde_json::from_str(&js).unwrap();
        assert_eq!(parsed.removed_segments.len(), 1);
    }
}
