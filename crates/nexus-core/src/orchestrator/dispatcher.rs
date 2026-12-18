use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::config::{DEFAULT_GRACEFUL_SHUTDOWN_SECS, DEFAULT_MAX_LOG_BYTES_PER_RUN, NexusConfig};
use crate::domain::agent::ExternalAdapterKind;
#[cfg(test)]
use crate::domain::project::WorkspaceAccess;
use crate::domain::task::{
    AuditFinding, ExecutionPlan, PlannedSubTask, TaskLogEvent, TaskRunRecord, TaskStatus,
};
use crate::redact::sanitize_stream_line;
use crate::scheduler::{EventEmitter, RuntimeEvent};
use crate::storage::sqlite::now_unix;
use tokio_util::sync::CancellationToken;

use super::adapter::{
    AdapterOptions, ExternalAgentAdapter, ExternalTaskRequest, LIVE_LOG_CTX, LiveLogContext,
    SUPERVISOR, TASK_CANCEL_TOKEN, adapter_for,
};
use super::synthesizer::extract_structured_findings;

const MAX_IN_MEMORY_LOG_LINES: usize = 200;

pub type AdapterFactory =
    Arc<dyn Fn(ExternalAdapterKind) -> Box<dyn ExternalAgentAdapter + Send + Sync> + Send + Sync>;

pub fn default_adapter_factory() -> AdapterFactory {
    Arc::new(adapter_for)
}

/// Parses structured findings from JSON (`{"findings":[...]}` / `[...]`) or
/// Markdown tables (`| Severity | Finding | File | Recommendation |`).
pub fn parse_structured_findings(raw_output: &str, agent_id: &str) -> Vec<AuditFinding> {
    extract_structured_findings(raw_output, agent_id).findings
}

fn push_ring_line(log_lines: &mut Vec<String>, line: String) {
    if log_lines.len() >= MAX_IN_MEMORY_LOG_LINES {
        log_lines.remove(0);
    }
    log_lines.push(line);
}

fn emit_log(
    events: &dyn EventEmitter,
    log_lines: &mut Vec<String>,
    task_id: &str,
    run_id: &str,
    agent_id: &str,
    stream: &str,
    raw_line: &str,
) {
    let clean = sanitize_stream_line(raw_line);
    if clean.trim().is_empty() {
        return;
    }
    push_ring_line(log_lines, clean.clone());
    let ev = TaskLogEvent {
        task_id: task_id.to_string(),
        run_id: run_id.to_string(),
        agent_id: agent_id.to_string(),
        stream: stream.to_string(),
        line: clean,
        ts: now_unix(),
    };
    events.emit(RuntimeEvent::TaskLog(&ev));
}

use crate::governance::limits::EmergencyStopController;
struct SubtaskDispatchCtx {
    supervisor: Option<Arc<EmergencyStopController>>,
    task_id: String,
    workspace_path: String,
    factory: AdapterFactory,
    events: Arc<dyn EventEmitter>,
    cancel_flag: Arc<AtomicBool>,
    cancel_token: CancellationToken,
    semaphore: Arc<Semaphore>,
    run_logs_dir: Option<PathBuf>,
    config: Option<Arc<NexusConfig>>,
    synthetic: bool,
}

