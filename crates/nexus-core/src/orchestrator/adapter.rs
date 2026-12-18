use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::domain::agent::ExternalAdapterKind;
use crate::domain::project::WorkspaceAccess;
use crate::redact::redact;

use super::isolation::{OrchestratorError, WorkspaceIsolation, run_sandbox_checks};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterOptions {
    pub executable_override: Option<String>,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub synthetic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDetectionResult {
    pub adapter: ExternalAdapterKind,
    pub installed: bool,
    pub executable_path: Option<String>,
    pub version: Option<String>,
    pub auth_status: String,
    pub auth_detail: String,
    pub synthetic: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterConnectionTestResult {
    pub adapter: ExternalAdapterKind,
    pub ok: bool,
    pub latency_ms: u64,
    pub executable_path: Option<String>,
    pub auth_status: String,
    pub synthetic: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxCheckItem {
    pub id: String,
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxValidationResult {
    pub adapter: ExternalAdapterKind,
    pub passed: bool,
    pub workspace_path: String,
    pub workspace_access: WorkspaceAccess,
    pub synthetic: bool,
    pub checks: Vec<SandboxCheckItem>,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalTaskRequest {
    pub prompt: String,
    pub workspace_path: String,
    pub workspace_access: WorkspaceAccess,
    pub timeout_mins: u32,
    pub brain_context: Option<String>,
    #[serde(default)]
    pub synthetic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalTaskResult {
    pub adapter: ExternalAdapterKind,
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
    pub synthetic: bool,
}

/// Unified contract for external BYOA coding agent adapters (`codex`, `claude_code`, `antigravity`).
pub trait ExternalAgentAdapter: Send + Sync {
    fn kind(&self) -> ExternalAdapterKind;

    fn detect_installation<'a>(
        &'a self,
        opts: &'a AdapterOptions,
    ) -> BoxFuture<'a, Result<AdapterDetectionResult, OrchestratorError>>;

    fn test_connection<'a>(
        &'a self,
        opts: &'a AdapterOptions,
    ) -> BoxFuture<'a, Result<AdapterConnectionTestResult, OrchestratorError>>;

    fn run_sandbox_validation<'a>(
        &'a self,
        workspace_path: Option<&'a str>,
        access: WorkspaceAccess,
        opts: &'a AdapterOptions,
    ) -> BoxFuture<'a, Result<SandboxValidationResult, OrchestratorError>>;

    fn execute_task<'a>(
        &'a self,
        req: &'a ExternalTaskRequest,
        opts: &'a AdapterOptions,
    ) -> BoxFuture<'a, Result<ExternalTaskResult, OrchestratorError>>;
}

pub struct CodexAdapter;
pub struct ClaudeCodeAdapter;
pub struct AntigravityAdapter;

pub fn adapter_for(kind: ExternalAdapterKind) -> Box<dyn ExternalAgentAdapter + Send + Sync> {
    match kind {
        ExternalAdapterKind::Codex => Box::new(CodexAdapter),
        ExternalAdapterKind::ClaudeCode => Box::new(ClaudeCodeAdapter),
        ExternalAdapterKind::Antigravity => Box::new(AntigravityAdapter),
    }
}

/// Cross-platform executable resolver checking an explicit override first, then
/// `PATH` entries, and finally `which` (Unix) or `where` (Windows).
pub fn resolve_executable(binaries: &[&str], override_path: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = PathBuf::from(raw);
        return candidate.is_file().then_some(candidate);
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for bin in binaries {
                if let Some(found) = probe_binary_in_dir(&dir, bin) {
                    return Some(found);
                }
            }
        }
    }

    let locator = if cfg!(windows) { "where" } else { "which" };
    for bin in binaries {
        if let Ok(output) = std::process::Command::new(locator).arg(bin).output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(first_line) = stdout.lines().map(str::trim).find(|l| !l.is_empty()) {
                let candidate = PathBuf::from(first_line);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn probe_binary_in_dir(dir: &Path, bin: &str) -> Option<PathBuf> {
    let direct = dir.join(bin);
    if direct.is_file() {
        return Some(direct);
    }
    #[cfg(windows)]
    {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".into());
        for ext in pathext.split(';').filter(|e| !e.trim().is_empty()) {
            let candidate = dir.join(format!("{bin}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn user_home_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

/// Checks local CLI authentication/session marker files without reading or logging secret values.
pub fn check_auth_status(kind: ExternalAdapterKind) -> (String, String) {
    let Some(home) = user_home_dir() else {
        return ("unknown".into(), "Home directory unavailable".into());
    };

    match kind {
        ExternalAdapterKind::Codex => {
            if home.join(".codex/auth.json").is_file() {
                (
                    "authenticated".into(),
                    "Local Codex session detected (~/.codex/auth.json)".into(),
                )
            } else {
                (
                    "unauthenticated".into(),
                    "No ~/.codex/auth.json session file detected".into(),
                )
            }
        }
        ExternalAdapterKind::ClaudeCode => {
            if home.join(".claude.json").is_file() || home.join(".claude").is_dir() {
                (
                    "authenticated".into(),
                    "Local Claude Code session detected (~/.claude)".into(),
                )
            } else {
                (
                    "unauthenticated".into(),
                    "No ~/.claude session directory detected".into(),
                )
            }
        }
        ExternalAdapterKind::Antigravity => {
            let agy_dir = home.join(".gemini/antigravity");
            let cfg_dir = home.join(".config/antigravity");
            if agy_dir.is_dir() || cfg_dir.is_dir() {
                (
                    "authenticated".into(),
                    "Local Antigravity session directory detected".into(),
                )
            } else {
                (
                    "bridge_ready".into(),
                    "GUI/MCP bridge mode available when desktop session is open".into(),
                )
            }
        }
    }
}

async fn probe_version(executable: &Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(executable);
    cmd.arg("--version");
    let clean = WorkspaceIsolation::sanitized_env(std::env::vars());
    cmd.env_clear();
    cmd.envs(clean);

    let output = tokio::time::timeout(Duration::from_secs(5), cmd.output())
        .await
        .ok()?
        .ok()?;
    let raw = if output.stdout.is_empty() {
        String::from_utf8_lossy(&output.stderr).to_string()
    } else {
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(redact(line).into_owned())
}

async fn detect_common(
    kind: ExternalAdapterKind,
    opts: &AdapterOptions,
) -> Result<AdapterDetectionResult, OrchestratorError> {
    if opts.synthetic {
        let bin = kind.default_binaries()[0];
        return Ok(AdapterDetectionResult {
            adapter: kind,
            installed: true,
            executable_path: Some(format!("/synthetic/bin/{bin}")),
            version: Some(format!("{bin} 0.9.0-synthetic")),
            auth_status: "authenticated".into(),
            auth_detail: "Synthetic fixture session active (no secrets read)".into(),
            synthetic: true,
            message: format!(
                "{} synthetic fixture detected and ready",
                kind.display_name()
            ),
        });
    }

    let found = resolve_executable(kind.default_binaries(), opts.executable_override.as_deref());
    let (auth_status, auth_detail) = check_auth_status(kind);

    match found {
        Some(path) => {
            let version = probe_version(&path).await;
            let path_str = path.display().to_string();
            Ok(AdapterDetectionResult {
                adapter: kind,
                installed: true,
                executable_path: Some(path_str.clone()),
                version,
                auth_status,
                auth_detail,
                synthetic: false,
                message: format!("Detected {} at {}", kind.display_name(), path_str),
            })
        }
        None => Ok(AdapterDetectionResult {
            adapter: kind,
            installed: false,
            executable_path: None,
            version: None,
            auth_status,
            auth_detail,
            synthetic: false,
            message: format!(
                "{} executable not found on PATH. Set an executable path override or use synthetic fixture mode.",
                kind.display_name()
            ),
        }),
    }
}

async fn test_connection_common(
    kind: ExternalAdapterKind,
    opts: &AdapterOptions,
) -> Result<AdapterConnectionTestResult, OrchestratorError> {
    let start = Instant::now();
    let detection = detect_common(kind, opts).await?;
    let latency_ms = start.elapsed().as_millis() as u64;

    if opts.synthetic {
        return Ok(AdapterConnectionTestResult {
            adapter: kind,
            ok: true,
            latency_ms,
            executable_path: detection.executable_path,
            auth_status: detection.auth_status,
            synthetic: true,
            message: format!(
                "{} synthetic connection check passed ({} ms)",
                kind.display_name(),
                latency_ms
            ),
        });
    }

    let ok = detection.installed && detection.version.is_some();
    let message = if ok {
        format!(
            "{} responded ({}) · auth: {}",
            kind.display_name(),
            detection.version.as_deref().unwrap_or("ok"),
            detection.auth_status
        )
    } else if !detection.installed {
        detection.message
    } else {
        format!(
            "{} found at {} but failed `--version` health check",
            kind.display_name(),
            detection.executable_path.as_deref().unwrap_or("unknown")
        )
    };

    Ok(AdapterConnectionTestResult {
        adapter: kind,
        ok,
        latency_ms,
        executable_path: detection.executable_path,
        auth_status: detection.auth_status,
        synthetic: false,
        message: redact(&message).into_owned(),
    })
}

async fn sandbox_validation_common(
    kind: ExternalAdapterKind,
    workspace_path: Option<&str>,
    access: WorkspaceAccess,
    opts: &AdapterOptions,
) -> Result<SandboxValidationResult, OrchestratorError> {
    let trimmed = workspace_path.map(str::trim).filter(|s| !s.is_empty());
    let mut checks = run_sandbox_checks(trimmed.map(Path::new), access);

    let detection = detect_common(kind, opts).await?;
    let adapter_ready = opts.synthetic || detection.installed;
    checks.push(SandboxCheckItem {
        id: "adapter_binary".into(),
        label: format!("{} adapter readiness", kind.display_name()),
        passed: adapter_ready,
        detail: if opts.synthetic {
            format!("Synthetic {} fixture verified", kind.display_name())
        } else if let Some(path) = detection.executable_path {
            format!("Resolved binary at {path}")
        } else {
            "Executable not found; configure executable path or enable synthetic validation".into()
        },
    });

    let passed = checks.iter().all(|c| c.passed);
    let summary = if passed {
        format!(
            "{} passed all {} isolation checks ({} mode)",
            kind.display_name(),
            checks.len(),
            access.as_str()
        )
    } else {
        let failed = checks.iter().filter(|c| !c.passed).count();
        format!(
            "{} failed {failed} of {} isolation checks",
            kind.display_name(),
            checks.len()
        )
    };

    Ok(SandboxValidationResult {
        adapter: kind,
        passed,
        workspace_path: trimmed.unwrap_or("(synthetic-temp-workspace)").to_string(),
        workspace_access: access,
        synthetic: opts.synthetic,
        checks,
        summary,
    })
}

type Supervisor = std::sync::Arc<crate::governance::limits::EmergencyStopController>;
tokio::task_local! {pub(super) static SUPERVISOR: Option<Supervisor>;}
struct ChildRegistration(Supervisor, u32);
impl Drop for ChildRegistration {
    fn drop(&mut self) {
        self.0.unregister_pid(self.1);
    }
}

async fn execute_task_common(
    kind: ExternalAdapterKind,
    req: &ExternalTaskRequest,
    opts: &AdapterOptions,
) -> Result<ExternalTaskResult, OrchestratorError> {
    let start = Instant::now();
    let isolation = WorkspaceIsolation::new(&req.workspace_path, req.workspace_access)?;

    if opts.synthetic || req.synthetic {
        let findings_json = match kind {
            ExternalAdapterKind::Codex => serde_json::json!({
                "findings": [
                    {
                        "severity": "High",
                        "finding": "JWT signature algorithm not pinned (allows alg=none fallback)",
                        "file": "src/auth/jwt.rs",
                        "recommendation": "Enforce explicit HS256/EdDSA validation and reject untrusted algorithm headers."
                    },
                    {
                        "severity": "Medium",
                        "finding": "Missing rate limiting on password reset endpoint",
                        "file": "src/routes/auth.rs",
                        "recommendation": "Apply per-IP and per-account sliding window rate limits."
                    }
                ]
            }),
            ExternalAdapterKind::ClaudeCode => serde_json::json!({
                "findings": [
                    {
                        "severity": "Critical",
                        "finding": "JWT signature algorithm not pinned (allows alg=none fallback)",
                        "file": "src/auth/jwt.rs",
                        "recommendation": "Pin decoding algorithm allowlist and verify issuer/audience claims."
                    },
                    {
                        "severity": "High",
                        "finding": "Unsanitized SQL LIKE wildcard interpolation in search query",
                        "file": "src/storage/search.rs",
                        "recommendation": "Use parameterized bindings and escape LIKE metacharacters."
                    }
                ]
            }),
            ExternalAdapterKind::Antigravity => serde_json::json!({
                "findings": [
                    {
                        "severity": "Medium",
                        "finding": "CORS policy allows wildcard credentials on staging origin",
                        "file": "config/cors.json",
                        "recommendation": "Restrict Allow-Origin to explicit production/staging domains."
                    },
                    {
                        "severity": "Low",
                        "finding": "Verbose stack trace exposed in 500 JSON error envelope",
                        "file": "src/api/error_handler.rs",
                        "recommendation": "Return opaque request IDs and log redacted errors internally."
                    }
                ]
            }),
        };
        let stdout = format!(
            "[synthetic:{}] Scoped audit in {} ({})\n{}",
            kind.as_str(),
            isolation.root_path().display(),
            isolation.access().as_str(),
            serde_json::to_string_pretty(&findings_json).unwrap_or_default()
        );
        return Ok(ExternalTaskResult {
            adapter: kind,
            ok: true,
            exit_code: Some(0),
            stdout,
            stderr: String::new(),
            duration_ms: start.elapsed().as_millis() as u64,
            synthetic: true,
        });
    }

    let executable =
        resolve_executable(kind.default_binaries(), opts.executable_override.as_deref())
            .ok_or_else(|| {
                OrchestratorError::AdapterExecution(format!(
                    "{} executable was not found",
                    kind.display_name()
                ))
            })?;

    let mut prompt_text = req.prompt.clone();
    if let Some(ctx) = req
        .brain_context
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        prompt_text = format!("{ctx}\n\nTask:\n{}", req.prompt);
    }

    let mut cmd = tokio::process::Command::new(&executable);
    if isolation.access() == WorkspaceAccess::Worktree {
        if !isolation.root_path().join(".git").is_file() || kind == ExternalAdapterKind::Antigravity
        {
            return Err(OrchestratorError::AdapterExecution(
                "Adapter requires a supported isolated worktree".into(),
            ));
        }
        prompt_text.push_str("\nEdit only this directory. Never delete files, commit or push. Return changes for review.");
    }
    isolation.apply_to_command(&mut cmd);
    if isolation.access() == WorkspaceAccess::Worktree {
        cmd.env("GIT_ALLOW_PROTOCOL", "");
    }
    for arg in &opts.extra_args {
        cmd.arg(arg);
    }
    match kind {
        ExternalAdapterKind::Codex => {
            cmd.arg("exec");
            if isolation.access() == WorkspaceAccess::ReadOnly {
                cmd.args(["--sandbox", "read-only"]);
            } else if isolation.access() == WorkspaceAccess::Worktree {
                cmd.args(["--sandbox", "workspace-write"]);
            }
            cmd.arg(&prompt_text);
        }
        ExternalAdapterKind::ClaudeCode => {
            cmd.args(["-p", &prompt_text]);
            if isolation.access() == WorkspaceAccess::ReadOnly {
                cmd.args(["--permission-mode", "plan"]);
            } else if isolation.access() == WorkspaceAccess::Worktree {
                cmd.args([
                    "--permission-mode",
                    "acceptEdits",
                    "--tools",
                    "Read,Edit,Write,Glob,Grep",
                ]);
            }
        }
        ExternalAdapterKind::Antigravity => {
            cmd.args([
                "run",
                "--workspace",
                &isolation.root_path().display().to_string(),
                &prompt_text,
            ]);
        }
    }

    let timeout_secs = u64::from(req.timeout_mins.max(1)) * 60;
    let child = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .spawn()?;
    let _registration = child.id().and_then(|pid| {
        let controller = SUPERVISOR.try_with(Clone::clone).ok().flatten()?;
        controller.register_pid(pid);
        Some(ChildRegistration(controller, pid))
    });
    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait_with_output())
        .await
        .map_err(|_| {
            OrchestratorError::AdapterExecution(format!(
                "{} timed out after {}m",
                kind.display_name(),
                req.timeout_mins.max(1)
            ))
        })??;

    let stdout = redact(&String::from_utf8_lossy(&output.stdout)).into_owned();
    let stderr = redact(&String::from_utf8_lossy(&output.stderr)).into_owned();
    Ok(ExternalTaskResult {
        adapter: kind,
        ok: output.status.success(),
        exit_code: output.status.code(),
        stdout,
        stderr,
        duration_ms: start.elapsed().as_millis() as u64,
        synthetic: false,
    })
}

macro_rules! impl_adapter {
    ($ty:ty, $kind:expr) => {
        impl ExternalAgentAdapter for $ty {
            fn kind(&self) -> ExternalAdapterKind {
                $kind
            }

            fn detect_installation<'a>(
                &'a self,
                opts: &'a AdapterOptions,
            ) -> BoxFuture<'a, Result<AdapterDetectionResult, OrchestratorError>> {
                Box::pin(detect_common($kind, opts))
            }

            fn test_connection<'a>(
                &'a self,
                opts: &'a AdapterOptions,
            ) -> BoxFuture<'a, Result<AdapterConnectionTestResult, OrchestratorError>> {
                Box::pin(test_connection_common($kind, opts))
            }

            fn run_sandbox_validation<'a>(
                &'a self,
                workspace_path: Option<&'a str>,
                access: WorkspaceAccess,
                opts: &'a AdapterOptions,
            ) -> BoxFuture<'a, Result<SandboxValidationResult, OrchestratorError>> {
                Box::pin(sandbox_validation_common(
                    $kind,
                    workspace_path,
                    access,
                    opts,
                ))
            }

            fn execute_task<'a>(
                &'a self,
                req: &'a ExternalTaskRequest,
                opts: &'a AdapterOptions,
            ) -> BoxFuture<'a, Result<ExternalTaskResult, OrchestratorError>> {
                Box::pin(execute_task_common($kind, req, opts))
            }
        }
    };
}

