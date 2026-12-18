//! Thin Tauri 2 shell. All business logic lives in `nexus-core`.

mod commands;

use std::sync::Mutex;

use commands::AppState;
use nexus_core::agents::AgentRegistry;
use nexus_core::scheduler::{ProactiveScheduler, collect_scheduled_jobs};
use tauri::{
    Manager, WindowEvent,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_opener::OpenerExt;

struct SchedulerState(
    #[allow(dead_code)]
    Mutex<Option<ProactiveScheduler>>,
);

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let state = AppState::initialize().map_err(std::io::Error::other)?;
            let config_root = state.config.paths.root().to_path_buf();
            let cfg_for_sched = state.config.config.clone();
            let agents_dir = state.config.paths.agents_dir();
            app.manage(state);
            app.manage(SchedulerState(Mutex::new(None)));

            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let agents = AgentRegistry::load_dir(&agents_dir)
                    .map(|(reg, _)| reg.list().cloned().collect::<Vec<_>>())
                    .unwrap_or_default();
                let jobs = collect_scheduled_jobs(&cfg_for_sched, &agents);
                let cb_handle = app_handle.clone();
                match ProactiveScheduler::start(jobs, move |job| {
                    let h = cb_handle.clone();
                    async move {
                        if let Err(err) = commands::execute_scheduled_job(&h, job).await {
                            tracing::warn!(error = %err, "scheduled proactive job failed");
                        }
                    }
                })
                .await
                {
                    Ok(sched) => {
                        let holder = app_handle.state::<SchedulerState>();
                        let mut guard = holder.0.lock().unwrap_or_else(|e| e.into_inner());
                        *guard = Some(sched);
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "failed to start ProactiveScheduler");
                    }
                }
            });

            let open_item = MenuItemBuilder::with_id("open", "Open NEXUS").build(app)?;
            let config_item =
                MenuItemBuilder::with_id("config", "Open Config Folder").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit NEXUS").build(app)?;

            let menu = MenuBuilder::new(app)
                .items(&[&open_item, &config_item])
                .separator()
                .item(&quit_item)
                .build()?;

            let mut tray = TrayIconBuilder::with_id("nexus-tray")
                .tooltip("NEXUS — Idle")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
                    "config" => {
                        let path_str = config_root.to_string_lossy().into_owned();
                        if let Err(err) = app.opener().open_path(&path_str, None::<&str>) {
                            tracing::warn!(error = %err, "failed to open config directory");
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }

            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::core_version,
            commands::get_config_dir,
            commands::open_config_dir,
            commands::reveal_artifact,
            commands::list_agents,
            commands::save_agent,
            commands::list_memories,
            commands::save_memory,
            commands::delete_memory,
            commands::get_budget_status,
            commands::get_providers_status,
            commands::test_provider_connection,
            commands::chat,
            commands::run_agent,
            commands::run_generative_agent,
            commands::test_native_agent,
            commands::list_mcp_servers,
            commands::test_mcp_connection,
            commands::list_mcp_tools,
            commands::update_mcp_server_config,
            commands::list_approvals,
            commands::resolve_approval,
            commands::get_pending_approval_count,
            commands::get_notifications_config,
            commands::update_notifications_config,
            commands::send_test_notification,
            commands::get_overview_summary,
            commands::run_scheduled_job_now,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("error while running NEXUS: {err}");
        std::process::exit(1);
    }
}
