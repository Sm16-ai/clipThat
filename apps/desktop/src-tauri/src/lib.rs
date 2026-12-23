mod clipboard;
mod commands;
mod config_store;
mod credentials;
mod local_media;
mod tray;
mod upload_queue;

use capture_engine::CaptureManager;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::Manager;
use tracing_subscriber::EnvFilter;

use crate::commands::DesktopState;
use crate::config_store::{load_local_config, resolve_binary};
use crate::local_media::start_local_editor_media_server;
use crate::tray::{attach_zero_webview_close_handler, setup_system_tray};
use crate::upload_queue::UploadQueue;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    let initial_config = load_local_config();
    let config_arc = Arc::new(Mutex::new(initial_config.clone()));
    let app_title_arc = Arc::new(Mutex::new("Sm16 Clip That".to_string()));
    let allow_exit = Arc::new(AtomicBool::new(false));
    let ffmpeg_path = resolve_binary("ffmpeg");
    let ffprobe_path = resolve_binary("ffprobe");

    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let allow_exit_setup = allow_exit.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(move |app| {
            let cfg_for_tray = config_arc.clone();
            let title_for_tray = app_title_arc.clone();
            setup_system_tray(app, title_for_tray, cfg_for_tray, allow_exit_setup.clone())?;

            if let Some(main_win) = app.get_webview_window("main") {
                if start_minimized {
                    // Started with Windows: destroy WebView2 immediately and stay silent in Tray
                    let _ = main_win.destroy();
                } else {
                    attach_zero_webview_close_handler(
                        &main_win,
                        config_arc.clone(),
                        allow_exit_setup.clone(),
                    );
                }
            }

            let rt_handle =
                tauri::async_runtime::block_on(async { tokio::runtime::Handle::current() });
            let local_media_port = tauri::async_runtime::block_on(start_local_editor_media_server())
                .unwrap_or(0);

            let (capture_mgr, mut artifact_rx) = CaptureManager::start(
                initial_config,
                ffmpeg_path.clone(),
                rt_handle.clone(),
            );
            let upload_queue = UploadQueue::new(config_arc.clone(), rt_handle.clone());

            let q_clone = upload_queue.clone();
            rt_handle.spawn(async move {
                while let Some(artifact) = artifact_rx.recv().await {
                    q_clone.enqueue_artifact(artifact);
                }
            });

            let http = reqwest::Client::builder()
                .user_agent("ClipThat-Desktop/0.1")
                .build()
                .expect("reqwest client");

            app.manage(DesktopState {
                config: config_arc,
                app_title: app_title_arc,
                allow_exit: allow_exit_setup,
                capture: capture_mgr,
                upload_queue,
                ffmpeg_path,
                ffprobe_path,
                local_media_port,
                http,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::save_session_token,
            commands::get_session_token,
            commands::clear_session_token,
            commands::set_profile_branding,
            commands::get_local_config,
            commands::save_local_config,
            commands::list_audio_devices,
            commands::get_capture_status,
            commands::get_upload_queue_status,
            commands::test_feedback_sound,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_close_to_tray,
            commands::prepare_app_restart,
            commands::cancel_app_restart,
            commands::prepare_clip_for_editor,
            commands::save_edited_clip_to_drive,
            commands::export_discord_clip,
            commands::cleanup_editor_temp,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ClipThat desktop application");

    let allow_exit_run = allow_exit.clone();
    app.run(move |_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
            if code.is_none() && !allow_exit_run.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}