impl_adapter!(CodexAdapter, ExternalAdapterKind::Codex);
impl_adapter!(ClaudeCodeAdapter, ExternalAdapterKind::ClaudeCode);
impl_adapter!(AntigravityAdapter, ExternalAdapterKind::Antigravity);

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn missing_executable_override_returns_none() {
        let missing = resolve_executable(&["codex"], Some("/definitely/missing/nexus-codex-cli"));
        assert!(missing.is_none());
    }

    #[tokio::test]
    async fn detection_fallback_reports_not_installed_for_missing_override() {
        let adapter = adapter_for(ExternalAdapterKind::Codex);
        let res = adapter
            .detect_installation(&AdapterOptions {
                executable_override: Some("/definitely/missing/codex-bin".into()),
                extra_args: vec![],
                synthetic: false,
            })
            .await
            .unwrap();
        assert!(!res.installed);
        assert!(res.executable_path.is_none());
        assert!(!res.synthetic);
    }

    #[tokio::test]
    async fn synthetic_adapters_support_detect_test_validate_and_execute() {
        let dir = TempDir::new().unwrap();
        let opts = AdapterOptions {
            synthetic: true,
            ..Default::default()
        };

        for kind in [
            ExternalAdapterKind::Codex,
            ExternalAdapterKind::ClaudeCode,
            ExternalAdapterKind::Antigravity,
        ] {
            let adapter = adapter_for(kind);
            let detected = adapter.detect_installation(&opts).await.unwrap();
            assert!(detected.installed && detected.synthetic);

            let tested = adapter.test_connection(&opts).await.unwrap();
            assert!(tested.ok && tested.synthetic);

            let validated = adapter
                .run_sandbox_validation(
                    Some(dir.path().to_str().unwrap()),
                    WorkspaceAccess::ReadOnly,
                    &opts,
                )
                .await
                .unwrap();
            assert!(validated.passed, "{validated:?}");
            assert_eq!(validated.checks.len(), 5);

            let executed = adapter
                .execute_task(
                    &ExternalTaskRequest {
                        prompt: "Audit auth".into(),
                        workspace_path: dir.path().display().to_string(),
                        workspace_access: WorkspaceAccess::ReadOnly,
                        timeout_mins: 30,
                        brain_context: None,
                        synthetic: true,
                    },
                    &opts,
                )
                .await
                .unwrap();
            assert!(executed.ok && executed.synthetic);
        }
    }
}
