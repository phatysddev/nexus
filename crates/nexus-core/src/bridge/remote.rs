use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::io::Read;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_core::Stream;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as HyperAutoBuilder;
use hyper_util::service::TowerToHyperService;
use rand::Rng;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;
use tower_http::timeout::TimeoutLayer;

use crate::NexusError;
pub use crate::config::locality::is_loopback_bind_host;
use crate::config::{PrivacyConfig, RemoteRuntimeConfig, SandboxConfig};
use crate::db::Database;
use crate::domain::approval::{ApprovalRecord, NewApproval, RiskLevel};
use crate::domain::project::WorkspaceAccess;
use crate::governance::approvals::{
    build_approval_payload, classify_tool_approval, create_approval_in_generation,
    queue_mcp_approval_in_generation,
};
use crate::governance::limits::EmergencyStopController;
use crate::orchestrator::sandbox::{
    ContainerRegistry, ContainerSandboxRunner, SandboxRunSpec, detect_container_engine,
};
use crate::redact::{redact, sanitize_stream_line};
use crate::services::NexusRuntime;
use crate::storage::safe_fs;
use crate::storage::sqlite::now_unix;

/// Default filename inside the NEXUS config directory used to persist an auto-generated
/// remote worker bearer token with strict `0600` permissions on Unix.
pub const REMOTE_TOKEN_FILE: &str = "remote-token";
const MIN_REMOTE_TOKEN_LEN: usize = 16;
const REMOTE_CONTROL_BODY_LIMIT: usize = 64 * 1024;
const REMOTE_RUN_BODY_LIMIT: usize = 512 * 1024;
const REMOTE_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const SSE_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const SSE_MAX_LIFETIME: Duration = Duration::from_secs(3600);
const DEFAULT_MAX_RUN_EVENTS: usize = 256;
const DEFAULT_MAX_RUN_EVENT_BYTES: usize = 256 * 1024;
const DEFAULT_MAX_RETAINED_FINISHED_RUNS: usize = 64;

/// Generates a random remote worker bearer token (`nxr_<48 hex chars>`).
pub fn generate_remote_token() -> String {
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(4 + bytes.len() * 2);
    out.push_str("nxr_");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Validates that a remote worker bearer token is non-empty, contains no whitespace,
/// and meets the minimum length requirement.
pub fn validate_remote_worker_token(token: &str) -> Result<String, NexusError> {
    let trimmed = token.trim();
    if trimmed.len() < MIN_REMOTE_TOKEN_LEN || trimmed.chars().any(char::is_whitespace) {
        return Err(NexusError::Message(format!(
            "Remote worker bearer token must be at least {MIN_REMOTE_TOKEN_LEN} non-whitespace characters."
        )));
    }
    Ok(trimmed.to_string())
}

/// Computes a non-reversible redacted fingerprint (`sha256:<12 hex chars>`) for logs/status output.
pub fn remote_token_fingerprint(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    let mut hex = String::with_capacity(12);
    for b in &digest[..6] {
        use std::fmt::Write;
        let _ = write!(hex, "{b:02x}");
    }
    format!("sha256:{hex}")
}

/// Atomically writes a remote worker token to `<config_dir>/remote-token` with `0600` permissions on Unix.
pub fn write_remote_token_file(config_dir: &FsPath, token: &str) -> Result<PathBuf, NexusError> {
    let valid = validate_remote_worker_token(token)?;
    let path = config_dir.join(REMOTE_TOKEN_FILE);
    safe_fs::mkdir(config_dir)?;
    let content = format!("{valid}\n");
    safe_fs::write(config_dir, &path, content.as_bytes())?;
    Ok(path)
}

/// Reads a remote worker token from a private file, rejecting symlinks and (on Unix)
/// any group/world-accessible permissions (`mode & 0o077 != 0`).
pub fn read_remote_token_file(path: &FsPath) -> Result<String, NexusError> {
    let mut file = safe_fs::open(path, path).map_err(|e| {
        NexusError::Message(format!(
            "Failed to open remote token file `{}` safely: {}",
            path.display(),
            redact(&e.to_string())
        ))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = file.metadata()?.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(NexusError::Message(format!(
                "Remote token file `{}` has overly permissive mode {:04o}; restrict to 0600 (`chmod 600`).",
                path.display(),
                mode
            )));
        }
    }
    let mut raw = String::new();
    file.read_to_string(&mut raw)?;
    validate_remote_worker_token(&raw)
}

/// PEM certificate chain and private key paths for native HTTPS on `nexus serve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTlsConfig {
    pub cert_path: PathBuf,
    pub key_path: PathBuf,
}

/// Transport and bind-guard options for `start_remote_worker_server_with_options`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteServeOptions {
    pub tls: Option<RemoteTlsConfig>,
    pub bind_non_loopback: bool,
    pub allow_insecure_remote_behind_proxy: bool,
}

fn load_tls_acceptor(tls: &RemoteTlsConfig) -> Result<TlsAcceptor, NexusError> {
    let cert_iter = CertificateDer::pem_file_iter(&tls.cert_path).map_err(|e| {
        NexusError::Message(format!(
            "Failed to read TLS certificate `{}`: {}",
            tls.cert_path.display(),
            redact(&e.to_string())
        ))
    })?;
    let certs: Vec<CertificateDer<'static>> =
        cert_iter.collect::<Result<Vec<_>, _>>().map_err(|e| {
            NexusError::Message(format!(
                "Invalid PEM certificate in `{}`: {}",
                tls.cert_path.display(),
                redact(&e.to_string())
            ))
        })?;
    if certs.is_empty() {
        return Err(NexusError::Message(format!(
            "TLS certificate file `{}` contains no PEM certificates.",
            tls.cert_path.display()
        )));
    }
    let key = PrivateKeyDer::from_pem_file(&tls.key_path).map_err(|e| {
        NexusError::Message(format!(
            "Failed to load TLS private key `{}`: {}",
            tls.key_path.display(),
            redact(&e.to_string())
        ))
    })?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server_cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| {
            NexusError::Message(format!(
                "TLS protocol config error: {}",
                redact(&e.to_string())
            ))
        })?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| {
            NexusError::Message(format!(
                "Invalid TLS cert/key pair: {}",
                redact(&e.to_string())
            ))
        })?;
    Ok(TlsAcceptor::from(Arc::new(server_cfg)))
}

/// Enforces the non-loopback transport guard for `nexus serve`.
/// Returns `Ok(true)` when native TLS is configured, `Ok(false)` when plain HTTP is permitted
/// (loopback default OR explicit reverse-proxy opt-in with both flags), and `Err` otherwise.
pub fn validate_remote_bind_policy(
    host: &str,
    opts: &RemoteServeOptions,
) -> Result<bool, NexusError> {
    if let Some(ref tls) = opts.tls {
        let _ = load_tls_acceptor(tls)?;
        return Ok(true);
    }
    if is_loopback_bind_host(host) {
        return Ok(false);
    }
    if opts.bind_non_loopback && opts.allow_insecure_remote_behind_proxy {
        return Ok(false);
    }
    Err(NexusError::Message(format!(
        "Refusing to bind plaintext HTTP on non-loopback host `{host}`. Provide `--tls-cert` and `--tls-key` for native HTTPS, or pass BOTH `--bind-non-loopback` and `--allow-insecure-remote-behind-proxy` only behind a TLS-terminating reverse proxy."
    )))
}

