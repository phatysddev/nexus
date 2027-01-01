use std::fs;
use std::net::SocketAddr;
use std::path::Path as FsPath;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tower_http::timeout::TimeoutLayer;

use crate::db::Database;
use crate::domain::approval::{NewApproval, RiskLevel};
use crate::domain::task::{TaskLogEvent, TaskStatus};
use crate::governance::approvals::{
    build_approval_payload, cancel_executing_approvals_for_emergency_stop, classify_tool_approval,
    queue_mcp_approval,
};
use crate::governance::limits::EmergencyStopReport;
use crate::redact::redact;
use crate::scheduler::{EventEmitter, RuntimeEvent, record_activity};
use crate::storage::safe_fs;
use crate::storage::sqlite::now_unix;

pub const BRIDGE_INFO_FILE: &str = "bridge.json";
const BRIDGE_CONTROL_BODY_LIMIT: usize = 64 * 1024;
const BRIDGE_PROGRESS_BODY_LIMIT: usize = 256 * 1024;
const BRIDGE_ARTIFACT_BODY_LIMIT: usize = 2 * 1024 * 1024;
const BRIDGE_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub type EmergencyStopHandler =
    Arc<dyn Fn() -> Result<EmergencyStopReport, crate::NexusError> + Send + Sync>;

#[derive(Clone)]
pub struct BridgeState {
    pub token: String,
    pub db: Arc<Mutex<Database>>,
    pub artifacts_dir: PathBuf,
    pub events: Arc<dyn EventEmitter>,
    pub on_emergency_stop: Option<EmergencyStopHandler>,
}

/// Handle to a running localhost-only (`127.0.0.1`) Axum bridge server.
#[derive(Clone)]
pub struct BridgeHandle {
    pub addr: SocketAddr,
    pub token: String,
    shutdown: CancellationToken,
}

impl std::fmt::Debug for BridgeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeHandle")
            .field("addr", &self.addr)
            .field("token", &self.masked_token())
            .finish()
    }
}

impl BridgeHandle {
    pub fn masked_token(&self) -> String {
        "nxb_••••••••".to_string()
    }

    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeProgressInput {
    pub agent_id: String,
    pub line: String,
    pub stream: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeExternalWrite {
    pub server_id: String,
    pub tool_name: String,
    pub destination: String,
    pub action_label: String,
    pub arguments: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeArtifactInput {
    pub agent_id: String,
    pub title: String,
    pub content: String,
    pub external_write: Option<BridgeExternalWrite>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeArtifactResponse {
    pub ok: bool,
    pub artifact_path: String,
    pub approval_id: Option<i64>,
}

pub fn generate_bearer_token() -> String {
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(4 + bytes.len() * 2);
    out.push_str("nxb_");
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn authorize(headers: &HeaderMap, expected: &str) -> Result<(), Response> {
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
            Json(json!({ "error": "unauthorized: valid bearer token required" })),
        )
            .into_response())
    }
}

async fn health(
    State(state): State<BridgeState>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    authorize(&headers, &state.token)?;
    Ok(Json(json!({
        "status": "ok",
        "service": "nexus-bridge",
        "version": crate::VERSION,
        "bind": "127.0.0.1"
    })))
}

async fn assigned_tasks(
    State(state): State<BridgeState>,
    headers: HeaderMap,
) -> Result<Json<Value>, Response> {
    authorize(&headers, &state.token)?;
    let tasks = {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_tasks().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": redact(&e.to_string()) })),
            )
                .into_response()
        })?
    };
    let active: Vec<_> = tasks
        .into_iter()
        .filter(|t| matches!(t.status, TaskStatus::Todo | TaskStatus::InProgress))
        .collect();
    Ok(Json(json!({ "tasks": active })))
}

async fn post_progress(
    State(state): State<BridgeState>,
    Path(task_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<BridgeProgressInput>,
) -> Result<Json<Value>, Response> {
    authorize(&headers, &state.token)?;
    if body.agent_id.trim().is_empty() || body.line.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "agentId and line are required" })),
        )
            .into_response());
    }

    let ev = TaskLogEvent {
        task_id: task_id.clone(),
        run_id: format!("{task_id}-bridge"),
        agent_id: body.agent_id.trim().to_string(),
        stream: body.stream.unwrap_or_else(|| "stdout".into()),
        line: redact(body.line.trim()).into_owned(),
        ts: now_unix(),
    };
    state.events.emit(RuntimeEvent::TaskLog(&ev));

    Ok(Json(json!({ "ok": true, "taskId": task_id, "ts": ev.ts })))
}

