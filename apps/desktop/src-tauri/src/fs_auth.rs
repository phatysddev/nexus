//! Host-side authorization gate binding Tauri IPC filesystem operations to
//! either canonical NEXUS-owned roots or one-shot native OS dialog selection tokens.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nexus_core::NexusRuntime;
use serde::{Deserialize, Serialize};

const TOKEN_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionKind {
    Image,
    Backup,
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathSelection {
    pub path: String,
    pub token: String,
}

struct AuthorizedEntry {
    path: PathBuf,
    kind: SelectionKind,
    issued_at: Instant,
}

#[derive(Default)]
pub struct AuthorizedPaths(Mutex<HashMap<String, AuthorizedEntry>>);

fn normalize_no_parent_traversal(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("path cannot be empty".into());
    }
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("path traversal segments (`..`) are not permitted".into());
    }
    std::path::absolute(path).map_err(|e| format!("invalid path: {e}"))
}

impl AuthorizedPaths {
    pub fn issue(&self, path: PathBuf, kind: SelectionKind) -> Result<PathSelection, String> {
        let normalized = normalize_no_parent_traversal(&path)?;
        let token = NexusRuntime::new_selection_token();
        let now = Instant::now();
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, entry| now.duration_since(entry.issued_at) < TOKEN_TTL);
        guard.insert(
            token.clone(),
            AuthorizedEntry {
                path: normalized.clone(),
                kind,
                issued_at: now,
            },
        );
        Ok(PathSelection {
            path: normalized.display().to_string(),
            token,
        })
    }

    pub fn consume(
        &self,
        token: &str,
        expected_kind: SelectionKind,
        requested_path: &Path,
    ) -> Result<PathBuf, String> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return Err("missing selection token".into());
        }
        let requested = normalize_no_parent_traversal(requested_path)?;
        let now = Instant::now();
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, entry| now.duration_since(entry.issued_at) < TOKEN_TTL);
        let Some(entry) = guard.remove(trimmed) else {
            return Err("selection token is invalid, expired, or already used".into());
        };
        if entry.kind != expected_kind {
            return Err("selection token was not issued for this operation".into());
        }
        if entry.path != requested {
            return Err("selection token does not match the requested path".into());
        }
        Ok(requested)
    }
}

/// Authorizes an IPC path when it either resides safely inside one of `allowed_roots`
/// (checked via `safe_fs` without following symlinks/reparse points) or is backed by
/// a matching one-shot native OS dialog selection token.
pub fn authorize_path(
    runtime: &NexusRuntime,
    auth: &AuthorizedPaths,
    requested: &str,
    allowed_roots: &[PathBuf],
    token: Option<&str>,
    expected_kind: SelectionKind,
) -> Result<PathBuf, String> {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return Err("path cannot be empty".into());
    }
    let candidate = normalize_no_parent_traversal(Path::new(trimmed))?;

    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        return auth.consume(tok, expected_kind, &candidate);
    }

    if allowed_roots
        .iter()
        .any(|root| runtime.is_safe_contained_path(root, &candidate))
    {
        return Ok(candidate);
    }

    Err(format!(
        "path `{}` is outside authorized NEXUS directories and lacks a native dialog selection token",
        candidate.display()
    ))
}

fn sanitize_dialog_filename(raw: Option<&str>) -> String {
    let cleaned: String = raw
        .unwrap_or("export")
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(120)
        .collect();
    if cleaned.is_empty() {
        "export".into()
    } else {
        cleaned
    }
}

pub fn pick_open_file_blocking(kind: SelectionKind) -> Result<Option<PathBuf>, String> {
    let prompt = match kind {
        SelectionKind::Image => "Select a reference image",
        SelectionKind::Backup => "Select a NEXUS backup archive",
        SelectionKind::Save => return Err("invalid open dialog kind".into()),
    };

    #[cfg(target_os = "macos")]
    {
        let type_clause = match kind {
            SelectionKind::Image => " of type {\"public.image\"}",
            SelectionKind::Backup => " of type {\"zip\"}",
            SelectionKind::Save => "",
        };
        let script = format!("POSIX path of (choose file with prompt \"{prompt}\"{type_clause})");
        let output = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
            return Ok(None);
        }
        Err(stderr.trim().to_string())
    }

    #[cfg(target_os = "linux")]
    {
        let filter = match kind {
            SelectionKind::Image => "--file-filter=Images | *.png *.jpg *.jpeg *.webp",
            SelectionKind::Backup => "--file-filter=ZIP backups | *.zip",
            SelectionKind::Save => "",
        };
        if let Ok(output) = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                &format!("--title={prompt}"),
                filter,
            ])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
            }
            if output.status.code() == Some(1) {
                return Ok(None);
            }
        }
        if let Ok(output) = std::process::Command::new("kdialog")
            .args(["--getopenfilename", "."])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
            }
            return Ok(None);
        }
        Err("No supported file picker found (install zenity or kdialog)".into())
    }

    #[cfg(target_os = "windows")]
    {
        let filter = match kind {
            SelectionKind::Image => "Images|*.png;*.jpg;*.jpeg;*.webp",
            SelectionKind::Backup => "NEXUS Backups|*.zip",
            SelectionKind::Save => "All files|*.*",
        };
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '{prompt}'; \
             $d.Filter = '{filter}'; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok((!path.is_empty()).then(|| PathBuf::from(path)))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = prompt;
        Err("File picker is not supported on this platform".into())
    }
}