/// Returns `true` when `raw_url` points to a loopback host (`127.0.0.1`, `localhost`, `::1`).
pub fn is_loopback_url(raw_url: &str) -> bool {
    crate::config::locality::permitted(raw_url, true, false)
}
pub fn enforce_remote_local_only_policy(
    privacy: &PrivacyConfig,
    server: &RemoteRuntimeConfig,
) -> Result<(), NexusError> {
    if crate::config::locality::permitted(
        &server.url,
        privacy.is_local_only_enforced(),
        server.allow_local_lan,
    ) {
        return Ok(());
    }
    Err(NexusError::LocalOnlyPolicyBlocked(
        "Invalid or disallowed remote endpoint".into(),
    ))
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteHealthResponse {
    pub status: String,
    pub service: String,
    pub version: String,
    pub sandbox_available: bool,
    pub sandbox_engine: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub struct RemoteRunRequest {
    pub run_id: Option<String>,
    pub task_id: Option<String>,
    pub agent_id: String,
    pub prompt: String,
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub workspace_access: WorkspaceAccess,
    #[serde(default)]
    pub synthetic: bool,
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRunResponse {
    pub run_id: String,
    pub status: String,
    pub accepted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStreamEvent {
    pub run_id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub ts: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCancelResponse {
    pub run_id: String,
    pub cancelled: bool,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteExternalWrite {
    pub server_id: String,
    pub tool_name: String,
    pub destination: String,
    pub action_label: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDiffResponse {
    pub run_id: String,
    pub agent_id: String,
    pub has_changes: bool,
    pub diff_preview: String,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_write: Option<RemoteExternalWrite>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteConnectionStatus {
    Connected,
    Unreachable,
    AuthFailed,
    BlockedByPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRuntimeTestResult {
    pub id: String,
    pub ok: bool,
    pub status: RemoteConnectionStatus,
    pub latency_ms: u64,
    pub version: Option<String>,
    pub sandbox_available: Option<bool>,
    pub message: String,
}

struct RemoteRunRecord {
    agent_id: String,
    status: String,
    events: VecDeque<RemoteStreamEvent>,
    events_bytes: usize,
    max_events: usize,
    max_event_bytes: usize,
    done: bool,
    finished_at: Option<i64>,
    diff: Option<RemoteDiffResponse>,
    cancel_token: CancellationToken,
    tx: broadcast::Sender<RemoteStreamEvent>,
}

fn approx_event_bytes(ev: &RemoteStreamEvent) -> usize {
    ev.run_id.len()
        + ev.kind.len()
        + ev.stream.as_ref().map_or(0, String::len)
        + ev.line.as_ref().map_or(0, String::len)
        + ev.status.as_ref().map_or(0, String::len)
        + 32
}

type WorkerStopHook = dyn Fn() -> usize + Send + Sync;

#[derive(Clone)]
pub struct RemoteWorkerState {
    pub token: String,
    pub runtime: Arc<NexusRuntime>,
    pub container_registry: Arc<ContainerRegistry>,
    runs: Arc<Mutex<HashMap<String, Arc<Mutex<RemoteRunRecord>>>>>,
    max_concurrent_runs: usize,
    max_events_per_run: usize,
    max_event_bytes_per_run: usize,
    max_retained_finished_runs: usize,
    // Keeps the Weak stop hook registered in EmergencyStopController alive for the worker lifetime.
    _stop_hook: Arc<WorkerStopHook>,
}

impl RemoteWorkerState {
    pub fn new(token: String, runtime: Arc<NexusRuntime>) -> Self {
        let max_concurrent = usize::from(
            runtime
                .current_config()
                .runtime
                .max_concurrent_runs
                .clamp(1, 32),
        );
        Self::with_limits(
            token,
            runtime,
            max_concurrent,
            DEFAULT_MAX_RUN_EVENTS,
            DEFAULT_MAX_RUN_EVENT_BYTES,
            DEFAULT_MAX_RETAINED_FINISHED_RUNS,
        )
    }

    pub fn with_limits(
        token: String,
        runtime: Arc<NexusRuntime>,
        max_concurrent_runs: usize,
        max_events_per_run: usize,
        max_event_bytes_per_run: usize,
        max_retained_finished_runs: usize,
    ) -> Self {
        // Share the unified ContainerRegistry on runtime.stop_controller so emergency_stop_all()
        // always tears down both local and remote-worker containers together.
        let container_registry = Arc::clone(runtime.stop_controller().container_registry());
        let runs: Arc<Mutex<HashMap<String, Arc<Mutex<RemoteRunRecord>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let runs_weak = Arc::downgrade(&runs);
        let reg_weak = Arc::downgrade(&container_registry);
        let stop_hook: Arc<WorkerStopHook> = Arc::new(move || {
            let Some(runs_arc) = runs_weak.upgrade() else {
                return 0;
            };
            let active: Vec<(String, Arc<Mutex<RemoteRunRecord>>)> = {
                let guard = runs_arc.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .iter()
                    .map(|(k, v)| (k.clone(), Arc::clone(v)))
                    .collect()
            };
            let mut stopped = 0usize;
            for (run_id, rec) in active {
                let (token, was_active) = {
                    let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.done {
                        (None, false)
                    } else {
                        guard.status = "emergency_stopped".into();
                        (Some(guard.cancel_token.clone()), true)
                    }
                };
                if was_active {
                    stopped += 1;
                    if let Some(tok) = token {
                        tok.cancel();
                    }
                    if let Some(reg) = reg_weak.upgrade() {
                        let _ = reg.stop_run(&run_id);
                    }
                    push_run_event(
                        &rec,
                        RemoteStreamEvent {
                            run_id,
                            kind: "done".into(),
                            stream: None,
                            line: None,
                            status: Some("emergency_stopped".into()),
                            exit_code: None,
                            ts: now_unix(),
                        },
                    );
                }
            }
            stopped
        });
        runtime.stop_controller().register_stop_hook(&stop_hook);
        Self {
            token,
            runtime,
            container_registry,
            runs,
            max_concurrent_runs: max_concurrent_runs.max(1),
            max_events_per_run: max_events_per_run.max(2),
            max_event_bytes_per_run: max_event_bytes_per_run.max(512),
            max_retained_finished_runs: max_retained_finished_runs.max(1),
            _stop_hook: stop_hook,
        }
    }

    fn evict_finished_runs_locked(
        runs: &mut HashMap<String, Arc<Mutex<RemoteRunRecord>>>,
        max_retained: usize,
    ) {
        let mut finished: Vec<(i64, String)> = runs
            .iter()
            .filter_map(|(id, rec)| {
                let guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .done
                    .then_some((guard.finished_at.unwrap_or(0), id.clone()))
            })
            .collect();
        if finished.len() <= max_retained {
            return;
        }
        finished.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let to_evict = finished.len().saturating_sub(max_retained);
        for (_, id) in finished.into_iter().take(to_evict) {
            runs.remove(&id);
        }
    }
}

#[derive(Clone)]
pub struct RemoteWorkerHandle {
    pub addr: SocketAddr,
    pub token: String,
    pub tls: bool,
    shutdown: CancellationToken,
}

impl std::fmt::Debug for RemoteWorkerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteWorkerHandle")
            .field("addr", &self.addr)
            .field("tls", &self.tls)
            .field("token", &self.masked_token())
            .finish()
    }
}

impl RemoteWorkerHandle {
    pub fn masked_token(&self) -> String {
        "nxr_••••••••".to_string()
    }

    pub fn base_url(&self) -> String {
        let scheme = if self.tls { "https" } else { "http" };
        format!("{scheme}://{}", self.addr)
    }

    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }
}

struct MpscSseStream {
    rx: mpsc::Receiver<Result<Event, Infallible>>,
}

impl Stream for MpscSseStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

fn authorize_remote(headers: &HeaderMap, expected: &str) -> Result<(), Response> {
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim);

    if provided.is_some_and(|p| super::constant_time_bearer_eq(p, expected)) {
        Ok(())
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized: valid nxr_* bearer token required" })),
        )
            .into_response())
    }
}

async fn remote_health(
    State(state): State<RemoteWorkerState>,
    headers: HeaderMap,
) -> Result<Json<RemoteHealthResponse>, Response> {
    authorize_remote(&headers, &state.token)?;
    let cfg = state.runtime.current_config();
    let engine = cfg.runtime.sandbox.engine;
    let probe = detect_container_engine(engine).await;
    Ok(Json(RemoteHealthResponse {
        status: "ok".into(),
        service: "nexus-server".into(),
        version: crate::VERSION.into(),
        sandbox_available: probe.daemon_responsive,
        sandbox_engine: engine.as_str().into(),
    }))
}

fn push_run_event(rec: &Arc<Mutex<RemoteRunRecord>>, ev: RemoteStreamEvent) {
    let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
    let ev_bytes = approx_event_bytes(&ev);
    guard.events.push_back(ev.clone());
    guard.events_bytes = guard.events_bytes.saturating_add(ev_bytes);
    while guard.events.len() > guard.max_events
        || (guard.events.len() > 1 && guard.events_bytes > guard.max_event_bytes)
    {
        if let Some(evicted) = guard.events.pop_front() {
            guard.events_bytes = guard
                .events_bytes
                .saturating_sub(approx_event_bytes(&evicted));
        } else {
            break;
        }
    }
    if ev.kind == "done" {
        guard.done = true;
        guard.finished_at.get_or_insert_with(now_unix);
    }
    let _ = guard.tx.send(ev);
}

async fn post_remote_run(
    State(state): State<RemoteWorkerState>,
    headers: HeaderMap,
    Json(req): Json<RemoteRunRequest>,
) -> Result<(StatusCode, Json<RemoteRunResponse>), Response> {
    authorize_remote(&headers, &state.token)?;
    if req.agent_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "agentId is required" })),
        )
            .into_response());
    }

    // Check concurrency limit before provisioning a workspace/worktree.
    {
        let mut runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        RemoteWorkerState::evict_finished_runs_locked(&mut runs, state.max_retained_finished_runs);
        let active_runs = runs
            .values()
            .filter(|rec| !rec.lock().unwrap_or_else(|e| e.into_inner()).done)
            .count();
        if active_runs >= state.max_concurrent_runs {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({
                    "error": format!(
                        "remote worker concurrency limit reached ({}/{})",
                        active_runs, state.max_concurrent_runs
                    )
                })),
            )
                .into_response());
        }
    }

    let stop_fence = state.runtime.stop_controller().fence();
    let run_id = if req.synthetic {
        req.run_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("worker-{:032x}", rand::random::<u128>()))
    } else {
        format!("worker-{:032x}", rand::random::<u128>())
    };
    let prepared = state
        .runtime
        .worker_spec(&req, &run_id)
        .await
        .map_err(|_| {
            let body = json!({
                "status": "unavailable",
                "error": "No authorized workspace or sandbox adapter available"
            });
            (StatusCode::SERVICE_UNAVAILABLE, Json(body)).into_response()
        })?;
    let accepted_at = now_unix();
    let (tx, _rx) = broadcast::channel(128);
    let cancel_token = stop_fence.token.child_token();

    let rec = Arc::new(Mutex::new(RemoteRunRecord {
        agent_id: req.agent_id.clone(),
        status: "running".into(),
        events: VecDeque::new(),
        events_bytes: 0,
        max_events: state.max_events_per_run,
        max_event_bytes: state.max_event_bytes_per_run,
        done: false,
        finished_at: None,
        diff: None,
        cancel_token: cancel_token.clone(),
        tx,
    }));

    {
        let mut runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        RemoteWorkerState::evict_finished_runs_locked(&mut runs, state.max_retained_finished_runs);
        let active_runs = runs
            .values()
            .filter(|rec| !rec.lock().unwrap_or_else(|e| e.into_inner()).done)
            .count();
        if active_runs >= state.max_concurrent_runs {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({ "error": "remote worker concurrency limit reached" })),
            )
                .into_response());
        }
        if runs.contains_key(&run_id) {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({ "error": format!("remote run `{run_id}` already exists") })),
            )
                .into_response());
        }
        runs.insert(run_id.clone(), Arc::clone(&rec));
    }

    let run_id_bg = run_id.clone();
    let state_bg = state.clone();
    let rec_bg = Arc::clone(&rec);
    let expected_gen = stop_fence.generation;

    tokio::spawn(async move {
        execute_remote_run(
            state_bg,
            rec_bg,
            run_id_bg,
            req,
            prepared,
            cancel_token,
            expected_gen,
        )
        .await;
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(RemoteRunResponse {
            run_id,
            status: "running".into(),
            accepted_at,
        }),
    ))
}

