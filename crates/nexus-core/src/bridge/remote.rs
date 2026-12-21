use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_core::Stream;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::NexusError;
use crate::config::{PrivacyConfig, RemoteRuntimeConfig, SandboxConfig};
use crate::db::Database;
use crate::domain::approval::{ApprovalRecord, NewApproval, RiskLevel};
use crate::domain::project::WorkspaceAccess;
use crate::governance::approvals::{
    build_approval_payload, classify_tool_approval, create_approval, queue_mcp_approval,
};
use crate::orchestrator::sandbox::{
    ContainerRegistry, ContainerSandboxRunner, SandboxRunSpec, detect_container_engine,
};
use crate::redact::{redact, sanitize_stream_line};
use crate::services::NexusRuntime;
use crate::storage::sqlite::now_unix;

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
    events: Vec<RemoteStreamEvent>,
    done: bool,
    diff: Option<RemoteDiffResponse>,
    cancel_token: CancellationToken,
    tx: broadcast::Sender<RemoteStreamEvent>,
}

#[derive(Clone)]
pub struct RemoteWorkerState {
    pub token: String,
    pub runtime: Arc<NexusRuntime>,
    pub container_registry: Arc<ContainerRegistry>,
    runs: Arc<Mutex<HashMap<String, Arc<Mutex<RemoteRunRecord>>>>>,
}

impl RemoteWorkerState {
    pub fn new(token: String, runtime: Arc<NexusRuntime>) -> Self {
        Self {
            token,
            runtime,
            container_registry: Arc::new(ContainerRegistry::new()),
            runs: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

#[derive(Clone)]
pub struct RemoteWorkerHandle {
    pub addr: SocketAddr,
    pub token: String,
    shutdown: CancellationToken,
}

impl std::fmt::Debug for RemoteWorkerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteWorkerHandle")
            .field("addr", &self.addr)
            .field("token", &self.masked_token())
            .finish()
    }
}

impl RemoteWorkerHandle {
    pub fn masked_token(&self) -> String {
        "nxr_••••••••".to_string()
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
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

    if provided == Some(expected) {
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
    guard.events.push(ev.clone());
    if ev.kind == "done" {
        guard.done = true;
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

    let run_id = req
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("remote-{}", now_unix()));
    let run_id = if req.synthetic {
        run_id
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
    let cancel_token = CancellationToken::new();

    let rec = Arc::new(Mutex::new(RemoteRunRecord {
        agent_id: req.agent_id.clone(),
        status: "running".into(),
        events: Vec::new(),
        done: false,
        diff: None,
        cancel_token: cancel_token.clone(),
        tx,
    }));

    {
        let mut runs = state.runs.lock().unwrap_or_else(|e| e.into_inner());
        if runs.contains_key(&run_id) {
            return Err(StatusCode::CONFLICT.into_response());
        }
        runs.insert(run_id.clone(), Arc::clone(&rec));
    }

    let run_id_bg = run_id.clone();
    let state_bg = state.clone();
    let rec_bg = Arc::clone(&rec);

    tokio::spawn(async move {
        execute_remote_run(state_bg, rec_bg, run_id_bg, req, prepared, cancel_token).await;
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
        let runner = ContainerSandboxRunner::with_registries(
            sandbox,
            None,
            Some(Arc::clone(&state.container_registry)),
        );
        let mut result = runner
            .run_in_sandbox(&spec, Some(cancel_token))
            .await
            .map_err(NexusError::from);
        if spec.workspace_access == WorkspaceAccess::Worktree
            && let Err(err) = state
                .runtime
                .finish_worker_tree(&run_id, &req.agent_id, !result.as_ref().is_ok_and(|r| r.ok))
                .await
        {
            result = Err(err);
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
        while let Ok(ev) = rx.recv().await {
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
    Router::new()
        .route("/health", get(remote_health))
        .route("/v1/runs", post(post_remote_run))
        .route("/v1/runs/{id}/stream", get(stream_remote_run))
        .route("/v1/runs/{id}/cancel", post(cancel_remote_run))
        .route("/v1/runs/{id}/diff", get(get_remote_diff))
        .with_state(state)
}

/// Starts the headless `nexus-server` worker HTTP/SSE listener on `host:port`.
pub async fn start_remote_worker_server(
    host: &str,
    port: u16,
    token: String,
    runtime: Arc<NexusRuntime>,
) -> Result<RemoteWorkerHandle, NexusError> {
    let listener = TcpListener::bind((host, port)).await?;
    let addr = listener.local_addr()?;
    let shutdown = CancellationToken::new();
    let shutdown_child = shutdown.child_token();

    let state = RemoteWorkerState::new(token.clone(), runtime);
    let app = build_remote_worker_router(state);

    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            shutdown_child.cancelled().await;
        });
        if let Err(err) = server.await {
            tracing::warn!(error = %redact(&err.to_string()), "remote worker server stopped");
        }
    });

    Ok(RemoteWorkerHandle {
        addr,
        token,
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
        match self.token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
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
                        message: format!(
                            "Invalid health payload: {}",
                            redact(&err.to_string())
                        ),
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
        self.check_policy()?;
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
    let safe_preview = redact(&diff.diff_preview).into_owned();
    let (server_id, tool_name, action_label, destination, payload_json) =
        if let Some(ref ext) = diff.external_write {
            let mut payload_val: Value =
                serde_json::from_str(&build_approval_payload(&ext.server_id, &ext.tool_name, &ext.arguments))
                    .unwrap_or_else(|_| json!({}));
            if let Some(obj) = payload_val.as_object_mut() {
                obj.insert("remoteServerId".into(), Value::String(server.id.clone()));
                obj.insert("remoteRunId".into(), Value::String(diff.run_id.clone()));
                obj.insert("diffPreview".into(), Value::String(safe_preview));
            }
            let (action_label, destination, _) =
                classify_tool_approval(&ext.server_id, &ext.tool_name, &ext.arguments);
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
                "remoteServerUrl": server.url,
                "remoteRunId": diff.run_id,
                "hasChanges": diff.has_changes,
                "truncated": diff.truncated,
                "diffPreview": safe_preview,
            });
            (
                "remote-runtime".into(),
                "apply_remote_diff".into(),
                format!("Apply diff from remote worker {}", server.name),
                format!("{} ({})", server.url, diff.run_id),
                serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into()),
            )
        };

    let input = NewApproval {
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
        Some(ext) => queue_mcp_approval(db, input, ext.arguments.clone(), None, false)?,
        None => create_approval(db, input)?,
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
        let cancel_events = client.stream_run(&dispatched2.run_id, |_| {}).await.unwrap();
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
}
