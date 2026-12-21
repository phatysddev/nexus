use tauri::{
    Manager, WindowEvent,
    image::Image,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_opener::OpenerExt;

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
pub fn install(app: &tauri::App, config_root: std::path::PathBuf) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id("open", "Open NEXUS").build(app)?;
    let config_item = MenuItemBuilder::with_id("config", "Open Config Folder").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit NEXUS").build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&open_item, &config_item])
        .separator()
        .item(&quit_item)
        .build()?;

    let tray = TrayIconBuilder::with_id("nexus-tray")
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

    #[cfg(target_os = "macos")]
    let tray = tray.icon_templated(Image::from_bytes(include_bytes!(
        "../icons/tray/tray-template@2x.png"
    ))?);
    #[cfg(not(target_os = "macos"))]
    let tray = tray.icon(Image::from_bytes(include_bytes!(
        "../icons/tray/tray-color.png"
    ))?);

    tray.build(app)?;
    Ok(())
}
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if window.label() == "quickbar" {
        if let WindowEvent::Focused(false) = event {
            let _ = window.hide();
        }
        return;
    }
    if window.label() == "main"
        && let WindowEvent::CloseRequested { api, .. } = event
    {
        let continue_in_tray = window
            .app_handle()
            .try_state::<crate::state::AppState>()
            .map(|s| s.0.current_config().runtime.continue_in_tray)
            .unwrap_or(true);
        if continue_in_tray {
            let _ = window.hide();
            api.prevent_close();
        }
    }
}