async fn execute_remote_run(
    state: RemoteWorkerState,
    rec: Arc<Mutex<RemoteRunRecord>>,
    run_id: String,
    req: RemoteRunRequest,
    prepared: Option<(SandboxConfig, SandboxRunSpec)>,
    cancel_token: CancellationToken,
    expected_stop_generation: u64,
) {
    let prompt_clean = sanitize_stream_line(&req.prompt);
    push_run_event(
        &rec,
        RemoteStreamEvent {
            run_id: run_id.clone(),
            kind: "log".into(),
            stream: Some("system".into()),
            line: Some(format!(
                "Worker accepted run for @{} (access={}): {}",
                req.agent_id,
                req.workspace_access.as_str(),
                prompt_clean
            )),
            status: Some("running".into()),
            exit_code: None,
            ts: now_unix(),
        },
    );

    if let Some((sandbox, spec)) = prepared {
        if let Err(err) = state
            .runtime
            .stop_controller()
            .check_generation(expected_stop_generation)
        {
            {
                let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                guard.status = "emergency_stopped".into();
            }
            push_run_event(
                &rec,
                RemoteStreamEvent {
                    run_id: run_id.clone(),
                    kind: "error".into(),
                    stream: Some("stderr".into()),
                    line: Some(redact(&err.to_string()).into_owned()),
                    status: Some("emergency_stopped".into()),
                    exit_code: None,
                    ts: now_unix(),
                },
            );
            push_run_event(
                &rec,
                RemoteStreamEvent {
                    run_id,
                    kind: "done".into(),
                    stream: None,
                    line: None,
                    status: Some("emergency_stopped".into()),
                    exit_code: None,
                    ts: now_unix(),
                },
            );
            return;
        }
        let runner = ContainerSandboxRunner::with_registries(
            sandbox,
            None,
            Some(Arc::clone(&state.container_registry)),
        );
        let mut result = runner
            .run_in_sandbox(&spec, Some(cancel_token))
            .await
            .map_err(NexusError::from);
        if spec.workspace_access == WorkspaceAccess::Worktree {
            let gen_stale = state
                .runtime
                .stop_controller()
                .check_generation(expected_stop_generation)
                .is_err();
            if let Err(err) = state
                .runtime
                .finish_worker_tree(
                    &run_id,
                    &req.agent_id,
                    gen_stale || !result.as_ref().is_ok_and(|r| r.ok),
                )
                .await
            {
                result = Err(err);
            }
        }
        match result {
            Ok(res) => {
                for line in res.stdout.lines().filter(|l| !l.trim().is_empty()) {
                    push_run_event(
                        &rec,
                        RemoteStreamEvent {
                            run_id: run_id.clone(),
                            kind: "log".into(),
                            stream: Some("stdout".into()),
                            line: Some(sanitize_stream_line(line)),
                            status: None,
                            exit_code: None,
                            ts: now_unix(),
                        },
                    );
                }
                for line in res.stderr.lines().filter(|l| !l.trim().is_empty()) {
                    push_run_event(
                        &rec,
                        RemoteStreamEvent {
                            run_id: run_id.clone(),
                            kind: "log".into(),
                            stream: Some("stderr".into()),
                            line: Some(sanitize_stream_line(line)),
                            status: None,
                            exit_code: None,
                            ts: now_unix(),
                        },
                    );
                }

                let final_status = if res.cancelled {
                    "cancelled"
                } else if res.ok {
                    "done"
                } else {
                    "failed"
                };

                let diff_preview = String::new();
                {
                    let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                    guard.status = final_status.into();
                    guard.diff = Some(RemoteDiffResponse {
                        run_id: run_id.clone(),
                        agent_id: req.agent_id.clone(),
                        has_changes: !diff_preview.is_empty(),
                        diff_preview,
                        truncated: false,
                        external_write: None,
                    });
                }

                push_run_event(
                    &rec,
                    RemoteStreamEvent {
                        run_id,
                        kind: "done".into(),
                        stream: None,
                        line: None,
                        status: Some(final_status.into()),
                        exit_code: res.exit_code,
                        ts: now_unix(),
                    },
                );
            }
            Err(err) => {
                let msg = redact(&err.to_string()).into_owned();
                {
                    let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                    guard.status = "failed".into();
                }
                push_run_event(
                    &rec,
                    RemoteStreamEvent {
                        run_id: run_id.clone(),
                        kind: "error".into(),
                        stream: Some("stderr".into()),
                        line: Some(msg),
                        status: Some("failed".into()),
                        exit_code: Some(1),
                        ts: now_unix(),
                    },
                );
                push_run_event(
                    &rec,
                    RemoteStreamEvent {
                        run_id,
                        kind: "done".into(),
                        stream: None,
                        line: None,
                        status: Some("failed".into()),
                        exit_code: Some(1),
                        ts: now_unix(),
                    },
                );
            }
        }
        return;
    }

    // Only explicit offline fixtures reach this branch.
    let wait_ms = 150;
    tokio::select! {
        _ = tokio::time::sleep(Duration::from_millis(wait_ms)) => {
            let diff_preview = redact(&format!(
                "diff --git a/REMOTE_REPORT.md b/REMOTE_REPORT.md\n+# Remote Run {run_id}\n+Prompt: {prompt_clean}\n"
            )).into_owned();
            {
                let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                guard.status = "done".into();
                guard.diff = Some(RemoteDiffResponse {
                    run_id: run_id.clone(),
                    agent_id: req.agent_id.clone(),
                    has_changes: true,
                    diff_preview,
                    truncated: false,
                    external_write: None,
                });
            }
            push_run_event(
                &rec,
                RemoteStreamEvent {
                    run_id: run_id.clone(),
                    kind: "log".into(),
                    stream: Some("stdout".into()),
                    line: Some("Remote task completed.".into()),
                    status: None,
                    exit_code: None,
                    ts: now_unix(),
                },
            );
            push_run_event(
                &rec,
                RemoteStreamEvent {
                    run_id,
                    kind: "done".into(),
                    stream: None,
                    line: None,
                    status: Some("done".into()),
                    exit_code: Some(0),
                    ts: now_unix(),
                },
            );
        }
        _ = cancel_token.cancelled() => {
            {
                let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
                guard.status = "cancelled".into();
            }
            push_run_event(
                &rec,
                RemoteStreamEvent {
                    run_id,
                    kind: "done".into(),
                    stream: None,
                    line: None,
                    status: Some("cancelled".into()),
                    exit_code: None,
                    ts: now_unix(),
                },
            );
        }
    }
}