async fn run_one_subtask(
    run_idx: usize,
    sub: PlannedSubTask,
    ctx: SubtaskDispatchCtx,
) -> (TaskRunRecord, Vec<AuditFinding>) {
    let SubtaskDispatchCtx {
        supervisor,
        task_id,
        workspace_path,
        factory,
        events,
        cancel_flag,
        cancel_token,
        semaphore,
        run_logs_dir,
        config,
        synthetic,
    } = ctx;
    let run_id = format!("{task_id}-run-{}", run_idx + 1);
    let run_log_path = run_logs_dir.as_ref().map(|dir| dir.join(format!("{run_id}.log")));
    let run_log_path_str = run_log_path.as_ref().map(|p| p.display().to_string());
    let started_at = now_unix();
    let mut log_lines = Vec::new();

    if cancel_flag.load(Ordering::Relaxed) || cancel_token.is_cancelled() {
        emit_log(
            events.as_ref(),
            &mut log_lines,
            &task_id,
            &run_id,
            &sub.agent_id,
            "system",
            "Cancelled before execution started.",
        );
        return (
            TaskRunRecord {
                id: run_id,
                task_id,
                agent_id: sub.agent_id,
                adapter: Some(sub.adapter),
                status: TaskStatus::Cancelled,
                focus_area: sub.focus_area,
                started_at,
                completed_at: Some(now_unix()),
                exit_code: None,
                log_lines,
                log_path: run_log_path_str,
                parse_warning: None,
            },
            Vec::new(),
        );
    }

    let _permit = semaphore.acquire().await.ok();
    if cancel_flag.load(Ordering::Relaxed) || cancel_token.is_cancelled() {
        emit_log(
            events.as_ref(),
            &mut log_lines,
            &task_id,
            &run_id,
            &sub.agent_id,
            "system",
            "Cancelled while waiting for concurrency slot.",
        );
        return (
            TaskRunRecord {
                id: run_id,
                task_id,
                agent_id: sub.agent_id,
                adapter: Some(sub.adapter),
                status: TaskStatus::Cancelled,
                focus_area: sub.focus_area,
                started_at,
                completed_at: Some(now_unix()),
                exit_code: None,
                log_lines,
                log_path: run_log_path_str,
                parse_warning: None,
            },
            Vec::new(),
        );
    }

    emit_log(
        events.as_ref(),
        &mut log_lines,
        &task_id,
        &run_id,
        &sub.agent_id,
        "system",
        &format!(
            "Dispatching {} ({}) · access={} · focus={}",
            sub.agent_id,
            sub.adapter.as_str(),
            sub.workspace_access.as_str(),
            sub.focus_area
        ),
    );

    let contract_prompt = format!(
        "{}\n\nOutput strictly as JSON matching {{\"findings\":[{{\"severity\":\"Critical|High|Medium|Low\",\"finding\":\"...\",\"file\":\"...\",\"recommendation\":\"...\"}}]}} or a Markdown table `| Severity | Finding | File | Recommendation |`.",
        sub.prompt
    );

    let adapter = factory(sub.adapter);
    let adapter_cfg = config
        .as_deref()
        .and_then(|c| c.adapter_config(sub.adapter.as_str()));
    let max_log_bytes = config
        .as_deref()
        .map(|c| c.runtime.max_log_bytes_per_run)
        .unwrap_or(DEFAULT_MAX_LOG_BYTES_PER_RUN);
    let opts = AdapterOptions {
        executable_override: sub
            .executable_path
            .clone()
            .or_else(|| adapter_cfg.and_then(|c| c.executable_path.clone())),
        extra_args: adapter_cfg
            .map(|c| c.extra_args.clone())
            .unwrap_or_default(),
        args_template: adapter_cfg
            .map(|c| c.args_template.clone())
            .unwrap_or_default(),
        graceful_shutdown_secs: adapter_cfg
            .map(|c| c.graceful_shutdown_secs)
            .unwrap_or(DEFAULT_GRACEFUL_SHUTDOWN_SECS),
        max_log_bytes,
        env_allowlist: adapter_cfg
            .map(|c| c.env_allowlist.clone())
            .unwrap_or_default(),
        run_id: Some(run_id.clone()),
        run_log_path: run_log_path.clone(),
        timeout_secs_override: None,
        synthetic,
    };
    let req = ExternalTaskRequest {
        prompt: contract_prompt,
        workspace_path,
        workspace_access: sub.workspace_access,
        timeout_mins: sub.timeout_mins.max(1),
        brain_context: None,
        synthetic,
    };

    let ring_buffer = Arc::new(Mutex::new(VecDeque::new()));
    let streamed_flag = Arc::new(AtomicBool::new(false));
    let live_ctx = LiveLogContext {
        task_id: task_id.clone(),
        run_id: run_id.clone(),
        agent_id: sub.agent_id.clone(),
        events: events.clone(),
        ring_buffer: ring_buffer.clone(),
        streamed: streamed_flag.clone(),
    };

    let exec_res = SUPERVISOR
        .scope(
            supervisor,
            LIVE_LOG_CTX.scope(
                Some(live_ctx),
                TASK_CANCEL_TOKEN.scope(
                    Some(cancel_token.clone()),
                    adapter.execute_task(&req, &opts),
                ),
            ),
        )
        .await;

    if streamed_flag.load(Ordering::Acquire) {
        let guard = ring_buffer.lock().unwrap_or_else(|e| e.into_inner());
        for line in guard.iter() {
            push_ring_line(&mut log_lines, line.clone());
        }
    }

    match exec_res {
        Ok(res) => {
            if !streamed_flag.load(Ordering::Acquire) {
                for line in res.stdout.lines().filter(|l| !l.trim().is_empty()) {
                    emit_log(
                        events.as_ref(),
                        &mut log_lines,
                        &task_id,
                        &run_id,
                        &sub.agent_id,
                        "stdout",
                        line,
                    );
                }
                for line in res.stderr.lines().filter(|l| !l.trim().is_empty()) {
                    emit_log(
                        events.as_ref(),
                        &mut log_lines,
                        &task_id,
                        &run_id,
                        &sub.agent_id,
                        "stderr",
                        line,
                    );
                }
            }
            if res.cancelled || cancel_flag.load(Ordering::Relaxed) || cancel_token.is_cancelled() {
                emit_log(
                    events.as_ref(),
                    &mut log_lines,
                    &task_id,
                    &run_id,
                    &sub.agent_id,
                    "system",
                    "Run cancelled and process tree terminated.",
                );
                return (
                    TaskRunRecord {
                        id: run_id,
                        task_id,
                        agent_id: sub.agent_id,
                        adapter: Some(sub.adapter),
                        status: TaskStatus::Cancelled,
                        focus_area: sub.focus_area,
                        started_at,
                        completed_at: Some(now_unix()),
                        exit_code: res.exit_code,
                        log_lines,
                        log_path: res.log_path.or(run_log_path_str),
                        parse_warning: None,
                    },
                    Vec::new(),
                );
            }
            if res.timed_out {
                emit_log(
                    events.as_ref(),
                    &mut log_lines,
                    &task_id,
                    &run_id,
                    &sub.agent_id,
                    "system",
                    "Run timed out and process tree was terminated.",
                );
            }

            let extracted = if res.ok {
                extract_structured_findings(&res.stdout, &sub.agent_id)
            } else {
                super::synthesizer::ExtractionResult {
                    findings: Vec::new(),
                    strategy: "none".into(),
                    warning: None,
                }
            };
            let status = if res.ok {
                TaskStatus::Done
            } else {
                TaskStatus::Failed
            };
            (
                TaskRunRecord {
                    id: run_id,
                    task_id,
                    agent_id: sub.agent_id,
                    adapter: Some(sub.adapter),
                    status,
                    focus_area: sub.focus_area,
                    started_at,
                    completed_at: Some(now_unix()),
                    exit_code: res.exit_code,
                    log_lines,
                    log_path: res.log_path.or(run_log_path_str),
                    parse_warning: extracted.warning,
                },
                extracted.findings,
            )
        }
        Err(err) => {
            emit_log(
                events.as_ref(),
                &mut log_lines,
                &task_id,
                &run_id,
                &sub.agent_id,
                "stderr",
                &err.to_string(),
            );
            let status = if cancel_flag.load(Ordering::Relaxed) || cancel_token.is_cancelled() {
                TaskStatus::Cancelled
            } else {
                TaskStatus::Failed
            };
            (
                TaskRunRecord {
                    id: run_id,
                    task_id,
                    agent_id: sub.agent_id,
                    adapter: Some(sub.adapter),
                    status,
                    focus_area: sub.focus_area,
                    started_at,
                    completed_at: Some(now_unix()),
                    exit_code: None,
                    log_lines,
                    log_path: run_log_path_str,
                    parse_warning: None,
                },
                Vec::new(),
            )
        }
    }
}

