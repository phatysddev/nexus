use super::*;
use nexus_core::domain::project::{Project, ProjectPermissionMode, SaveProjectInput};

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> Result<Vec<Project>, String> {
    state.0.list_projects().map_err(ipc_error)
}

#[tauri::command]
pub fn save_project(
    state: State<'_, AppState>,
    input: SaveProjectInput,
) -> Result<Project, String> {
    state.0.save_project(input).map_err(ipc_error)
}

#[tauri::command]
pub fn delete_project(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.0.delete_project(id).map_err(ipc_error)
}

#[tauri::command]
pub fn update_project_permission(
    state: State<'_, AppState>,
    project_id: String,
    permission_mode: ProjectPermissionMode,
) -> Result<Project, String> {
    state
        .0
        .update_project_permission(project_id, permission_mode)
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn pick_directory() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(pick_directory_blocking)
        .await
        .map_err(err_str)?
}

fn pick_directory_blocking() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("osascript")
            .args([
                "-e",
                "POSIX path of (choose folder with prompt \"Select project workspace directory\")",
            ])
            .output()
            .map_err(err_str)?;
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout)
                .trim()
                .trim_end_matches('/')
                .to_string();
            let normalized = if path.is_empty() {
                "/".to_string()
            } else {
                path
            };
            return Ok(Some(normalized));
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
            return Ok(None);
        }
        Err(err_str(stderr.trim()))
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(output) = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--directory",
                "--title=Select project workspace directory",
            ])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then_some(path));
            }
            if output.status.code() == Some(1) {
                return Ok(None);
            }
        }
        if let Ok(output) = std::process::Command::new("kdialog")
            .args(["--getexistingdirectory", "."])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then_some(path));
            }
            return Ok(None);
        }
        Err("No supported directory picker found (install zenity or kdialog)".into())
    }

    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
            $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
            if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .map_err(err_str)?;
        if !output.status.success() {
            return Err(err_str(String::from_utf8_lossy(&output.stderr).trim()));
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok((!path.is_empty()).then_some(path))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Err("Directory picker is not supported on this platform".into())
    }
}