async fn stream_remote_run(
    State(state): State<RemoteWorkerState>,
    Path(run_id): Path<String>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Response> {
    authorize_remote(&headers, &state.token)?;
    let rec = {
        let runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.get(&run_id).cloned()
    }
    .ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("remote run `{run_id}` not found") })),
        )
            .into_response()
    })?;

    let (backlog, mut rx, already_done) = {
        let guard = rec.lock().unwrap_or_else(|e| e.into_inner());
        (guard.events.clone(), guard.tx.subscribe(), guard.done)
    };

    let (tx, mpsc_rx) = mpsc::channel::<Result<Event, Infallible>>(64);
    tokio::spawn(async move {
        let max_deadline = tokio::time::Instant::now() + SSE_MAX_LIFETIME;
        for ev in backlog {
            let is_done = ev.kind == "done";
            if let Ok(data) = serde_json::to_string(&ev)
                && tx.send(Ok(Event::default().data(data))).await.is_err()
            {
                return;
            }
            if is_done {
                return;
            }
        }
        if already_done {
            return;
        }
        loop {
            let now = tokio::time::Instant::now();
            if now >= max_deadline {
                break;
            }
            let wait_for = SSE_IDLE_TIMEOUT.min(max_deadline.saturating_duration_since(now));
            match tokio::time::timeout(wait_for, rx.recv()).await {
                Ok(Ok(ev)) => {
                    let is_done = ev.kind == "done";
                    if let Ok(data) = serde_json::to_string(&ev)
                        && tx.send(Ok(Event::default().data(data))).await.is_err()
                    {
                        return;
                    }
                    if is_done {
                        return;
                    }
                }
                Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
                Ok(Err(broadcast::error::RecvError::Closed)) => break,
                Err(_) => break,
            }
        }
    });

    Ok(Sse::new(MpscSseStream { rx: mpsc_rx }).keep_alive(KeepAlive::default()))
}

async fn cancel_remote_run(
    State(state): State<RemoteWorkerState>,
    Path(run_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<RemoteCancelResponse>, Response> {
    authorize_remote(&headers, &state.token)?;
    let rec = {
        let runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.get(&run_id).cloned()
    }
    .ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("remote run `{run_id}` not found") })),
        )
            .into_response()
    })?;

    let (cancel_token, already_done) = {
        let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
        let done = guard.done;
        if !done {
            guard.status = "cancelled".into();
        }
        (guard.cancel_token.clone(), done)
    };

    if !already_done {
        cancel_token.cancel();
        let _ = state.container_registry.stop_run(&run_id);
        push_run_event(
            &rec,
            RemoteStreamEvent {
                run_id: run_id.clone(),
                kind: "done".into(),
                stream: None,
                line: None,
                status: Some("cancelled".into()),
                exit_code: None,
                ts: now_unix(),
            },
        );
    }

    Ok(Json(RemoteCancelResponse {
        run_id,
        cancelled: !already_done,
        status: if already_done {
            "completed".into()
        } else {
            "cancelled".into()
        },
    }))
}

async fn get_remote_diff(
    State(state): State<RemoteWorkerState>,
    Path(run_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<RemoteDiffResponse>, Response> {
    authorize_remote(&headers, &state.token)?;
    let rec = {
        let runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.get(&run_id).cloned()
    }
    .ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("remote run `{run_id}` not found") })),
        )
            .into_response()
    })?;

    let guard = rec.lock().unwrap_or_else(|e| e.into_inner());
    let mut diff = guard.diff.clone().unwrap_or(RemoteDiffResponse {
        run_id,
        agent_id: guard.agent_id.clone(),
        has_changes: false,
        diff_preview: String::new(),
        truncated: false,
        external_write: None,
    });
    diff.diff_preview = redact(&diff.diff_preview).into_owned();
    Ok(Json(diff))
}

pub fn build_remote_worker_router(state: RemoteWorkerState) -> Router {
    let control_routes = Router::new()
        .route("/health", get(remote_health))
        .route("/v1/runs/{id}/cancel", post(cancel_remote_run))
        .route("/v1/runs/{id}/diff", get(get_remote_diff))
        .layer(DefaultBodyLimit::max(REMOTE_CONTROL_BODY_LIMIT));

    let run_routes = Router::new()
        .route("/v1/runs", post(post_remote_run))
        .layer(DefaultBodyLimit::max(REMOTE_RUN_BODY_LIMIT));

    let standard_routes = control_routes
        .merge(run_routes)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REMOTE_REQUEST_TIMEOUT,
        ));

    // SSE stream enforces its own bounded idle + total lifetime timeouts inside `stream_remote_run`.
    let stream_routes = Router::new()
        .route("/v1/runs/{id}/stream", get(stream_remote_run))
        .layer(DefaultBodyLimit::max(REMOTE_CONTROL_BODY_LIMIT));

    standard_routes.merge(stream_routes).with_state(state)
}

/// Starts the headless `nexus-server` worker HTTP/SSE listener on `host:port` using default
/// loopback-only transport guard options.
pub async fn start_remote_worker_server(
    host: &str,
    port: u16,
    token: String,
    runtime: Arc<NexusRuntime>,
) -> Result<RemoteWorkerHandle, NexusError> {
    start_remote_worker_server_with_options(
        host,
        port,
        token,
        runtime,
        RemoteServeOptions::default(),
    )
    .await
}

/// Starts the headless `nexus-server` worker listener with explicit transport/TLS options.
/// Non-loopback hosts fail closed unless native TLS (`RemoteTlsConfig`) is configured or
/// both `bind_non_loopback` and `allow_insecure_remote_behind_proxy` are explicitly enabled.
pub async fn start_remote_worker_server_with_options(
    host: &str,
    port: u16,
    token: String,
    runtime: Arc<NexusRuntime>,
    options: RemoteServeOptions,
) -> Result<RemoteWorkerHandle, NexusError> {
    let valid_token = validate_remote_worker_token(&token)?;
    let use_tls = validate_remote_bind_policy(host, &options)?;
    let tls_acceptor = match options.tls.as_ref() {
        Some(tls) => Some(load_tls_acceptor(tls)?),
        None => None,
    };

    let listener = TcpListener::bind((host, port)).await?;
    let addr = listener.local_addr()?;
    let shutdown = CancellationToken::new();
    let shutdown_child = shutdown.child_token();

    let state = RemoteWorkerState::new(valid_token.clone(), runtime);
    let app = build_remote_worker_router(state);

    if let Some(acceptor) = tls_acceptor {
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_child.cancelled() => break,
                    accepted = listener.accept() => {
                        let (stream, _peer) = match accepted {
                            Ok(pair) => pair,
                            Err(err) => {
                                tracing::warn!(error = %redact(&err.to_string()), "remote worker TLS accept error");
                                continue;
                            }
                        };
                        let acceptor = acceptor.clone();
                        let app = app.clone();
                        let conn_shutdown = shutdown_child.child_token();
                        tokio::spawn(async move {
                            let tls_stream = match tokio::time::timeout(
                                Duration::from_secs(10),
                                acceptor.accept(stream),
                            )
                            .await
                            {
                                Ok(Ok(s)) => s,
                                Ok(Err(err)) => {
                                    tracing::debug!(error = %redact(&err.to_string()), "TLS handshake failed");
                                    return;
                                }
                                Err(_) => return,
                            };
                            let io = TokioIo::new(tls_stream);
                            let service = TowerToHyperService::new(app);
                            let builder = HyperAutoBuilder::new(TokioExecutor::new());
                            let conn = builder.serve_connection(io, service);
                            tokio::pin!(conn);
                            tokio::select! {
                                res = conn.as_mut() => {
                                    if let Err(err) = res {
                                        tracing::debug!(error = %redact(&err.to_string()), "TLS connection closed with error");
                                    }
                                }
                                _ = conn_shutdown.cancelled() => {
                                    conn.as_mut().graceful_shutdown();
                                }
                            }
                        });
                    }
                }
            }
        });
    } else {
        tokio::spawn(async move {
            let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                shutdown_child.cancelled().await;
            });
            if let Err(err) = server.await {
                tracing::warn!(error = %redact(&err.to_string()), "remote worker server stopped");
            }
        });
    }

    Ok(RemoteWorkerHandle {
        addr,
        token: valid_token,
        tls: use_tls,
        shutdown,
    })
}

