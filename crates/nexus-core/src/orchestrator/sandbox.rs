use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::config::{
    ContainerEngine, DEFAULT_GRACEFUL_SHUTDOWN_SECS, DEFAULT_MAX_LOG_BYTES_PER_RUN,
    SandboxConfig, SandboxNetworkMode,
};
use crate::domain::project::WorkspaceAccess;
use crate::redact::{REDACTED, StreamingRedactor, redact, sanitize_stream_line};

use super::adapter::resolve_executable;
use super::isolation::{OrchestratorError, WorkspaceIsolation};
use super::process::{ManagedProcess, ProcessRegistry};

const ENGINE_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerEngineStatus {
    pub engine: ContainerEngine,
    pub available: bool,
    pub daemon_responsive: bool,
    pub version: Option<String>,
    pub binary_path: Option<String>,
    pub message: String,
    pub remediation_hint: Option<String>,
}

/// Checks container engine binary availability, daemon responsiveness (`info`), and version.
pub async fn detect_container_engine(engine: ContainerEngine) -> ContainerEngineStatus {
    let bin_name = engine.binary_name();
    let Some(binary_path) = resolve_executable(&[bin_name], None) else {
        return ContainerEngineStatus {
            engine,
            available: false,
            daemon_responsive: false,
            version: None,
            binary_path: None,
            message: format!("`{bin_name}` CLI binary was not found in PATH."),
            remediation_hint: Some(match engine {
                ContainerEngine::Docker => {
                    "Install Docker Desktop or Docker Engine and ensure `docker` is in PATH.".into()
                }
                ContainerEngine::Podman => "Install Podman and ensure `podman` is in PATH.".into(),
            }),
        };
    };

    let binary_str = binary_path.display().to_string();
    let mut cmd = Command::new(&binary_path);
    cmd.args(["info", "--format", "{{.ServerVersion}}"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    match tokio::time::timeout(ENGINE_PROBE_TIMEOUT, cmd.output()).await {
        Ok(Ok(output)) if output.status.success() => {
            let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let version = (!ver.is_empty()).then_some(ver);
            let message = format!(
                "{bin_name} daemon responsive (server v{}).",
                version.as_deref().unwrap_or("unknown")
            );
            ContainerEngineStatus {
                engine,
                available: true,
                daemon_responsive: true,
                version,
                binary_path: Some(binary_str),
                message,
                remediation_hint: None,
            }
        }
        Ok(Ok(output)) => {
            let stderr = sanitize_stream_line(&String::from_utf8_lossy(&output.stderr));
            let detail = if stderr.is_empty() {
                format!("exit code {}", output.status.code().unwrap_or(-1))
            } else {
                stderr
            };
            ContainerEngineStatus {
                engine,
                available: true,
                daemon_responsive: false,
                version: None,
                binary_path: Some(binary_str),
                message: format!("{bin_name} CLI found, but daemon is not responsive: {detail}"),
                remediation_hint: Some(match engine {
                    ContainerEngine::Docker => {
                        "Start Docker Desktop or the `dockerd` service and retry.".into()
                    }
                    ContainerEngine::Podman => {
                        "Start the Podman machine (`podman machine start`) or socket and retry."
                            .into()
                    }
                }),
            }
        }
        Ok(Err(err)) => ContainerEngineStatus {
            engine,
            available: true,
            daemon_responsive: false,
            version: None,
            binary_path: Some(binary_str),
            message: format!("Failed to probe {bin_name} daemon: {}", redact(&err.to_string())),
            remediation_hint: Some(format!("Verify `{bin_name} info` runs cleanly in a terminal.")),
        },
        Err(_) => ContainerEngineStatus {
            engine,
            available: true,
            daemon_responsive: false,
            version: None,
            binary_path: Some(binary_str),
            message: format!("Timed out waiting for `{bin_name} info` daemon response."),
            remediation_hint: Some(format!("Restart the {bin_name} daemon and retry.")),
        },
    }
}

pub type ContainerCleanupHook = Arc<dyn Fn(ContainerEngine, &str) -> bool + Send + Sync>;

#[derive(Debug, Clone)]
struct TrackedContainer {
    container_name: String,
    engine: ContainerEngine,
    task_id: String,
    dry_run: bool,
}

/// Thread-safe registry of active sandbox containers for Emergency Stop and per-task cancellation.
#[derive(Default)]
pub struct ContainerRegistry {
    containers: Mutex<HashMap<String, TrackedContainer>>,
    cleanup_hook: Mutex<Option<ContainerCleanupHook>>,
}

impl ContainerRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_cleanup_hook(hook: ContainerCleanupHook) -> Self {
        Self {
            containers: Mutex::new(HashMap::new()),
            cleanup_hook: Mutex::new(Some(hook)),
        }
    }

    pub fn set_cleanup_hook(&self, hook: Option<ContainerCleanupHook>) {
        *self.cleanup_hook.lock().unwrap_or_else(|e| e.into_inner()) = hook;
    }

    pub fn register(
        &self,
        run_id: impl Into<String>,
        task_id: impl Into<String>,
        engine: ContainerEngine,
        container_name: impl Into<String>,
        dry_run: bool,
    ) {
        self.containers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                run_id.into(),
                TrackedContainer {
                    container_name: container_name.into(),
                    engine,
                    task_id: task_id.into(),
                    dry_run,
                },
            );
    }

    pub fn unregister(&self, run_id: &str) {
        self.containers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
    }

    pub fn active_count(&self) -> usize {
        self.containers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    fn force_remove(&self, entry: &TrackedContainer) -> bool {
        if let Some(ref hook) = *self.cleanup_hook.lock().unwrap_or_else(|e| e.into_inner()) {
            return hook(entry.engine, &entry.container_name);
        }
        if entry.dry_run {
            return true;
        }
        force_remove_container_sync(entry.engine, &entry.container_name)
    }

    pub fn stop_run(&self, run_id: &str) -> bool {
        let entry = self
            .containers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
        match entry {
            Some(c) => self.force_remove(&c),
            None => false,
        }
    }

    pub fn stop_containers_for_task(&self, task_id: &str) -> usize {
        let prefix = format!("{task_id}-run-");
        let matching: Vec<TrackedContainer> = {
            let mut guard = self.containers.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<String> = guard
                .iter()
                .filter(|(k, v)| v.task_id == task_id || *k == task_id || k.starts_with(&prefix))
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        matching.iter().filter(|c| self.force_remove(c)).count()
    }

    pub fn stop_all(&self) -> usize {
        let drained: Vec<TrackedContainer> = {
            let mut guard = self.containers.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().map(|(_, v)| v).collect()
        };
        drained.iter().filter(|c| self.force_remove(c)).count()
    }
}

fn force_remove_container_sync(engine: ContainerEngine, container_name: &str) -> bool {
    let Some(bin) = resolve_executable(&[engine.binary_name()], None) else {
        return false;
    };
    match std::process::Command::new(bin)
        .args(["rm", "-f", container_name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(st) => st.success(),
        Err(err) => {
            tracing::warn!(
                engine = engine.as_str(),
                container = %container_name,
                error = %redact(&err.to_string()),
                "failed to force remove sandbox container"
            );
            false
        }
    }
}

#[derive(Debug, Clone)]
pub struct SandboxRunSpec {
    pub run_id: String,
    pub task_id: String,
    pub workspace_path: PathBuf,
    pub workspace_access: WorkspaceAccess,
    pub allowed_root: Option<PathBuf>,
    pub command: Vec<String>,
    pub image_override: Option<String>,
    pub network_mode_override: Option<SandboxNetworkMode>,
    pub env: BTreeMap<String, String>,
    pub timeout_secs: u64,
    pub graceful_shutdown_secs: u64,
    pub max_log_bytes: usize,
    pub dry_run: bool,
}

impl Default for SandboxRunSpec {
    fn default() -> Self {
        Self {
            run_id: "run-0".into(),
            task_id: "task-0".into(),
            workspace_path: PathBuf::new(),
            workspace_access: WorkspaceAccess::ReadOnly,
            allowed_root: None,
            command: Vec::new(),
            image_override: None,
            network_mode_override: None,
            env: BTreeMap::new(),
            timeout_secs: 300,
            graceful_shutdown_secs: DEFAULT_GRACEFUL_SHUTDOWN_SECS,
            max_log_bytes: DEFAULT_MAX_LOG_BYTES_PER_RUN,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxRunResult {
    pub container_name: String,
    pub engine: ContainerEngine,
    pub args: Vec<String>,
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub cancelled: bool,
    pub dry_run: bool,
}

/// Hardened Docker / Podman container runner backed by [`ManagedProcess`] and [`ContainerRegistry`].
pub struct ContainerSandboxRunner {
    config: SandboxConfig,
    process_registry: Option<Arc<ProcessRegistry>>,
    container_registry: Option<Arc<ContainerRegistry>>,
}

impl ContainerSandboxRunner {
    pub fn new(config: SandboxConfig) -> Self {
        Self {
            config,
            process_registry: None,
            container_registry: None,
        }
    }

    pub fn with_registries(
        config: SandboxConfig,
        process_registry: Option<Arc<ProcessRegistry>>,
        container_registry: Option<Arc<ContainerRegistry>>,
    ) -> Self {
        Self {
            config,
            process_registry,
            container_registry,
        }
    }

    /// Validates workspace scoping & builds hardened `docker/podman run` arguments.
    pub fn build_run_args(
        config: &SandboxConfig,
        spec: &SandboxRunSpec,
    ) -> Result<(String, Vec<String>), OrchestratorError> {
        if spec.command.is_empty() {
            return Err(OrchestratorError::AdapterExecution(
                "sandbox command cannot be empty".into(),
            ));
        }

        let mount_mode = match spec.workspace_access {
            WorkspaceAccess::ReadOnly => "ro",
            WorkspaceAccess::Worktree => "rw",
            WorkspaceAccess::Direct => {
                return Err(OrchestratorError::AdapterExecution(
                    "container sandbox forbids direct workspace access; use read_only or worktree"
                        .into(),
                ));
            }
        };

        let canonical_ws = validate_sandbox_workspace(
            &spec.workspace_path,
            spec.workspace_access,
            spec.allowed_root.as_deref(),
        )?;

        let container_name = safe_container_name(&spec.run_id);
        if spec
            .network_mode_override
            .is_some_and(|n| n != config.network_mode)
            || spec
                .image_override
                .as_ref()
                .is_some_and(|i| i != &config.default_image)
        {
            return Err(OrchestratorError::AdapterExecution(
                "Sandbox image and network are pinned by worker policy".into(),
            ));
        }
        let network_mode = config.network_mode;
        let mem_mb = config.memory_limit_mb.max(128);
        let cpus = config.cpu_limit.max(0.25);
        let cpus_str = format_cpu_limit(cpus);
        let image = config.default_image.trim();
        if image.is_empty() || image.starts_with('-') {
            return Err(OrchestratorError::AdapterExecution(
                "Invalid worker image".into(),
            ));
        }
        let mut args = vec![
            "run".into(),
            "--rm".into(),
            "--name".into(),
            container_name.clone(),
            "--label".into(),
            format!("nexus.run_id={}", spec.run_id),
            "--cap-drop=ALL".into(),
            "--security-opt=no-new-privileges".into(),
            format!("--network={}", network_mode.as_str()),
            format!("--memory={mem_mb}m"),
            format!("--cpus={cpus_str}"),
        ];

        if config.read_only_rootfs {
            args.push("--read-only".into());
            args.push("--tmpfs".into());
            args.push("/tmp:rw,noexec,nosuid,size=256m".into());
        }

        args.push("-v".into());
        args.push(format!("{}:/workspace:{mount_mode}", canonical_ws.display()));
        args.push("-w".into());
        args.push("/workspace".into());

        for (k, v) in sanitize_container_env(&spec.env) {
            args.push("-e".into());
            args.push(format!("{k}={v}"));
        }

        args.push(image.to_string());
        args.extend(spec.command.iter().cloned());

        Ok((container_name, args))
    }

    /// Executes `spec` inside a hardened container (or returns constructed args in `dry_run` mode).
    pub async fn run_in_sandbox(
        &self,
        spec: &SandboxRunSpec,
        cancel_token: Option<CancellationToken>,
    ) -> Result<SandboxRunResult, OrchestratorError> {
        let (container_name, args) = Self::build_run_args(&self.config, spec)?;

        if spec.dry_run {
            return Ok(SandboxRunResult {
                container_name,
                engine: self.config.engine,
                args,
                ok: true,
                exit_code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
                timed_out: false,
                cancelled: false,
                dry_run: true,
            });
        }

        let bin_name = self.config.engine.binary_name();
        let binary_path = resolve_executable(&[bin_name], None).ok_or_else(|| {
            OrchestratorError::AdapterExecution(format!(
                "container engine `{bin_name}` is not installed or not in PATH"
            ))
        })?;

        if let Some(ref reg) = self.container_registry {
            reg.register(
                spec.run_id.clone(),
                spec.task_id.clone(),
                self.config.engine,
                container_name.clone(),
                false,
            );
        }

        let mut cmd = Command::new(&binary_path);
        // Strip NEXUS/API secrets from the host CLI invocation env while keeping PATH/HOME/DOCKER_HOST.
        let clean_host_env = WorkspaceIsolation::sanitized_env(std::env::vars());
        cmd.env_clear();
        cmd.envs(clean_host_env);
        cmd.args(&args);

        let mut proc = match ManagedProcess::spawn(
            cmd,
            spec.run_id.clone(),
            Duration::from_secs(spec.graceful_shutdown_secs.max(1)),
            self.process_registry.clone(),
        ) {
            Ok(p) => p,
            Err(err) => {
                if let Some(ref reg) = self.container_registry {
                    reg.unregister(&spec.run_id);
                }
                return Err(OrchestratorError::Io(err));
            }
        };

        let max_bytes = spec.max_log_bytes.max(1024);
        let stdout_pipe = proc.take_stdout();
        let stderr_pipe = proc.take_stderr();

        let stdout_task = tokio::spawn(read_bounded_stream(stdout_pipe, max_bytes));
        let stderr_task = tokio::spawn(read_bounded_stream(stderr_pipe, max_bytes));

        let timeout_dur = Duration::from_secs(spec.timeout_secs.max(1));
        let mut timed_out = false;
        let mut cancelled = false;
        let mut exit_code = None;

        {
            let wait_fut = proc.wait();
            tokio::pin!(wait_fut);

            tokio::select! {
                res = &mut wait_fut => {
                    if let Ok(status) = res {
                        exit_code = status.code();
                    }
                }
                _ = tokio::time::sleep(timeout_dur) => {
                    timed_out = true;
                }
                _ = async {
                    if let Some(ref tok) = cancel_token {
                        tok.cancelled().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    cancelled = true;
                }
            }
        }

        if timed_out || cancelled {
            let _ = proc.terminate_and_wait().await;
            let _ = force_remove_container_sync(self.config.engine, &container_name);
        }

        if let Some(ref reg) = self.container_registry {
            reg.unregister(&spec.run_id);
        }

        let stdout = stdout_task.await.unwrap_or_default();
        let stderr = stderr_task.await.unwrap_or_default();
        let ok = !timed_out && !cancelled && exit_code == Some(0);

        Ok(SandboxRunResult {
            container_name,
            engine: self.config.engine,
            args,
            ok,
            exit_code,
            stdout,
            stderr,
            timed_out,
            cancelled,
            dry_run: false,
        })
    }
}

async fn read_bounded_stream<R>(pipe: Option<R>, max_bytes: usize) -> String
where
    R: tokio::io::AsyncRead + Unpin,
{
    let Some(mut reader) = pipe else {
        return String::new();
    };
    let mut redactor = StreamingRedactor::new();
    let mut out = String::new();
    let mut buf = [0u8; 4096];

    let mut append_segment = |segment: &str| -> bool {
        for raw_line in segment.split('\n') {
            let clean = raw_line.trim_end_matches('\r');
            if clean.is_empty() {
                continue;
            }
            if out.len() + clean.len() + 1 > max_bytes {
                return false;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(clean);
        }
        true
    };

    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                let chunk = String::from_utf8_lossy(&buf[..n]);
                let ready = redactor.push_chunk(&chunk);
                if !ready.is_empty() && !append_segment(&ready) {
                    return out;
                }
            }
            Err(_) => break,
        }
    }
    let tail = redactor.finish();
    if !tail.is_empty() {
        let _ = append_segment(&tail);
    }
    out
}

fn validate_sandbox_workspace(
    raw: &Path,
    access: WorkspaceAccess,
    allowed_root: Option<&Path>,
) -> Result<PathBuf, OrchestratorError> {
    if raw.as_os_str().is_empty() {
        return Err(OrchestratorError::InvalidWorkspace(raw.to_path_buf()));
    }
    if raw
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(OrchestratorError::PathTraversalDenied {
            path: raw.display().to_string(),
            root: allowed_root
                .map(Path::to_path_buf)
                .unwrap_or_else(|| raw.to_path_buf()),
        });
    }

    let root = allowed_root.ok_or_else(|| OrchestratorError::InvalidWorkspace(raw.into()))?;
    if !root.is_dir() || root.canonicalize()? != root {
        return Err(OrchestratorError::InvalidWorkspace(root.into()));
    }
    let resolved = WorkspaceIsolation::new(root, access)?.resolve_path(raw)?;
    if !resolved.is_dir() || !resolved.starts_with(root) {
        return Err(OrchestratorError::InvalidWorkspace(resolved));
    }
    Ok(resolved)
}
fn safe_container_name(run_id: &str) -> String {
    let mut out = String::from("nexus-run-");
    for ch in run_id.chars() {
        if out.len() >= 63 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    if out.len() == "nexus-run-".len() {
        out.push('0');
    }
    out
}

fn format_cpu_limit(cpus: f32) -> String {
    let rounded = (cpus * 100.0).round() / 100.0;
    if (rounded.fract()).abs() < 0.001 {
        format!("{}", rounded as u32)
    } else {
        format!("{rounded:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn sanitize_container_env(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = WorkspaceIsolation::sanitized_env(
        env.iter().map(|(k, v)| (k.clone(), v.clone())),
    );
    out.retain(|_, v| !redact(v).contains(REDACTED));
    out.insert("TERM".into(), "dumb".into());
    out.insert("NO_COLOR".into(), "1".into());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::TempDir;

    #[test]
    fn builds_hardened_docker_args_for_read_only_and_worktree_mounts() {
        let dir = TempDir::new().unwrap();
        let cfg = SandboxConfig::default();

        let ro_spec = SandboxRunSpec {
            run_id: "goal-1-run-1".into(),
            task_id: "goal-1".into(),
            workspace_path: dir.path().canonicalize().unwrap(),
            allowed_root: Some(dir.path().canonicalize().unwrap()),
            workspace_access: WorkspaceAccess::ReadOnly,
            command: vec!["codex".into(), "--help".into()],
            env: BTreeMap::from([
                ("OPENAI_API_KEY".into(), "sk-secret-value-123456".into()),
                ("NEXUS_BRIDGE_TOKEN".into(), "nxb_secret".into()),
                ("CUSTOM_TOKEN_VAR".into(), "nxr_secret_token_999".into()),
                ("SAFE_FLAG".into(), "1".into()),
            ]),
            dry_run: true,
            ..Default::default()
        };

        assert!(
            ContainerSandboxRunner::build_run_args(
                &cfg,
                &SandboxRunSpec {
                    allowed_root: None,
                    ..ro_spec.clone()
                }
            )
            .is_err()
        );
        let (name, args) = ContainerSandboxRunner::build_run_args(&cfg, &ro_spec).unwrap();
        assert_eq!(name, "nexus-run-goal-1-run-1");
        assert!(args.contains(&"--rm".to_string()));
        assert!(args.contains(&"--cap-drop=ALL".to_string()));
        assert!(args.contains(&"--security-opt=no-new-privileges".to_string()));
        assert!(args.contains(&"--network=none".to_string()));
        assert!(args.contains(&"--memory=2048m".to_string()));
        assert!(args.contains(&"--cpus=2".to_string()));
        assert!(args.contains(&"--read-only".to_string()));
        assert!(args.contains(&"nexus.run_id=goal-1-run-1".to_string()));

        let canonical = dir.path().canonicalize().unwrap();
        let expected_ro = format!("{}:/workspace:ro", canonical.display());
        assert!(args.contains(&expected_ro), "args={args:?}");

        let joined = args.join(" ");
        assert!(!joined.contains("OPENAI_API_KEY"));
        assert!(!joined.contains("sk-secret-value"));
        assert!(!joined.contains("NEXUS_BRIDGE_TOKEN"));
        assert!(!joined.contains("nxr_secret_token"));
        assert!(joined.contains("SAFE_FLAG=1"));

        let wt_spec = SandboxRunSpec {
            workspace_access: WorkspaceAccess::Worktree,
            network_mode_override: Some(SandboxNetworkMode::Bridge),
            image_override: Some("node:22-slim".into()),
            ..ro_spec
        };
        assert!(ContainerSandboxRunner::build_run_args(&cfg, &wt_spec).is_err());
        let cfg = SandboxConfig {
            network_mode: SandboxNetworkMode::Bridge,
            default_image: "node:22-slim".into(),
            ..cfg
        };
        let (_name, wt_args) = ContainerSandboxRunner::build_run_args(&cfg, &wt_spec).unwrap();
        let expected_rw = format!("{}:/workspace:rw", canonical.display());
        assert!(wt_args.contains(&expected_rw), "wt_args={wt_args:?}");
        assert!(wt_args.contains(&"--network=bridge".to_string()));
        assert!(wt_args.contains(&"node:22-slim".to_string()));
    }

    #[test]
    fn denies_path_traversal_and_direct_workspace_access() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("repo");
        std::fs::create_dir_all(&sub).unwrap();
        let cfg = SandboxConfig::default();

        let traversal = SandboxRunSpec {
            workspace_path: sub.join("../escape"),
            allowed_root: Some(sub.clone()),
            command: vec!["echo".into(), "hi".into()],
            ..Default::default()
        };
        let err = ContainerSandboxRunner::build_run_args(&cfg, &traversal).unwrap_err();
        assert!(
            matches!(err, OrchestratorError::PathTraversalDenied { .. }),
            "unexpected error: {err:?}"
        );

        let direct = SandboxRunSpec {
            workspace_path: sub,
            workspace_access: WorkspaceAccess::Direct,
            command: vec!["echo".into(), "hi".into()],
            ..Default::default()
        };
        let err_direct = ContainerSandboxRunner::build_run_args(&cfg, &direct).unwrap_err();
        assert!(
            matches!(err_direct, OrchestratorError::AdapterExecution(_)),
            "unexpected error: {err_direct:?}"
        );
    }

    #[tokio::test]
    async fn emergency_stop_and_task_cancel_invoke_container_cleanup_hook() {
        let dir = TempDir::new().unwrap();
        let removed = Arc::new(Mutex::new(Vec::<(ContainerEngine, String)>::new()));
        let removed_ref = Arc::clone(&removed);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);

        let reg = Arc::new(ContainerRegistry::with_cleanup_hook(Arc::new(
            move |engine, name| {
                calls_ref.fetch_add(1, Ordering::Relaxed);
                removed_ref.lock().unwrap().push((engine, name.to_string()));
                true
            },
        )));

        reg.register(
            "task-42-run-1",
            "task-42",
            ContainerEngine::Docker,
            "nexus-run-task-42-run-1",
            false,
        );
        reg.register(
            "task-99-run-1",
            "task-99",
            ContainerEngine::Podman,
            "nexus-run-task-99-run-1",
            false,
        );
        assert_eq!(reg.active_count(), 2);

        let stopped_task = reg.stop_containers_for_task("task-42");
        assert_eq!(stopped_task, 1);
        assert_eq!(reg.active_count(), 1);

        let stopped_all = reg.stop_all();
        assert_eq!(stopped_all, 1);
        assert_eq!(reg.active_count(), 0);
        assert_eq!(calls.load(Ordering::Relaxed), 2);

        let runner = ContainerSandboxRunner::new(SandboxConfig::default());
        let dry = runner
            .run_in_sandbox(
                &SandboxRunSpec {
                    run_id: "dry-run-1".into(),
                    task_id: "task-dry".into(),
                    workspace_path: dir.path().canonicalize().unwrap(),
                    allowed_root: Some(dir.path().canonicalize().unwrap()),
                    workspace_access: WorkspaceAccess::ReadOnly,
                    command: vec!["true".into()],
                    dry_run: true,
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        assert!(dry.dry_run);
        assert!(dry.ok);
    }
}
