use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::domain::agent::ExternalAdapterKind;
#[cfg(test)]
use crate::domain::project::WorkspaceAccess;
use crate::domain::task::{
    AuditFinding, ExecutionPlan, PlannedSubTask, TaskLogEvent, TaskRunRecord, TaskStatus,
};
use crate::redact::redact;
use crate::scheduler::{EventEmitter, RuntimeEvent};
use crate::storage::sqlite::now_unix;
use tokio_util::sync::CancellationToken;

use super::adapter::{AdapterOptions, ExternalAgentAdapter, ExternalTaskRequest, adapter_for};

pub type AdapterFactory =
    Arc<dyn Fn(ExternalAdapterKind) -> Box<dyn ExternalAgentAdapter + Send + Sync> + Send + Sync>;

pub fn default_adapter_factory() -> AdapterFactory {
    Arc::new(adapter_for)
}

#[derive(Deserialize)]
struct RawFindingPayload {
    #[serde(default)]
    findings: Vec<RawFindingItem>,
}

#[derive(Deserialize)]
struct RawFindingItem {
    #[serde(default = "default_severity")]
    severity: String,
    finding: String,
    #[serde(default = "default_file")]
    file: String,
    #[serde(default)]
    recommendation: String,
}

fn default_severity() -> String {
    "Medium".into()
}

fn default_file() -> String {
    "workspace".into()
}

/// Parses structured findings from JSON (`{"findings":[...]}` / `[...]`) or
/// Markdown tables (`| Severity | Finding | File | Recommendation |`).
pub fn parse_structured_findings(raw_output: &str, agent_id: &str) -> Vec<AuditFinding> {
    let clean = redact(raw_output);
    if let Some(json_findings) = try_parse_json_findings(&clean, agent_id)
        && !json_findings.is_empty()
    {
        return json_findings;
    }
    try_parse_markdown_table(&clean, agent_id)
}

fn try_parse_json_findings(text: &str, agent_id: &str) -> Option<Vec<AuditFinding>> {
    if let Some(start) = text.find('{')
        && let Some(end) = text.rfind('}')
        && end >= start
        && let Ok(parsed) = serde_json::from_str::<RawFindingPayload>(&text[start..=end])
    {
        return Some(
            parsed
                .findings
                .into_iter()
                .map(|f| AuditFinding {
                    severity: f.severity,
                    finding: f.finding,
                    file: f.file,
                    recommendation: f.recommendation,
                    reported_by: vec![agent_id.to_string()],
                })
                .collect(),
        );
    }
    if let Some(start) = text.find('[')
        && let Some(end) = text.rfind(']')
        && end >= start
        && let Ok(items) = serde_json::from_str::<Vec<RawFindingItem>>(&text[start..=end])
    {
        return Some(
            items
                .into_iter()
                .map(|f| AuditFinding {
                    severity: f.severity,
                    finding: f.finding,
                    file: f.file,
                    recommendation: f.recommendation,
                    reported_by: vec![agent_id.to_string()],
                })
                .collect(),
        );
    }
    None
}

fn try_parse_markdown_table(text: &str, agent_id: &str) -> Vec<AuditFinding> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cols.len() < 4 {
            continue;
        }
        if cols[0].eq_ignore_ascii_case("severity") || cols[0].chars().all(|c| c == '-' || c == ':')
        {
            continue;
        }
        if cols[1].is_empty() {
            continue;
        }
        out.push(AuditFinding {
            severity: cols[0].to_string(),
            finding: cols[1].to_string(),
            file: cols[2].to_string(),
            recommendation: cols[3].to_string(),
            reported_by: vec![agent_id.to_string()],
        });
    }
    out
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
    let clean = redact(raw_line).into_owned();
    log_lines.push(clean.clone());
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
        synthetic,
    } = ctx;
    let run_id = format!("{task_id}-run-{}", run_idx + 1);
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
    let opts = AdapterOptions {
        executable_override: sub.executable_path.clone(),
        extra_args: vec![],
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

    let exec_res = tokio::select! {
        _ = cancel_token.cancelled() => {
            cancel_flag.store(true, Ordering::Relaxed);
            return cancelled_run(
                &run_id,
                &task_id,
                &sub,
                started_at,
                events.as_ref(),
                &mut log_lines,
                "Run cancelled by Emergency Stop.",
            );
        }
        res = super::adapter::SUPERVISOR.scope(supervisor,adapter.execute_task(&req, &opts)) => res,
    };
    if cancel_flag.load(Ordering::Relaxed) || cancel_token.is_cancelled() {
        emit_log(
            events.as_ref(),
            &mut log_lines,
            &task_id,
            &run_id,
            &sub.agent_id,
            "system",
            "Run stopped by user cancellation signal.",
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
            },
            Vec::new(),
        );
    }

    match exec_res {
        Ok(res) => {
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
            let findings = parse_structured_findings(&res.stdout, &sub.agent_id);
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
                },
                findings,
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
            (
                TaskRunRecord {
                    id: run_id,
                    task_id,
                    agent_id: sub.agent_id,
                    adapter: Some(sub.adapter),
                    status: TaskStatus::Failed,
                    focus_area: sub.focus_area,
                    started_at,
                    completed_at: Some(now_unix()),
                    exit_code: None,
                    log_lines,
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
    dispatch_supervised(
        task_id,
        plan,
        factory,
        events,
        cancel_flag,
        (cancel_token, None),
        synthetic,
    )
    .await
}

pub(crate) async fn dispatch_supervised(
    task_id: &str,
    plan: &ExecutionPlan,
    factory: AdapterFactory,
    events: Arc<dyn EventEmitter>,
    cancel_flag: Arc<AtomicBool>,
    controls: (CancellationToken, Option<Arc<EmergencyStopController>>),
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

fn cancelled_run(
    run_id: &str,
    task_id: &str,
    sub: &PlannedSubTask,
    started_at: i64,
    events: &dyn EventEmitter,
    log_lines: &mut Vec<String>,
    reason: &str,
) -> (TaskRunRecord, Vec<AuditFinding>) {
    emit_log(
        events,
        log_lines,
        task_id,
        run_id,
        &sub.agent_id,
        "system",
        reason,
    );
    (
        TaskRunRecord {
            id: run_id.to_string(),
            task_id: task_id.to_string(),
            agent_id: sub.agent_id.clone(),
            adapter: Some(sub.adapter),
            status: TaskStatus::Cancelled,
            focus_area: sub.focus_area.clone(),
            started_at,
            completed_at: Some(now_unix()),
            exit_code: None,
            log_lines: log_lines.clone(),
        },
        Vec::new(),
    )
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