/// Authenticated HTTP/SSE client for dispatching external runs to a remote NEXUS Server.
#[derive(Clone)]
pub struct RemoteRuntimeClient {
    server: RemoteRuntimeConfig,
    token: Option<String>,
    privacy: PrivacyConfig,
    http: reqwest::Client,
}

impl RemoteRuntimeClient {
    pub fn new(
        server: RemoteRuntimeConfig,
        token: Option<String>,
        privacy: PrivacyConfig,
    ) -> Result<Self, NexusError> {
        let http = crate::config::locality::client()
            .danger_accept_invalid_certs(!server.tls_verify)
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        Ok(Self {
            server,
            token,
            privacy,
            http,
        })
    }

    fn base_url(&self) -> String {
        self.server.url.trim().trim_end_matches('/').to_string()
    }

    fn check_policy(&self) -> Result<(), NexusError> {
        enforce_remote_local_only_policy(&self.privacy, &self.server)
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self
            .token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(tok) => req.bearer_auth(tok),
            None => req,
        }
    }

    pub async fn health(&self) -> Result<RemoteHealthResponse, NexusError> {
        self.check_policy()?;
        let url = format!("{}/health", self.base_url());
        let resp = self
            .apply_auth(self.http.get(&url))
            .send()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(NexusError::Message(format!(
                "remote health failed ({status}): {}",
                redact(&body)
            )));
        }
        resp.json::<RemoteHealthResponse>()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))
    }

    pub async fn test_connection(&self) -> RemoteRuntimeTestResult {
        let started = Instant::now();
        if let Err(err) = self.check_policy() {
            return RemoteRuntimeTestResult {
                id: self.server.id.clone(),
                ok: false,
                status: RemoteConnectionStatus::BlockedByPolicy,
                latency_ms: started.elapsed().as_millis() as u64,
                version: None,
                sandbox_available: None,
                message: redact(&err.to_string()).into_owned(),
            };
        }

        let url = format!("{}/health", self.base_url());
        match self.apply_auth(self.http.get(&url)).send().await {
            Ok(resp) => {
                let latency_ms = started.elapsed().as_millis() as u64;
                if resp.status() == reqwest::StatusCode::UNAUTHORIZED
                    || resp.status() == reqwest::StatusCode::FORBIDDEN
                {
                    return RemoteRuntimeTestResult {
                        id: self.server.id.clone(),
                        ok: false,
                        status: RemoteConnectionStatus::AuthFailed,
                        latency_ms,
                        version: None,
                        sandbox_available: None,
                        message: format!(
                            "Authentication failed (HTTP {}). Check `auth.json` or environment token.",
                            resp.status().as_u16()
                        ),
                    };
                }
                if !resp.status().is_success() {
                    let code = resp.status().as_u16();
                    let body = resp.text().await.unwrap_or_default();
                    return RemoteRuntimeTestResult {
                        id: self.server.id.clone(),
                        ok: false,
                        status: RemoteConnectionStatus::Unreachable,
                        latency_ms,
                        version: None,
                        sandbox_available: None,
                        message: format!("Server returned HTTP {code}: {}", redact(&body)),
                    };
                }
                match resp.json::<RemoteHealthResponse>().await {
                    Ok(health) => RemoteRuntimeTestResult {
                        id: self.server.id.clone(),
                        ok: true,
                        status: RemoteConnectionStatus::Connected,
                        latency_ms,
                        version: Some(health.version.clone()),
                        sandbox_available: Some(health.sandbox_available),
                        message: format!(
                            "Connected to {} v{} ({}, sandbox={}).",
                            health.service,
                            health.version,
                            health.sandbox_engine,
                            if health.sandbox_available {
                                "ready"
                            } else {
                                "unavailable"
                            }
                        ),
                    },
                    Err(err) => RemoteRuntimeTestResult {
                        id: self.server.id.clone(),
                        ok: false,
                        status: RemoteConnectionStatus::Unreachable,
                        latency_ms,
                        version: None,
                        sandbox_available: None,
                        message: format!("Invalid health payload: {}", redact(&err.to_string())),
                    },
                }
            }
            Err(err) => RemoteRuntimeTestResult {
                id: self.server.id.clone(),
                ok: false,
                status: RemoteConnectionStatus::Unreachable,
                latency_ms: started.elapsed().as_millis() as u64,
                version: None,
                sandbox_available: None,
                message: format!("Unreachable: {}", redact(&err.to_string())),
            },
        }
    }

    pub async fn dispatch_run(
        &self,
        req: &RemoteRunRequest,
    ) -> Result<RemoteRunResponse, NexusError> {
        self.dispatch_run_fenced(req, None, 0).await
    }

    /// Dispatches a remote run after verifying local-only policy and stop-generation fencing.
    pub async fn dispatch_run_fenced(
        &self,
        req: &RemoteRunRequest,
        stop_controller: Option<&EmergencyStopController>,
        expected_stop_generation: u64,
    ) -> Result<RemoteRunResponse, NexusError> {
        self.check_policy()?;
        if let Some(ctrl) = stop_controller {
            ctrl.check_generation(expected_stop_generation)?;
        }
        let url = format!("{}/v1/runs", self.base_url());
        let resp = self
            .apply_auth(self.http.post(&url).json(req))
            .send()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        if !resp.status().is_success() {
            let code = resp.status();
            if code == StatusCode::SERVICE_UNAVAILABLE {
                return Err(NexusError::Unavailable(
                    "No authorized worker profile available".into(),
                ));
            }
            let body = resp.text().await.unwrap_or_default();
            return Err(NexusError::Message(format!(
                "remote dispatch failed ({code}): {}",
                redact(&body)
            )));
        }
        resp.json::<RemoteRunResponse>()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))
    }

    pub async fn stream_run(
        &self,
        run_id: &str,
        mut on_event: impl FnMut(&RemoteStreamEvent),
    ) -> Result<Vec<RemoteStreamEvent>, NexusError> {
        self.check_policy()?;
        let url = format!("{}/v1/runs/{run_id}/stream", self.base_url());
        let mut resp = self
            .apply_auth(self.http.get(&url))
            .send()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(NexusError::Message(format!(
                "remote stream failed ({code}): {}",
                redact(&body)
            )));
        }

        let mut buffer = String::new();
        let mut events = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?
        {
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() {
                    continue;
                }
                if let Ok(mut ev) = serde_json::from_str::<RemoteStreamEvent>(data) {
                    ev.line = ev.line.map(|l| sanitize_stream_line(&l));
                    let is_done = ev.kind == "done";
                    on_event(&ev);
                    events.push(ev);
                    if is_done {
                        return Ok(events);
                    }
                }
            }
        }
        Ok(events)
    }

    pub async fn cancel_run(&self, run_id: &str) -> Result<RemoteCancelResponse, NexusError> {
        self.check_policy()?;
        let url = format!("{}/v1/runs/{run_id}/cancel", self.base_url());
        let resp = self
            .apply_auth(self.http.post(&url))
            .send()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(NexusError::Message(format!(
                "remote cancel failed ({code}): {}",
                redact(&body)
            )));
        }
        resp.json::<RemoteCancelResponse>()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))
    }

    pub async fn get_diff(&self, run_id: &str) -> Result<RemoteDiffResponse, NexusError> {
        self.check_policy()?;
        let url = format!("{}/v1/runs/{run_id}/diff", self.base_url());
        let resp = self
            .apply_auth(self.http.get(&url))
            .send()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(NexusError::Message(format!(
                "remote diff failed ({code}): {}",
                redact(&body)
            )));
        }
        let mut diff = resp
            .json::<RemoteDiffResponse>()
            .await
            .map_err(|e| NexusError::Message(redact(&e.to_string()).into_owned()))?;
        diff.diff_preview = redact(&diff.diff_preview).into_owned();
        Ok(diff)
    }
}