async fn post_artifact(
    State(state): State<BridgeState>,
    Path(task_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<BridgeArtifactInput>,
) -> Result<Json<BridgeArtifactResponse>, Response> {
    authorize(&headers, &state.token)?;
    if body.agent_id.trim().is_empty() || body.title.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "agentId and title are required" })),
        )
            .into_response());
    }

    let safe_task: String = task_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dir = state.artifacts_dir.join("bridge");
    fs::create_dir_all(&dir).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": redact(&e.to_string()) })),
        )
            .into_response()
    })?;
    let file_path = dir.join(format!("{safe_task}-{}.md", now_unix()));
    let content = format!(
        "# {}\n\n- **Agent:** {}\n\n{}\n",
        redact(&body.title),
        redact(&body.agent_id),
        redact(&body.content)
    );
    fs::write(&file_path, content).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": redact(&e.to_string()) })),
        )
            .into_response()
    })?;

    let mut approval_id = None;
    if let Some(ext) = body.external_write {
        let payload_json = build_approval_payload(&ext.server_id, &ext.tool_name, &ext.arguments);
        let (action_label, destination, _) =
            classify_tool_approval(&ext.server_id, &ext.tool_name, &ext.arguments);
        let rec = {
            let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
            let project_id = db
                .get_task(&task_id)
                .map_err(|err| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": redact(&err.to_string()) })),
                    )
                        .into_response()
                })?
                .and_then(|task| task.project_id);
            queue_mcp_approval(
                &db,
                NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: Some("Remote worker".into()),
                    run_id: task_id,
                    agent_id: body.agent_id,
                    project_name: "Axum Bridge".into(),
                    server_id: ext.server_id,
                    tool_name: ext.tool_name,
                    action_label,
                    destination,
                    risk_level: RiskLevel::High,
                    payload_json,
                },
                ext.arguments,
                project_id,
                false,
            )
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": redact(&e.to_string()) })),
                )
                    .into_response()
            })?
        };
        approval_id = Some(rec.id);
        state.events.emit(RuntimeEvent::ApprovalCreated(&rec));
        state.events.emit(RuntimeEvent::ActivityUpdated);
    }

    Ok(Json(BridgeArtifactResponse {
        ok: true,
        artifact_path: file_path.display().to_string(),
        approval_id,
    }))
}

async fn post_emergency_stop(
    State(state): State<BridgeState>,
    headers: HeaderMap,
) -> Result<Json<EmergencyStopReport>, Response> {
    authorize(&headers, &state.token)?;
    if let Some(ref handler) = state.on_emergency_stop {
        let report = handler().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": redact(&e.to_string()) })),
            )
                .into_response()
        })?;
        return Ok(Json(report));
    }

    let now = now_unix();
    let mut cancelled_tasks = 0usize;
    let mut updated_tasks = Vec::new();
    {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = db.cancel_in_progress_runs_for_emergency_stop(now);
        let _ = cancel_executing_approvals_for_emergency_stop(&db, now);
        let _ = db.interrupt_trees();
        let tasks = db.list_tasks().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": redact(&e.to_string()) })),
            )
                .into_response()
        })?;
        for task in tasks {
            if task.status == TaskStatus::InProgress
                && let Ok(Some(updated)) = db.update_task_status(
                    &task.id,
                    TaskStatus::Cancelled,
                    Some(now),
                    Some("Interrupted via local bridge Emergency Stop."),
                )
            {
                cancelled_tasks += 1;
                updated_tasks.push(updated);
            }
        }
        let detail =
            format!("Bridge Emergency Stop triggered: cancelled {cancelled_tasks} task(s).");
        let _ = record_activity(
            &db,
            "emergency_stop",
            "nexus-bridge",
            "Global Emergency Stop",
            &detail,
            "cancelled",
        );
    }

    for t in &updated_tasks {
        state.events.emit(RuntimeEvent::TaskUpdated(t));
    }
    let report = EmergencyStopReport {
        cancelled_tasks,
        killed_processes: 0,
        ts: now,
        message: format!(
            "Emergency Stop executed via bridge: cancelled {cancelled_tasks} active task(s)."
        ),
    };
    state.events.emit(RuntimeEvent::EmergencyStopped(&report));
    state.events.emit(RuntimeEvent::ActivityUpdated);
    Ok(Json(report))
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeConnectionInfo {
    addr: String,
    token: String,
}

