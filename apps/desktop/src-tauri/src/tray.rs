use parking_lot::Mutex;
use shared::LocalConfig;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::commands::DesktopState;

pub const TRAY_ID: &str = "clipthat-tray";

pub fn attach_zero_webview_close_handler(
    window: &WebviewWindow,
    config: Arc<Mutex<LocalConfig>>,
    allow_exit: Arc<AtomicBool>,
) {
    let win_clone = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            if !allow_exit.load(Ordering::SeqCst)
                && config.lock().system.minimize_to_tray_on_close
            {
                api.prevent_close();
                // CRITICAL: Destroy WebView2 completely so 0 MB of browser memory stays in game.
                let _ = win_clone.destroy();
            } else {
                allow_exit.store(true, Ordering::SeqCst);
            }
        }
    });
}

pub fn open_or_recreate_main_window(
    app: &AppHandle,
    title: &str,
    config: Arc<Mutex<LocalConfig>>,
    allow_exit: Arc<AtomicBool>,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.set_title(title);
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(1360.0, 840.0)
        .min_inner_size(1024.0, 640.0)
        .decorations(false)
        .background_color(Color(11, 11, 13, 255))
        .center()
        .build()
        .map_err(|e| format!("Recréation fenêtre échouée: {e}"))?;

    let _ = win.show();
    let _ = win.set_focus();
    attach_zero_webview_close_handler(&win, config, allow_exit);
    Ok(())
}

pub fn setup_system_tray(
    app: &tauri::App,
    app_title: Arc<Mutex<String>>,
    config: Arc<Mutex<LocalConfig>>,
    allow_exit: Arc<AtomicBool>,
    pending_update_check: Arc<AtomicBool>,
) -> Result<(), Box<dyn std::error::Error>> {
    let open_item = MenuItem::with_id(app, "open", "Ouvrir Clip That", true, None::<&str>)?;
    let update_item = MenuItem::with_id(
        app,
        "check-updates",
        "Rechercher des mises à jour",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "Quitter complètement", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &update_item, &quit_item])?;

    let title_for_menu = app_title.clone();
    let cfg_for_menu = config.clone();
    let exit_for_menu = allow_exit.clone();
    let upd_for_menu = pending_update_check.clone();
    let title_for_click = app_title.clone();
    let cfg_for_click = config.clone();
    let exit_for_click = allow_exit.clone();

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(app_title.lock().clone())
        .on_menu_event(move |app_handle, event| match event.id.as_ref() {
            "open" => {
                let title = title_for_menu.lock().clone();
                let _ = open_or_recreate_main_window(
                    app_handle,
                    &title,
                    cfg_for_menu.clone(),
                    exit_for_menu.clone(),
                );
            }
            "check-updates" => {
                let had_window = app_handle.get_webview_window("main").is_some();
                if !had_window {
                    upd_for_menu.store(true, Ordering::SeqCst);
                }
                let title = title_for_menu.lock().clone();
                let _ = open_or_recreate_main_window(
                    app_handle,
                    &title,
                    cfg_for_menu.clone(),
                    exit_for_menu.clone(),
                );
                if had_window {
                    let _ = app_handle.emit("tray-check-updates", ());
                }
            }
            "quit" => {
                exit_for_menu.store(true, Ordering::SeqCst);
                if let Some(state) = app_handle.try_state::<DesktopState>() {
                    state.capture.shutdown();
                }
                app_handle.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let title = title_for_click.lock().clone();
                let _ = open_or_recreate_main_window(
                    tray.app_handle(),
                    &title,
                    cfg_for_click.clone(),
                    exit_for_click.clone(),
                );
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

pub fn update_tray_and_window_title(app: &AppHandle, new_title: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(new_title));
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_title(new_title);
    }
}