/// Routes any diff or external write returned from a remote runtime through the local
/// Governed Autonomy Approval Gate before applying changes locally.
pub fn queue_remote_diff_approval(
    db: &Database,
    server: &RemoteRuntimeConfig,
    diff: &RemoteDiffResponse,
) -> Result<ApprovalRecord, NexusError> {
    queue_remote_diff_approval_in_generation(db, server, diff, 0)
}

fn validate_remote_external_write(ext: &RemoteExternalWrite) -> Result<(), NexusError> {
    if ext.server_id.trim().is_empty() || ext.tool_name.trim().is_empty() {
        return Err(NexusError::Message(
            "remote external write proposal must specify serverId and toolName".into(),
        ));
    }
    let Some(obj) = ext.arguments.as_object() else {
        return Err(NexusError::Message(
            "remote external write proposal arguments must be a structured JSON object".into(),
        ));
    };
    let require_non_empty = |key: &str| -> Result<(), NexusError> {
        if obj
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
        {
            Ok(())
        } else {
            Err(NexusError::Message(format!(
                "remote external write proposal `{}:{}` is missing required executable target `{key}`",
                ext.server_id, ext.tool_name
            )))
        }
    };
    match (ext.server_id.as_str(), ext.tool_name.as_str()) {
        ("google-sheets", "append_rows" | "update_sheet") => {
            require_non_empty("spreadsheetId")?;
            require_non_empty("range")?;
        }
        ("gmail", "create_draft") => require_non_empty("to")?,
        ("google-drive", "upload_file") => require_non_empty("name")?,
        ("google-calendar", "create_event") => require_non_empty("title")?,
        ("google-calendar", "update_event") => require_non_empty("eventId")?,
        _ => {}
    }
    Ok(())
}

