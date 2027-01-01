//! Thin Tauri 2 shell. All business logic lives in `nexus-core`.

mod commands;
mod error;
mod events;
mod fs_auth;
mod state;
mod tray;
use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn toggle_quickbar(app: &tauri::AppHandle) {
    if let Some(qb) = app.get_webview_window("quickbar") {
        let visible = qb.is_visible().unwrap_or(false);
        if visible {
            let _ = qb.hide();
        } else {
            let _ = qb.center();
            let _ = qb.show();
            let _ = qb.set_focus();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_quickbar(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let runtime = Arc::new(nexus_core::NexusRuntime::initialize(Arc::new(
                events::DesktopEvents(app.handle().clone()),
            ))?);
            let shortcut = runtime.current_config().preferences.quick_bar_shortcut;
            if let Err(err) = app.global_shortcut().register(shortcut.as_str()) {
                tracing::warn!(shortcut = %shortcut, error = %err, "failed to register global quickbar shortcut");
            }
            app.manage(state::AppState(runtime.clone()));
            app.manage(state::PendingUpdate(std::sync::Mutex::new(None)));
            app.manage(commands::DirectoryPicker::default());
            app.manage(fs_auth::AuthorizedPaths::default());
            tray::install(app, runtime.paths().root().to_path_buf())?;
            let agent_runtime = runtime.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = agent_runtime.start_agent_watcher().await {
                    tracing::warn!(error=%err,"failed to start agent routing watcher");
                }
            });
            tauri::async_runtime::spawn(async move {
                if let Err(err) = runtime.start_brain_watcher().await {
                    tracing::warn!(error=%err,"failed to start Personal Brain watcher");
                }
                if let Err(err) = runtime.start_bridge().await {
                    tracing::warn!(error=%err,"failed to start local Axum bridge");
                }
                if let Err(err) = runtime.start_scheduler().await {
                    tracing::warn!(error=%err,"failed to start ProactiveScheduler");
                }
            });
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::core_version,
            commands::open_config_dir,
            commands::reveal_artifact,
            commands::list_agents,
            commands::save_agent,
            commands::draft_agent_from_prompt,
            commands::preview_agent_markdown,
            commands::test_studio_native,
            commands::test_studio_external,
            commands::delete_agent,
            commands::preview_agent_route,
            commands::reindex_agent_routing,
            commands::get_auto_routing,
            commands::update_auto_routing,
            commands::upload_agent_reference_image,
            commands::preview_agent_reference_image,
            commands::delete_agent_reference_image,
            commands::update_reference_privacy_tier,
            commands::list_memories,
            commands::save_memory,
            commands::delete_memory,
            commands::search_brain,
            commands::get_brain_index_status,
            commands::reindex_brain,
            commands::update_memory_search_settings,
            commands::get_budget_status,
            commands::get_providers_status,
            commands::test_provider_connection,
            commands::ping_provider_model,
            commands::list_ollama_models,
            commands::list_provider_models,
            commands::clear_provider_api_key,
            commands::update_privacy_routing_flags,
            commands::configure_provider,
            commands::update_budget_guard_config,
            commands::chat,
            commands::resume_chat_message,
            commands::stop_chat,
            commands::resolve_active_chat_session,
            commands::list_chat_threads,
            commands::create_chat_thread,
            commands::get_chat_thread,
            commands::save_chat_thread_draft,
            commands::delete_chat_thread,
            commands::run_generative_agent,
            commands::generate_asset_variants,
            commands::save_artifact_as,
            commands::list_mcp_servers,
            commands::test_mcp_connection,
            commands::list_mcp_tools,
            commands::update_mcp_server_config,
            commands::start_google_oauth,
            commands::get_google_auth_status,
            commands::disconnect_google_oauth,
            commands::set_plugin_mode,
            commands::list_approvals,
            commands::resolve_approval,
            commands::get_approval_deliveries,
            commands::list_scoped_approvals,
            commands::revoke_scoped_approval,
            commands::revoke_all_scoped_approvals,
            commands::query_audit_log,
            commands::export_audit_log,
commands::list_worktrees,commands::get_worktree_diff,commands::cleanup_worktree,
            commands::get_pending_autonomous_count,
            commands::get_notifications_config,
            commands::update_notifications_config,
            commands::send_test_notification,
            commands::get_overview_summary,
            commands::run_scheduled_job_now,
            commands::list_projects,
            commands::save_project,
            commands::update_project_permission,
            commands::delete_project,
            commands::pick_directory,
            commands::cancel_directory_picker,
            commands::pick_open_file,
            commands::pick_save_path,
            commands::list_tasks,
            commands::create_task,
            commands::update_task,
            commands::move_task_status,
            commands::accept_task,
            commands::list_sprints,
            commands::save_sprint,
            commands::plan_and_dispatch_goal,
            commands::cancel_task_run,
            commands::delete_task,
            commands::get_task_logs,
            commands::get_runtime_status,
            commands::get_runtime_logs,
            commands::emergency_stop_all,
            commands::restart_bridge,
            commands::run_adapter_preflight,
            commands::update_external_adapter_config,
            commands::open_run_log,
            commands::update_runtime_settings,
            commands::get_sandbox_status,
            commands::update_sandbox_settings,
            commands::list_remote_runtimes,
            commands::save_remote_runtime,
            commands::delete_remote_runtime,
            commands::test_remote_runtime,
            commands::get_privacy_settings,
            commands::update_privacy_settings,
            commands::get_builtin_tools_settings,
            commands::update_builtin_tools_settings,
            commands::hide_quickbar,
            commands::handoff_to_main,
            commands::get_storage_breakdown,
            commands::create_backup,
            commands::list_backups,
            commands::inspect_backup,
            commands::restore_backup,
            commands::export_personal_data,
            commands::get_backup_settings,
            commands::update_backup_settings,
            commands::get_preferences,
            commands::get_profile,
            commands::update_profile,
            commands::update_preferences,
            commands::update_quickbar_shortcut,
            commands::delete_all_local_data,
            commands::clear_cache,
            commands::get_system_info,
            commands::get_update_settings,
            commands::update_update_settings,
            commands::check_for_updates,
            commands::download_and_install_update,
            commands::restart_app,
            commands::run_system_doctor,
            commands::open_os_settings,
            commands::open_external_url,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("error while running NEXUS: {err}");
        std::process::exit(1);
    }
}