pub fn write_bridge_info(config_dir: &FsPath, addr: &str, token: &str) {
    let path = config_dir.join(BRIDGE_INFO_FILE);
    let payload = json!({ "addr": addr, "token": token });
    let Ok(mut bytes) = serde_json::to_vec_pretty(&payload) else {
        return;
    };
    bytes.push(b'\n');
    // Atomic 0600 writer: exclusive temp file (O_CREAT|O_EXCL, mode 0o600 on Unix) + fsync + atomic rename.
    // Replaces any pre-existing loosely-permissioned file with a strict 0600 inode.
    if let Err(err) =
        safe_fs::mkdir(config_dir).and_then(|()| safe_fs::write(config_dir, &path, &bytes))
    {
        tracing::warn!(
            path = %redact(&path.display().to_string()),
            error = %redact(&err.to_string()),
            "failed to write bridge.json atomically with private permissions"
        );
    }
}

pub fn remove_bridge_info(config_dir: &FsPath) {
    let path = config_dir.join(BRIDGE_INFO_FILE);
    let _ = safe_fs::remove(config_dir, &path);
}

/// Attempts to notify a running local Axum bridge (discovered via `<config_dir>/bridge.json`)
/// to execute an emergency stop. Returns `None` if no bridge is reachable.
pub async fn notify_running_bridge_emergency_stop(
    config_dir: &FsPath,
) -> Option<EmergencyStopReport> {
    let path = config_dir.join(BRIDGE_INFO_FILE);
    let raw = safe_fs::text(config_dir, &path).ok()?;
    let info: BridgeConnectionInfo = serde_json::from_str(&raw).ok()?;
    if info.addr.trim().is_empty() || info.token.trim().is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()?;
    let url = format!("http://{}/v1/emergency-stop", info.addr.trim());
    let resp = client
        .post(url)
        .bearer_auth(info.token.trim())
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<EmergencyStopReport>().await.ok()
}

pub fn build_bridge_router(state: BridgeState) -> Router {
    let control_routes = Router::new()
        .route("/health", get(health))
        .route("/v1/tasks/assigned", get(assigned_tasks))
        .route("/v1/emergency-stop", post(post_emergency_stop))
        .layer(DefaultBodyLimit::max(BRIDGE_CONTROL_BODY_LIMIT));

    let progress_routes = Router::new()
        .route("/v1/tasks/{id}/progress", post(post_progress))
        .layer(DefaultBodyLimit::max(BRIDGE_PROGRESS_BODY_LIMIT));

    let artifact_routes = Router::new()
        .route("/v1/tasks/{id}/artifacts", post(post_artifact))
        .layer(DefaultBodyLimit::max(BRIDGE_ARTIFACT_BODY_LIMIT));

    control_routes
        .merge(progress_routes)
        .merge(artifact_routes)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            BRIDGE_REQUEST_TIMEOUT,
        ))
        .with_state(state)
}

/// Starts the localhost-only (`127.0.0.1`) Axum bridge server on `port` (`0` = ephemeral).
pub async fn start_bridge_server(
    port: u16,
    db: Arc<Mutex<Database>>,
    artifacts_dir: PathBuf,
    events: Arc<dyn EventEmitter>,
) -> std::io::Result<BridgeHandle> {
    start_bridge_server_with_stop(port, db, artifacts_dir, events, None).await
}