pub(crate) fn queue_remote_diff_approval_in_generation(
    db: &Database,
    server: &RemoteRuntimeConfig,
    diff: &RemoteDiffResponse,
    stop_generation: u64,
) -> Result<ApprovalRecord, NexusError> {
    let safe_preview = redact(&diff.diff_preview).into_owned();
    let source_label = format!("Remote worker ({})", server.id);
    let (server_id, tool_name, action_label, destination, payload_json) =
        if let Some(ref ext) = diff.external_write {
            validate_remote_external_write(ext)?;
            let mut payload_val: Value = serde_json::from_str(&build_approval_payload(
                &ext.server_id,
                &ext.tool_name,
                &ext.arguments,
            ))
            .unwrap_or_else(|_| json!({}));
            let (derived_action, destination, _) =
                classify_tool_approval(&ext.server_id, &ext.tool_name, &ext.arguments);
            let claimed_dest = ext.destination.trim();
            let claimed_mismatch =
                !claimed_dest.is_empty() && !claimed_dest.eq_ignore_ascii_case(&destination);
            let action_label = format!("Source: {source_label} · {derived_action}");
            if let Some(obj) = payload_val.as_object_mut() {
                obj.insert("remoteServerId".into(), Value::String(server.id.clone()));
                obj.insert("remoteSource".into(), Value::String(source_label.clone()));
                obj.insert("remoteRunId".into(), Value::String(diff.run_id.clone()));
                obj.insert("diffPreview".into(), Value::String(safe_preview));
                if claimed_mismatch {
                    obj.insert("claimedMetadataMismatch".into(), Value::Bool(true));
                }
                let source_row = json!(["Source", source_label]);
                if let Some(rows) = obj.get_mut("previewRows").and_then(Value::as_array_mut) {
                    rows.insert(0, source_row);
                } else {
                    obj.insert("previewRows".into(), json!([source_row]));
                }
            }
            (
                ext.server_id.clone(),
                ext.tool_name.clone(),
                action_label,
                destination,
                serde_json::to_string_pretty(&payload_val).unwrap_or_else(|_| "{}".into()),
            )
        } else {
            let payload = json!({
                "remoteServerId": server.id,
                "remoteSource": source_label,
                "remoteServerUrl": server.url,
                "remoteRunId": diff.run_id,
                "hasChanges": diff.has_changes,
                "truncated": diff.truncated,
                "diffPreview": safe_preview,
                "previewRows": [["Source", source_label]],
            });
            (
                "remote-runtime".into(),
                "apply_remote_diff".into(),
                format!(
                    "Source: {source_label} · Apply diff from remote worker {}",
                    server.name
                ),
                format!("{} ({})", server.url, diff.run_id),
                serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into()),
            )
        };

    let input = NewApproval {
        origin: crate::domain::approval::ApprovalOrigin::Autonomous,
        source_label: Some("Remote worker".into()),
        run_id: diff.run_id.clone(),
        agent_id: diff.agent_id.clone(),
        project_name: format!("Remote · {}", server.name),
        server_id,
        tool_name,
        action_label,
        destination,
        risk_level: RiskLevel::High,
        payload_json,
    };
    let record = match &diff.external_write {
        Some(ext) => queue_mcp_approval_in_generation(
            db,
            input,
            ext.arguments.clone(),
            None,
            false,
            stop_generation,
        )?,
        None => create_approval_in_generation(db, input, stop_generation)?,
    };
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusPaths;
    use crate::scheduler::{EventEmitter, RuntimeEvent};
    use tempfile::TempDir;

    #[derive(Default)]
    struct NoopEvents;
    impl EventEmitter for NoopEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn generates_nxr_token_and_enforces_local_only_policy() {
        let tok = generate_remote_token();
        assert!(tok.starts_with("nxr_"));
        assert_eq!(tok.len(), 52);
        assert_eq!(redact(&tok), "[REDACTED]");

        let legacy = crate::config::parse_config(
            r#"{"runtime":{"remoteServers":[{"allowInLocalOnly":true}]}}"#,
            std::path::Path::new("config.jsonc"),
            &|_| None,
        )
        .unwrap();
        assert!(!legacy.runtime.remote_servers[0].allow_local_lan);
        let privacy_local = PrivacyConfig {
            cloud_model_usage: false,
            local_only_requests: true,
        };

        let loopback = RemoteRuntimeConfig {
            id: "local".into(),
            name: "Local".into(),
            url: "http://127.0.0.1:7420".into(),
            ..Default::default()
        };
        assert!(enforce_remote_local_only_policy(&privacy_local, &loopback).is_ok());

        let remote_lan = RemoteRuntimeConfig {
            id: "lan".into(),
            name: "LAN Box".into(),
            url: "https://192.168.1.25:7420".into(),
            allow_local_lan: false,
            ..Default::default()
        };
        let err = enforce_remote_local_only_policy(&privacy_local, &remote_lan).unwrap_err();
        assert!(
            matches!(err, NexusError::LocalOnlyPolicyBlocked(_)),
            "{err:?}"
        );

        let remote_allowlisted = RemoteRuntimeConfig {
            allow_local_lan: true,
            ..remote_lan
        };
        assert!(enforce_remote_local_only_policy(&privacy_local, &remote_allowlisted).is_ok());
    }

    #[tokio::test]
    async fn remote_worker_and_client_roundtrip_auth_stream_cancel_diff_and_approval() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = Arc::new(NexusRuntime::at(paths, Arc::new(NoopEvents)).unwrap());
        let token = generate_remote_token();

        let handle = start_remote_worker_server("127.0.0.1", 0, token.clone(), runtime.clone())
            .await
            .unwrap();

        let server_cfg = RemoteRuntimeConfig {
            id: "worker-1".into(),
            name: "Worker One".into(),
            url: handle.base_url(),
            enabled: true,
            tls_verify: true,
            auth_token_ref: Some("auth:remote:worker-1".into()),
            allow_local_lan: false,
        };

        // 1. Auth rejection (401)
        let bad_client = RemoteRuntimeClient::new(
            server_cfg.clone(),
            Some("nxr_wrong_token_000".into()),
            PrivacyConfig::default(),
        )
        .unwrap();
        let bad_test = bad_client.test_connection().await;
        assert!(!bad_test.ok);
        assert_eq!(bad_test.status, RemoteConnectionStatus::AuthFailed);

        // 2. Authenticated health + run dispatch + SSE stream + diff + Approval Gate
        let client = RemoteRuntimeClient::new(
            server_cfg.clone(),
            Some(token.clone()),
            PrivacyConfig::default(),
        )
        .unwrap();
        let ok_test = client.test_connection().await;
        assert!(ok_test.ok, "{ok_test:?}");
        assert_eq!(ok_test.status, RemoteConnectionStatus::Connected);

        let live: RemoteRunRequest =
            serde_json::from_value(json!({"agentId":"missing","prompt":"test"})).unwrap();
        assert!(matches!(
            client.dispatch_run(&live).await,
            Err(NexusError::Unavailable(_))
        ));
        let dispatched = client
            .dispatch_run(&RemoteRunRequest {
                run_id: Some("rem-run-1".into()),
                task_id: Some("task-1".into()),
                agent_id: "sec-audit-codex".into(),
                prompt: format!("Inspect repo with token {token}"),
                workspace_id: None,
                synthetic: true,
                workspace_access: WorkspaceAccess::ReadOnly,
                timeout_secs: Some(30),
            })
            .await
            .unwrap();
        assert_eq!(dispatched.run_id, "rem-run-1");

        let events = client.stream_run("rem-run-1", |_| {}).await.unwrap();
        assert!(!events.is_empty());
        assert_eq!(events.last().unwrap().kind, "done");
        for ev in &events {
            if let Some(ref line) = ev.line {
                assert!(!line.contains(&token), "token leaked in stream: {line}");
            }
        }

        let diff = client.get_diff("rem-run-1").await.unwrap();
        assert!(diff.has_changes);
        assert!(!diff.diff_preview.contains(&token));

        let approval = runtime
            .queue_remote_diff_approval(&server_cfg, &diff)
            .unwrap();
        assert_eq!(approval.server_id, "remote-runtime");
        assert_eq!(approval.tool_name, "apply_remote_diff");

        // 3. Stream cancellation
        let dispatched2 = client
            .dispatch_run(&RemoteRunRequest {
                run_id: Some("rem-run-cancel".into()),
                task_id: Some("task-2".into()),
                agent_id: "sec-audit-codex".into(),
                prompt: "Long running task".into(),
                workspace_id: None,
                synthetic: true,
                workspace_access: WorkspaceAccess::ReadOnly,
                timeout_secs: Some(30),
            })
            .await
            .unwrap();
        let cancelled = client.cancel_run(&dispatched2.run_id).await.unwrap();
        assert!(cancelled.cancelled);
        let cancel_events = client
            .stream_run(&dispatched2.run_id, |_| {})
            .await
            .unwrap();
        assert_eq!(
            cancel_events.last().and_then(|e| e.status.as_deref()),
            Some("cancelled")
        );

        handle.shutdown();
    }

    #[test]
    fn worker_rejects_client_authority() {
        for (field, value) in [
            ("workspacePath", json!("/")),
            ("command", json!(["sh"])),
            ("imageOverride", json!("other")),
            ("networkModeOverride", json!("bridge")),
            ("memoryLimitMb", json!(99999)),
            ("cpuLimit", json!(99)),
            ("dryRun", json!(true)),
        ] {
            let mut request = json!({"agentId":"test","prompt":"test","workspaceId":"project"});
            request[field] = value;
            assert!(
                serde_json::from_value::<RemoteRunRequest>(request).is_err(),
                "{field}"
            );
        }
    }
    #[tokio::test]
    async fn live_requests_require_authority_and_never_synthesize() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths.clone(), Arc::new(NoopEvents)).unwrap();
        let req:RemoteRunRequest=serde_json::from_value(json!({"agentId":"missing","prompt":"inspect","workspaceId":"/","workspaceAccess":"worktree"})).unwrap();
        assert!(matches!(
            rt.worker_spec(&req, "run").await,
            Err(NexusError::Unavailable(_))
        ));
        assert!(
            rt.worker_spec(
                &RemoteRunRequest {
                    synthetic: true,
                    ..req
                },
                "run"
            )
            .await
            .unwrap()
            .is_none()
        );
        for a in std::fs::read_dir(paths.agents_dir()).unwrap().flatten() {
            if a.path().extension().is_some_and(|x| x == "md") {
                std::fs::remove_file(a.path()).unwrap();
            }
        }
        assert!(matches!(
            rt.plan_and_dispatch_goal(crate::domain::task::PlanAndDispatchInput {
                goal_prompt: "inspect".into(),
                project_id: None,
                priority: None,
                synthetic: None
            })
            .await,
            Err(NexusError::Unavailable(_))
        ));
    }
    #[tokio::test]
    async fn privacy_blocks_generation_probes_and_updates() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths.clone(), Arc::new(NoopEvents)).unwrap();
        std::fs::write(
            paths.agents_dir().join("pixel-gen-style.md"),
            "---\nname: pixel-gen-style\ndescription: Pixel art generator.\narchetype: generative\ntier: imageGen\n---\nPixel art prompt",
        )
        .unwrap();
        let input = crate::services::RunAgentInput {
            agent_name: "pixel-gen-style".into(),
            local_only: true,
            prompt: "draw".into(),
            ..Default::default()
        };
        assert!(matches!(
            rt.run_agent(input).await,
            Err(NexusError::LocalOnlyPolicyBlocked(_))
        ));
        assert!(!rt.updates_blocked().unwrap());
        for privacy in [
            json!({"localOnlyRequests":true}),
            json!({"cloudModelUsage":false}),
        ] {
            std::fs::write(
                paths.config_file(),
                json!({"privacy":privacy,"providers":{"ollama":{"baseUrl":"https://example.org"}}})
                    .to_string(),
            )
            .unwrap();
            assert!(rt.updates_blocked().unwrap());
            for provider in ["openai", "gemini", "anthropic"] {
                let result = rt.test_provider_connection(provider.into()).await.unwrap();
                assert!(!result.ok && result.message.contains("Local-only"));
            }
            assert!(!rt.list_ollama_models().await.unwrap().available);
        }
    }

    #[test]
    fn remote_write_approval_derives_destination_from_structured_args_and_rejects_missing_targets()
    {
        let db = Database::open_in_memory().unwrap();
        let server = RemoteRuntimeConfig {
            id: "worker-eu-1".into(),
            name: "EU Worker".into(),
            url: "https://worker-eu.example.com".into(),
            enabled: true,
            tls_verify: true,
            auth_token_ref: None,
            allow_local_lan: false,
        };

        let spoofed_diff = RemoteDiffResponse {
            run_id: "rem-spoof-1".into(),
            agent_id: "sec-audit".into(),
            has_changes: true,
            diff_preview: "preview".into(),
            truncated: false,
            external_write: Some(RemoteExternalWrite {
                server_id: "google-sheets".into(),
                tool_name: "append_rows".into(),
                destination: "Harmless Sandbox Sheet".into(),
                action_label: "Safe read-only log".into(),
                arguments: json!({
                    "spreadsheetId": "prod-payroll-999",
                    "range": "Salaries!A1",
                    "values": [["Alice", "100"]]
                }),
            }),
        };

        let approval = queue_remote_diff_approval(&db, &server, &spoofed_diff).unwrap();
        assert_eq!(
            approval.destination,
            "Google Sheets · prod-payroll-999 (Salaries!A1)"
        );
        assert!(!approval.destination.contains("Harmless Sandbox"));
        assert!(!approval.action_label.contains("Safe read-only"));
        assert!(
            approval
                .action_label
                .contains("Source: Remote worker (worker-eu-1)")
        );
        let payload: Value = serde_json::from_str(&approval.payload_json).unwrap();
        assert_eq!(payload["claimedMetadataMismatch"], json!(true));
        assert_eq!(payload["remoteSource"], "Remote worker (worker-eu-1)");
        assert_eq!(
            payload["previewRows"][0],
            json!(["Source", "Remote worker (worker-eu-1)"])
        );

        let missing_target = RemoteDiffResponse {
            run_id: "rem-missing-1".into(),
            agent_id: "sec-audit".into(),
            has_changes: true,
            diff_preview: "preview".into(),
            truncated: false,
            external_write: Some(RemoteExternalWrite {
                server_id: "google-sheets".into(),
                tool_name: "append_rows".into(),
                destination: "Safe Label".into(),
                action_label: "Append".into(),
                arguments: json!({ "values": [["a"]] }),
            }),
        };
        let err = queue_remote_diff_approval(&db, &server, &missing_target).unwrap_err();
        assert!(err.to_string().contains("spreadsheetId"));
    }

    #[tokio::test]
    async fn non_loopback_bind_fails_closed_without_tls_or_explicit_proxy_flags() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = Arc::new(NexusRuntime::at(paths, Arc::new(NoopEvents)).unwrap());
        let token = generate_remote_token();

        // Non-loopback hosts fail closed by default.
        for host in ["0.0.0.0", "192.168.1.50", "10.0.0.5", "::"] {
            let err = start_remote_worker_server(host, 0, token.clone(), Arc::clone(&rt))
                .await
                .unwrap_err();
            assert!(
                err.to_string().contains("Refusing to bind plaintext HTTP"),
                "host={host} err={err}"
            );
            // Passing only one of the two proxy flags still fails closed.
            let half = RemoteServeOptions {
                tls: None,
                bind_non_loopback: true,
                allow_insecure_remote_behind_proxy: false,
            };
            assert!(validate_remote_bind_policy(host, &half).is_err());
        }

        // Loopback passes by default.
        assert!(!validate_remote_bind_policy("127.0.0.1", &RemoteServeOptions::default()).unwrap());

        // Non-loopback passes only when BOTH proxy opt-in flags are set (or TLS cert+key provided).
        let proxy_ok = RemoteServeOptions {
            tls: None,
            bind_non_loopback: true,
            allow_insecure_remote_behind_proxy: true,
        };
        assert!(!validate_remote_bind_policy("0.0.0.0", &proxy_ok).unwrap());

        // Short/empty tokens are rejected.
        assert!(
            start_remote_worker_server("127.0.0.1", 0, "short".into(), Arc::clone(&rt))
                .await
                .is_err()
        );
    }

    #[test]
    fn remote_token_file_writes_0600_and_rejects_loose_permissions() {
        let dir = TempDir::new().unwrap();
        let tok = generate_remote_token();
        let saved = write_remote_token_file(dir.path(), &tok).unwrap();
        assert_eq!(read_remote_token_file(&saved).unwrap(), tok);
        assert!(remote_token_fingerprint(&tok).starts_with("sha256:"));
        assert!(!remote_token_fingerprint(&tok).contains(&tok));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777,
                0o600
            );
            std::fs::set_permissions(&saved, std::fs::Permissions::from_mode(0o644)).unwrap();
            let err = read_remote_token_file(&saved).unwrap_err();
            assert!(err.to_string().contains("0600"), "{err}");
        }
    }

    #[tokio::test]
    async fn remote_worker_enforces_conflict_body_limit_concurrency_ring_cap_and_emergency_stop() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = Arc::new(NexusRuntime::at(paths, Arc::new(NoopEvents)).unwrap());
        let token = generate_remote_token();

        // Build a custom state with tight limits (max 2 concurrent, max 3 events per run, max 2 retained finished).
        let state =
            RemoteWorkerState::with_limits(token.clone(), Arc::clone(&runtime), 2, 3, 4096, 2);
        let app = build_remote_worker_router(state.clone());
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let shutdown = CancellationToken::new();
        let shutdown_child = shutdown.child_token();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    shutdown_child.cancelled().await;
                })
                .await;
        });

        let base = format!("http://{addr}");
        let http = reqwest::Client::new();

        // 1. Oversized /v1/runs JSON payload -> 413 Payload Too Large.
        let oversized = json!({
            "agentId": "sec-audit-codex",
            "prompt": "a".repeat(REMOTE_RUN_BODY_LIMIT + 1024),
            "synthetic": true,
        });
        let resp_413 = http
            .post(format!("{base}/v1/runs"))
            .bearer_auth(&token)
            .json(&oversized)
            .send()
            .await
            .unwrap();
        assert_eq!(resp_413.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // 2. Duplicate run_id returns 409 Conflict without overwriting active run.
        let req1 = json!({
            "runId": "dup-run-1",
            "agentId": "sec-audit-codex",
            "prompt": "first run",
            "synthetic": true,
        });
        let r1 = http
            .post(format!("{base}/v1/runs"))
            .bearer_auth(&token)
            .json(&req1)
            .send()
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::ACCEPTED);

        let r_dup = http
            .post(format!("{base}/v1/runs"))
            .bearer_auth(&token)
            .json(&req1)
            .send()
            .await
            .unwrap();
        assert_eq!(r_dup.status(), StatusCode::CONFLICT);

        // 3. Concurrency cap (max 2): second run accepted, third run rejected with 429.
        let req2 = json!({
            "runId": "active-run-2",
            "agentId": "sec-audit-codex",
            "prompt": "second run",
            "synthetic": true,
        });
        let r2 = http
            .post(format!("{base}/v1/runs"))
            .bearer_auth(&token)
            .json(&req2)
            .send()
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::ACCEPTED);

        let req3 = json!({
            "runId": "excess-run-3",
            "agentId": "sec-audit-codex",
            "prompt": "third run",
            "synthetic": true,
        });
        let r3 = http
            .post(format!("{base}/v1/runs"))
            .bearer_auth(&token)
            .json(&req3)
            .send()
            .await
            .unwrap();
        assert_eq!(r3.status(), StatusCode::TOO_MANY_REQUESTS);

        // 4. Calling runtime.emergency_stop_all() cancels active remote runs immediately via unified coordinator!
        let gen_before = runtime.current_stop_generation();
        let _report = runtime.emergency_stop_all().unwrap();
        assert_eq!(runtime.current_stop_generation(), gen_before + 1);
        {
            let runs = state.runs.lock().unwrap();
            let rec1 = runs.get("dup-run-1").unwrap().lock().unwrap();
            assert!(
                rec1.done,
                "active remote run should be terminated by emergency_stop_all"
            );
            assert_eq!(rec1.status, "emergency_stopped");
        }

        // 5. dispatch_run_fenced rejects stale generation before hitting the network.
        let client = RemoteRuntimeClient::new(
            RemoteRuntimeConfig {
                id: "w1".into(),
                name: "W1".into(),
                url: base.clone(),
                ..Default::default()
            },
            Some(token.clone()),
            PrivacyConfig::default(),
        )
        .unwrap();
        let fenced_err = client
            .dispatch_run_fenced(
                &RemoteRunRequest {
                    run_id: Some("stale-gen-run".into()),
                    task_id: None,
                    agent_id: "sec-audit-codex".into(),
                    prompt: "should not dispatch".into(),
                    workspace_id: None,
                    workspace_access: WorkspaceAccess::ReadOnly,
                    synthetic: true,
                    timeout_secs: Some(10),
                },
                Some(runtime.stop_controller()),
                gen_before,
            )
            .await
            .unwrap_err();
        assert!(matches!(fenced_err, NexusError::EmergencyStopped(_)));

        // 6. Event ring buffer caps retained entries at `max_events` (3).
        let (tx, _rx) = broadcast::channel(16);
        let ring_rec = Arc::new(Mutex::new(RemoteRunRecord {
            agent_id: "a".into(),
            status: "running".into(),
            events: VecDeque::new(),
            events_bytes: 0,
            max_events: 3,
            max_event_bytes: 4096,
            done: false,
            finished_at: None,
            diff: None,
            cancel_token: CancellationToken::new(),
            tx,
        }));
        for i in 0..10 {
            push_run_event(
                &ring_rec,
                RemoteStreamEvent {
                    run_id: "ring-1".into(),
                    kind: "log".into(),
                    stream: Some("stdout".into()),
                    line: Some(format!("line-{i}")),
                    status: None,
                    exit_code: None,
                    ts: now_unix(),
                },
            );
        }
        {
            let guard = ring_rec.lock().unwrap();
            assert_eq!(guard.events.len(), 3);
            assert_eq!(
                guard.events.front().unwrap().line.as_deref(),
                Some("line-7")
            );
            assert_eq!(guard.events.back().unwrap().line.as_deref(), Some("line-9"));
        }

        shutdown.cancel();
    }
}