/// Concurrently dispatches all sub-tasks in `plan` via `tokio::task::JoinSet`,
/// streaming redacted logs to `events` and enforcing concurrency & cancellation.
pub async fn dispatch_plan(
    task_id: &str,
    plan: &ExecutionPlan,
    factory: AdapterFactory,
    events: Arc<dyn EventEmitter>,
    cancel_flag: Arc<AtomicBool>,
    synthetic: bool,
) -> Vec<(TaskRunRecord, Vec<AuditFinding>)> {
    dispatch_plan_with_token(
        task_id,
        plan,
        factory,
        events,
        cancel_flag,
        CancellationToken::new(),
        synthetic,
    )
    .await
}

pub async fn dispatch_plan_with_token(
    task_id: &str,
    plan: &ExecutionPlan,
    factory: AdapterFactory,
    events: Arc<dyn EventEmitter>,
    cancel_flag: Arc<AtomicBool>,
    cancel_token: CancellationToken,
    synthetic: bool,
) -> Vec<(TaskRunRecord, Vec<AuditFinding>)> {
    dispatch_supervised_with_config(
        task_id,
        plan,
        factory,
        events,
        cancel_flag,
        (cancel_token, None),
        None,
        None,
        synthetic,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_supervised_with_config(
    task_id: &str,
    plan: &ExecutionPlan,
    factory: AdapterFactory,
    events: Arc<dyn EventEmitter>,
    cancel_flag: Arc<AtomicBool>,
    controls: (CancellationToken, Option<Arc<EmergencyStopController>>),
    run_logs_dir: Option<PathBuf>,
    config: Option<Arc<NexusConfig>>,
    synthetic: bool,
) -> Vec<(TaskRunRecord, Vec<AuditFinding>)> {
    let (cancel_token, supervisor) = controls;
    let max_conc = plan
        .sub_tasks
        .iter()
        .map(|s| s.max_concurrent_runs as usize)
        .sum::<usize>()
        .max(1);
    let semaphore = Arc::new(Semaphore::new(max_conc));
    let mut set = JoinSet::new();

    for (idx, sub) in plan.sub_tasks.iter().cloned().enumerate() {
        let ctx = SubtaskDispatchCtx {
            supervisor: supervisor.clone(),
            task_id: task_id.to_string(),
            workspace_path: plan.workspace_path.clone(),
            factory: factory.clone(),
            events: events.clone(),
            cancel_flag: cancel_flag.clone(),
            cancel_token: cancel_token.clone(),
            semaphore: semaphore.clone(),
            run_logs_dir: run_logs_dir.clone(),
            config: config.clone(),
            synthetic,
        };
        set.spawn(async move { run_one_subtask(idx, sub, ctx).await });
    }

    let mut results = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(pair) = joined {
            results.push(pair);
        }
    }
    results.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestrator::adapter::{
        AdapterConnectionTestResult, AdapterDetectionResult, BoxFuture, ExternalTaskResult,
        SandboxValidationResult,
    };
    use crate::orchestrator::isolation::OrchestratorError;
    use std::sync::Mutex;
    use tempfile::TempDir;

    struct MockAdapter(ExternalAdapterKind);

    impl ExternalAgentAdapter for MockAdapter {
        fn kind(&self) -> ExternalAdapterKind {
            self.0
        }
        fn detect_installation<'a>(
            &'a self,
            _opts: &'a AdapterOptions,
        ) -> BoxFuture<'a, Result<AdapterDetectionResult, OrchestratorError>> {
            Box::pin(async { unreachable!() })
        }
        fn test_connection<'a>(
            &'a self,
            _opts: &'a AdapterOptions,
        ) -> BoxFuture<'a, Result<AdapterConnectionTestResult, OrchestratorError>> {
            Box::pin(async { unreachable!() })
        }
        fn run_sandbox_validation<'a>(
            &'a self,
            _ws: Option<&'a str>,
            _access: WorkspaceAccess,
            _opts: &'a AdapterOptions,
        ) -> BoxFuture<'a, Result<SandboxValidationResult, OrchestratorError>> {
            Box::pin(async { unreachable!() })
        }
        fn execute_task<'a>(
            &'a self,
            _req: &'a ExternalTaskRequest,
            _opts: &'a AdapterOptions,
        ) -> BoxFuture<'a, Result<ExternalTaskResult, OrchestratorError>> {
            let kind = self.0;
            Box::pin(async move {
                let stdout = match kind {
                    ExternalAdapterKind::Codex => {
                        "leaked key sk-proj-secret123456\n{\"findings\":[{\"severity\":\"High\",\"finding\":\"Missing CSRF check\",\"file\":\"src/auth.rs\",\"recommendation\":\"Validate CSRF token\"}]}"
                    }
                    ExternalAdapterKind::ClaudeCode => {
                        "gemini key AIzaSySecretKey123456\n| Severity | Finding | File | Recommendation |\n| --- | --- | --- | --- |\n| Critical | Missing CSRF check | src/auth.rs | Require double-submit cookie |"
                    }
                    ExternalAdapterKind::Antigravity => {
                        "{\"findings\":[{\"severity\":\"Low\",\"finding\":\"Debug header\",\"file\":\"src/http.rs\",\"recommendation\":\"Strip X-Debug\"}]}"
                    }
                };
                Ok(ExternalTaskResult {
                    adapter: kind,
                    ok: true,
                    exit_code: Some(0),
                    stdout: stdout.into(),
                    stderr: String::new(),
                    duration_ms: 5,
                    synthetic: true,
                    timed_out: false,
                    cancelled: false,
                    log_truncated: false,
                    log_path: None,
                })
            })
        }
    }

    #[derive(Default)]
    struct CaptureEvents(Mutex<Vec<String>>);
    impl EventEmitter for CaptureEvents {
        fn emit(&self, event: RuntimeEvent<'_>) {
            if let RuntimeEvent::TaskLog(log) = event {
                self.0.lock().unwrap().push(log.line.clone());
            }
        }
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn dispatches_parallel_runs_and_redacts_streamed_logs() {
        let dir = TempDir::new().unwrap();
        let plan = ExecutionPlan {
            goal_prompt: "Audit Proovexa".into(),
            title: "Audit".into(),
            project_id: Some("proovexa".into()),
            project_name: "Proovexa".into(),
            workspace_path: dir.path().display().to_string(),
            workspace_access: WorkspaceAccess::ReadOnly,
            export_to_sheets: true,
            model_used: "mock".into(),
            brain_sources: vec![],
            sub_tasks: vec![
                PlannedSubTask {
                    agent_id: "codex-a".into(),
                    adapter: ExternalAdapterKind::Codex,
                    focus_area: "Auth".into(),
                    prompt: "Audit".into(),
                    workspace_access: WorkspaceAccess::ReadOnly,
                    timeout_mins: 30,
                    max_concurrent_runs: 1,
                    executable_path: None,
                },
                PlannedSubTask {
                    agent_id: "claude-b".into(),
                    adapter: ExternalAdapterKind::ClaudeCode,
                    focus_area: "Routes".into(),
                    prompt: "Audit".into(),
                    workspace_access: WorkspaceAccess::ReadOnly,
                    timeout_mins: 30,
                    max_concurrent_runs: 1,
                    executable_path: None,
                },
            ],
        };

        let factory: AdapterFactory = Arc::new(|kind| Box::new(MockAdapter(kind)));
        let events = Arc::new(CaptureEvents::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let results = dispatch_plan("task-1", &plan, factory, events.clone(), cancel, true).await;

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].0.status, TaskStatus::Done);
        assert_eq!(results[1].0.status, TaskStatus::Done);
        assert_eq!(results[0].1.len(), 1);
        assert_eq!(results[1].1.len(), 1);

        let streamed = events.0.lock().unwrap();
        assert!(!streamed.is_empty());
        for line in streamed.iter() {
            assert!(!line.contains("sk-proj-secret"), "leaked secret: {line}");
            assert!(!line.contains("AIzaSySecret"), "leaked secret: {line}");
        }
        assert!(streamed.iter().any(|l| l.contains("[REDACTED]")));
    }
}
