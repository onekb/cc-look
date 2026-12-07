pub mod adapters;
pub mod commands;
pub mod core;
pub mod ingest;
pub mod storage;

use std::sync::{Arc, Mutex};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;

use crate::commands::AppState;
use crate::core::session::TelemetryHub;
use crate::ingest::antigravity_live::spawn_antigravity_live_listener;
use crate::ingest::opencode_sse::spawn_opencode_sse_listener;
use crate::ingest::server::spawn_ingest_server;
use crate::ingest::watcher::TranscriptWatcher;
use crate::storage::Storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "cc_look_lib=info".into()),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to get app_data_dir: {e}"))?;

            let storage = Arc::new(Storage::new(app_data_dir)?);
            let settings = storage.get_settings();

            // Run retention pruning on startup
            if let Ok(pruned) = storage.prune_old_sessions(settings.log_retention_days) {
                if pruned > 0 {
                    tracing::info!("Pruned {pruned} expired sessions");
                }
            }

            let hub = TelemetryHub::new(Arc::clone(&storage), app.handle().clone());

            // Position HUD window at top-right corner of primary monitor
            if let Some(hud_win) = app.get_webview_window("hud") {
                if let Ok(Some(monitor)) = hud_win.primary_monitor() {
                    let scale = monitor.scale_factor();
                    let screen_w = monitor.size().width as f64 / scale;
                    let x = (screen_w - 440.0).max(20.0);
                    let y = 56.0;
                    let _ = hud_win.set_position(tauri::Position::Logical(
                        tauri::LogicalPosition::new(x, y),
                    ));
                }
            }

            // Start local sidecar ingest server (hooks & direct plugin events)
            spawn_ingest_server(settings.ingest_port, Arc::clone(&hub));

            // Start native transcript incremental file watcher
            let watcher = TranscriptWatcher::start(Arc::clone(&hub));

            // Start OpenCode native SSE subscriber
            spawn_opencode_sse_listener(Arc::clone(&storage), Arc::clone(&hub));

            // Start the Antigravity language-server live stream subscriber
            let agy_live = spawn_antigravity_live_listener(Arc::clone(&storage), Arc::clone(&hub));

            // Setup system tray
            setup_tray(app.handle())?;

            app.manage(AppState {
                storage,
                hub,
                watcher: Mutex::new(Some(watcher)),
                agy_live,
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let minimize = window
                        .app_handle()
                        .try_state::<AppState>()
                        .map(|s| s.storage.get_settings().minimize_to_tray)
                        .unwrap_or(true);
                    if minimize {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::list_adapters,
            commands::install_adapter_hook,
            commands::uninstall_adapter_hook,
            commands::list_sessions,
            commands::get_session_detail,
            commands::delete_session,
            commands::clear_all_sessions,
            commands::get_dashboard_stats,
            commands::get_active_hud_cards,
            commands::dismiss_hud_card,
            commands::set_hud_pinned,
            commands::toggle_hud_window,
            commands::simulate_demo_session,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CC Look");
}

fn setup_tray(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let show_main = MenuItem::with_id(app, "show_main", "打开主控制台", true, None::<&str>)?;
    let toggle_hud = MenuItem::with_id(app, "toggle_hud", "显示 / 隐藏 HUD 浮窗", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 CC Look", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_main, &toggle_hud, &quit])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("CC Look — Agent Telemetry HUD")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show_main" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "toggle_hud" => {
                if let (Some(win), Some(state)) =
                    (app.get_webview_window("hud"), app.try_state::<AppState>())
                {
                    if win.is_visible().unwrap_or(false) {
                        state.hub.set_hud_pinned(false);
                        let _ = win.hide();
                    } else {
                        state.hub.set_hud_pinned(true);
                        let _ = win.show();
                    }
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