/// Starts the localhost-only (`127.0.0.1`) Axum bridge server with an optional
/// runtime emergency-stop handler.
pub async fn start_bridge_server_with_stop(
    port: u16,
    db: Arc<Mutex<Database>>,
    artifacts_dir: PathBuf,
    events: Arc<dyn EventEmitter>,
    on_emergency_stop: Option<EmergencyStopHandler>,
) -> std::io::Result<BridgeHandle> {
    let bind_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(bind_addr).await?;
    let local_addr = listener.local_addr()?;
    let token = generate_bearer_token();
    let shutdown = CancellationToken::new();

    let router = build_bridge_router(BridgeState {
        token: token.clone(),
        db,
        artifacts_dir,
        events,
        on_emergency_stop,
    });

    let signal = shutdown.clone();
    tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            signal.cancelled().await;
        });
        if let Err(err) = server.await {
            tracing::warn!(error = %redact(&err.to_string()), "axum bridge stopped with error");
        }
    });

    Ok(BridgeHandle {
        addr: local_addr,
        token,
        shutdown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct NoopEvents;
    impl EventEmitter for NoopEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn rejects_unauthorized_and_accepts_valid_bearer_token() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let handle = start_bridge_server(
            0,
            db.clone(),
            dir.path().to_path_buf(),
            Arc::new(NoopEvents),
        )
        .await
        .unwrap();

        assert_eq!(
            handle.addr.ip(),
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
        );
        let base = format!("http://{}", handle.addr);
        let client = reqwest::Client::new();

        let unauth = client.get(format!("{base}/health")).send().await.unwrap();
        assert_eq!(unauth.status().as_u16(), 401);

        let wrong = client
            .get(format!("{base}/v1/tasks/assigned"))
            .bearer_auth("wrong-token")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 401);

        let ok_health = client
            .get(format!("{base}/health"))
            .bearer_auth(&handle.token)
            .send()
            .await
            .unwrap();
        assert_eq!(ok_health.status().as_u16(), 200);

        let artifact_req = json!({
            "agentId": "antigravity",
            "title": "Audit Summary",
            "content": "Findings with secret sk-secretkey12345",
            "externalWrite": {
                "serverId": "google-sheets",
                "toolName": "append_rows",
                "destination": "Google Sheets · Proovexa",
                "actionLabel": "Export bridge findings",
                "arguments": { "values": [["High", "Sample"]] }
            }
        });
        let ok_artifact = client
            .post(format!("{base}/v1/tasks/task-99/artifacts"))
            .bearer_auth(&handle.token)
            .json(&artifact_req)
            .send()
            .await
            .unwrap();
        assert_eq!(ok_artifact.status().as_u16(), 200);

        let approvals =
            crate::governance::approvals::list_approvals(&db.lock().unwrap(), Some("pending"))
                .unwrap();
        assert_eq!(approvals.len(), 1);
        assert_eq!(approvals[0].risk_level, RiskLevel::High);

        // Unauthorized emergency-stop rejected; authorized succeeds
        let unauth_stop = client
            .post(format!("{base}/v1/emergency-stop"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth_stop.status().as_u16(), 401);

        let ok_stop = client
            .post(format!("{base}/v1/emergency-stop"))
            .bearer_auth(&handle.token)
            .send()
            .await
            .unwrap();
        assert_eq!(ok_stop.status().as_u16(), 200);
        let report: EmergencyStopReport = ok_stop.json().await.unwrap();
        assert!(report.message.contains("Emergency Stop"));

        // Oversized progress body rejected with 413 Payload Too Large.
        let huge = json!({
            "agentId": "antigravity",
            "line": "x".repeat(BRIDGE_PROGRESS_BODY_LIMIT + 1024),
        });
        let too_big = client
            .post(format!("{base}/v1/tasks/task-99/progress"))
            .bearer_auth(&handle.token)
            .json(&huge)
            .send()
            .await
            .unwrap();
        assert_eq!(too_big.status().as_u16(), 413);

        handle.shutdown();
    }

    #[test]
    fn write_bridge_info_tightens_existing_loose_file_to_0600_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(BRIDGE_INFO_FILE);
        fs::write(&path, "old-loose-content").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }

        write_bridge_info(dir.path(), "127.0.0.1:41234", "nxb_testtoken1234567890");
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("127.0.0.1:41234"));
        assert!(saved.contains("nxb_testtoken1234567890"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn constant_time_bearer_eq_matches_exact_only() {
        assert!(super::super::constant_time_bearer_eq(
            "nxb_abc123",
            "nxb_abc123"
        ));
        assert!(!super::super::constant_time_bearer_eq(
            "nxb_abc123",
            "nxb_abc124"
        ));
        assert!(!super::super::constant_time_bearer_eq(
            "nxb_abc123",
            "nxb_abc1234"
        ));
        assert!(!super::super::constant_time_bearer_eq("", ""));
        assert!(!super::super::constant_time_bearer_eq("abc", ""));
    }
}