pub fn pick_save_path_blocking(default_name: Option<&str>) -> Result<Option<PathBuf>, String> {
    let safe_name = sanitize_dialog_filename(default_name);

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "POSIX path of (choose file name with prompt \"Save file as\" default name \"{safe_name}\")"
        );
        let output = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
            return Ok(None);
        }
        Err(stderr.trim().to_string())
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(output) = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                &format!("--filename={safe_name}"),
            ])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
            }
            if output.status.code() == Some(1) {
                return Ok(None);
            }
        }
        if let Ok(output) = std::process::Command::new("kdialog")
            .args(["--getsavefilename", &safe_name])
            .output()
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
            }
            return Ok(None);
        }
        Err("No supported save dialog found (install zenity or kdialog)".into())
    }

    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.SaveFileDialog; \
             $d.FileName = '{safe_name}'; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok((!path.is_empty()).then(|| PathBuf::from(path)))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = safe_name;
        Err("Save dialog is not supported on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_core::config::NexusPaths;
    use nexus_core::scheduler::{EventEmitter, RuntimeEvent};
    use std::sync::Arc;

    struct NoopEvents;
    impl EventEmitter for NoopEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn unauthorized_external_paths_and_replayed_tokens_are_rejected() {
        let root = std::env::temp_dir().join(format!(
            "nexus-fs-auth-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let external = root.join("outside");
        let config_dir = root.join("config");
        std::fs::create_dir_all(&external).unwrap();
        let outside_file = external.join("secret.txt");
        std::fs::write(&outside_file, "secret").unwrap();

        let runtime =
            NexusRuntime::at(NexusPaths::from_root(&config_dir), Arc::new(NoopEvents)).unwrap();
        let auth = AuthorizedPaths::default();
        let backups_dir = runtime.backups_dir();
        std::fs::create_dir_all(&backups_dir).unwrap();

        // Freeform external path without token is denied.
        let denied = authorize_path(
            &runtime,
            &auth,
            &outside_file.display().to_string(),
            std::slice::from_ref(&backups_dir),
            None,
            SelectionKind::Backup,
        );
        assert!(denied.is_err());

        // Path inside allowed NEXUS directory is permitted.
        let inside_file = backups_dir.join("snap.zip");
        std::fs::write(&inside_file, "ok").unwrap();
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &inside_file.display().to_string(),
                std::slice::from_ref(&backups_dir),
                None,
                SelectionKind::Backup,
            )
            .is_ok()
        );

        // Parent traversal is denied even when starting under an allowed dir.
        let traversal = backups_dir.join("../outside/secret.txt");
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &traversal.display().to_string(),
                std::slice::from_ref(&backups_dir),
                None,
                SelectionKind::Backup,
            )
            .is_err()
        );

        // Symlink inside allowed dir pointing outside is denied.
        #[cfg(unix)]
        {
            let link = backups_dir.join("escape.zip");
            std::os::unix::fs::symlink(&outside_file, &link).unwrap();
            assert!(
                authorize_path(
                    &runtime,
                    &auth,
                    &link.display().to_string(),
                    std::slice::from_ref(&backups_dir),
                    None,
                    SelectionKind::Backup,
                )
                .is_err()
            );
        }

        // One-shot token succeeds once for exact path and kind, fails on wrong kind/path/replay.
        let sel = auth.issue(outside_file.clone(), SelectionKind::Save).unwrap();
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &outside_file.display().to_string(),
                std::slice::from_ref(&backups_dir),
                Some(&sel.token),
                SelectionKind::Backup,
            )
            .is_err()
        );

        let sel2 = auth.issue(outside_file.clone(), SelectionKind::Save).unwrap();
        let other_file = external.join("other.txt");
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &other_file.display().to_string(),
                std::slice::from_ref(&backups_dir),
                Some(&sel2.token),
                SelectionKind::Save,
            )
            .is_err()
        );

        let sel3 = auth.issue(outside_file.clone(), SelectionKind::Save).unwrap();
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &outside_file.display().to_string(),
                std::slice::from_ref(&backups_dir),
                Some(&sel3.token),
                SelectionKind::Save,
            )
            .is_ok()
        );
        // Replay fails.
        assert!(
            authorize_path(
                &runtime,
                &auth,
                &outside_file.display().to_string(),
                std::slice::from_ref(&backups_dir),
                Some(&sel3.token),
                SelectionKind::Save,
            )
            .is_err()
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
