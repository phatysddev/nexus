use super::err_str;
use super::runtime_service::RuntimeLogEntry;
use crate::bridge::BridgeHandle;
use crate::config::{Config, NexusConfig, NexusPaths, load_raw_mcp_servers};
use crate::governance::approvals::ApprovalGate;
use crate::governance::limits::EmergencyStopController;
use crate::mcp::{GoogleAuthManager, McpManager};
use crate::providers::router::Router;
use crate::redact::redact;
use crate::scheduler::{EventEmitter, ProactiveScheduler, RuntimeEvent, collect_scheduled_jobs};
use crate::storage::agent_store::AgentRegistry;
use crate::storage::brain_store::Brain;
use crate::storage::brain_watcher::BrainWatcherHandle;
use crate::storage::sqlite::{Database, now_unix};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use tokio_util::sync::CancellationToken;

/// The resolved config, raw-placeholder-aware manager, and live router are published together.
pub(super) struct LiveConfig {
    pub(super) config: Config,
    pub(super) mcp: Arc<McpManager>,
    pub(super) router: Arc<Router>,
}

impl LiveConfig {
    fn new(
        config: Config,
        db: Arc<Mutex<Database>>,
        google_auth: Arc<GoogleAuthManager>,
        fallback_router: Arc<Router>,
    ) -> Self {
        let mcp = match load_raw_mcp_servers(&config.paths.config_file()) {
            Ok(raw) => McpManager::with_raw_servers(&config.config, raw),
            Err(_) => McpManager::from_config(&config.config),
        }
        .with_google_auth(google_auth);
        let router = Router::from_config(&config, db)
            .map(Arc::new)
            .unwrap_or(fallback_router);
        Self {
            config,
            mcp: Arc::new(mcp),
            router,
        }
    }
}

pub struct NexusRuntime {
    pub(super) tree_lock: tokio::sync::Mutex<()>,
    pub(super) config: Config,
    pub(super) events: Arc<dyn EventEmitter>,
    pub(super) gate: ApprovalGate,
    pub(super) google_auth: Arc<GoogleAuthManager>,
    live: RwLock<Arc<LiveConfig>>,
    scheduler: Mutex<Option<ProactiveScheduler>>,
    pub(super) active_task_cancels: Mutex<HashMap<String, (Arc<AtomicBool>, CancellationToken)>>,
    pub(super) chat_tokens: Arc<Mutex<HashMap<(String, String), CancellationToken>>>,
    pub(super) stop_controller: Arc<EmergencyStopController>,
    pub(super) started_at: i64,
    pub(super) runtime_logs: Arc<Mutex<VecDeque<RuntimeLogEntry>>>,
    pub(super) bridge: Mutex<Option<BridgeHandle>>,
    pub(super) brain_watcher: Mutex<Option<BrainWatcherHandle>>,
    pub(super) brain_watcher_running: Arc<AtomicBool>,
    pub(super) agent_watcher: Mutex<Option<BrainWatcherHandle>>,
    pub(super) agent_vector_sync: tokio::sync::Mutex<()>,

    pub(super) temporary_approval_threads: Mutex<VecDeque<(i64, String)>>,
    pub(super) temporary_approval_deliveries:
        Mutex<VecDeque<crate::domain::approval::ApprovalDelivery>>,
    pub(super) temporary_inspections: Mutex<VecDeque<(i64, serde_json::Value)>>,
    pub(super) temporary_stopped_messages:
        Mutex<VecDeque<crate::domain::chat::PersistedChatMessage>>,
    pub(super) temporary_visual_turns: Mutex<VecDeque<(String, serde_json::Value)>>,
    pub(crate) brain: Brain,
    pub(crate) db: Arc<Mutex<Database>>,
    pub(super) router: Arc<Router>,
}

impl NexusRuntime {
    pub fn initialize(events: Arc<dyn EventEmitter>) -> Result<Self, crate::NexusError> {
        Self::at(NexusPaths::resolve()?, events)
    }
    pub fn at(paths: NexusPaths, events: Arc<dyn EventEmitter>) -> Result<Self, crate::NexusError> {
        let config = Config::init(paths)?;

        let brain = Brain::new(config.paths.brain_dir());
        brain.ensure_defaults()?;

        AgentRegistry::ensure_dir(&config.paths.agents_dir())?;

        let db = Database::open(&config.paths.database_file())?;
        let (agents, _) = AgentRegistry::load_dir(&config.paths.agents_dir())?;
        crate::storage::agent_index::sync_catalog(&db, &agents)?;
        let started_at = now_unix();
        db.interrupt_trees()?;
        let (recovered_runs, recovered_tasks) = db.recover_orphaned_runs(started_at)?;
        for r in db.open_worktrees()? {
            if r.status == "awaiting_approval" && !r.manager.path.is_dir() {
                db.tree_status(&r.run_id, "orphaned", false)?;
            }
        }
        let db = Arc::new(Mutex::new(db));
        let router = Arc::new(Router::from_config(&config, db.clone())?);
        let google_auth = Arc::new(GoogleAuthManager::new(config.paths.auth_file()));

        let mut logs = VecDeque::with_capacity(64);
        logs.push_back(RuntimeLogEntry {
            ts: started_at,
            level: "INFO".into(),
            target: "nexus_core::runtime".into(),
            message: "NEXUS runtime initialized".into(),
        });
        if recovered_runs > 0 || recovered_tasks > 0 {
            logs.push_back(RuntimeLogEntry {
                ts: started_at,
                level: "WARN".into(),
                target: "nexus_core::runtime".into(),
                message: format!(
                    "Recovered {recovered_runs} interrupted run(s) and {recovered_tasks} stale task(s) from abrupt shutdown"
                ),
            });
        }

        Ok(Self {
            live: RwLock::new(Arc::new(LiveConfig::new(
                config.clone(),
                db.clone(),
                google_auth.clone(),
                router.clone(),
            ))),
            events,
            tree_lock: Default::default(),
            gate: ApprovalGate(db.clone()),
            google_auth,
            scheduler: Mutex::new(None),
            active_task_cancels: Mutex::new(HashMap::new()),
            chat_tokens: Default::default(),
            stop_controller: Arc::new(EmergencyStopController::new()),
            started_at,
            runtime_logs: Arc::new(Mutex::new(logs)),
            bridge: Mutex::new(None),
            brain_watcher: Mutex::new(None),
            brain_watcher_running: Arc::new(AtomicBool::new(false)),
            agent_watcher: Mutex::new(None),
            agent_vector_sync: tokio::sync::Mutex::new(()),
            temporary_approval_threads: Mutex::new(VecDeque::new()),
            temporary_approval_deliveries: Mutex::new(VecDeque::new()),
            temporary_inspections: Mutex::new(VecDeque::new()),
            temporary_stopped_messages: Mutex::new(VecDeque::new()),
            temporary_visual_turns: Mutex::new(VecDeque::new()),
            config,
            brain,
            db,
            router,
        })
    }
}

impl NexusRuntime {
    pub fn paths(&self) -> &NexusPaths {
        &self.config.paths
    }
    pub fn stop_controller(&self) -> &Arc<EmergencyStopController> {
        &self.stop_controller
    }
    pub fn current_stop_generation(&self) -> u64 {
        self.stop_controller.current_generation()
    }
    pub fn artifact_path(&self, path: String) -> Result<std::path::PathBuf, crate::NexusError> {
        let artifacts_root = self.config.paths.artifacts_dir().canonicalize()?;
        let target = Path::new(&path).canonicalize()?;
        crate::storage::safe_fs::relative_within(&artifacts_root, &target)
            .map_err(|_| "artifact path is outside the NEXUS artifacts directory")?;
        Ok(target)
    }
    pub fn backups_dir(&self) -> std::path::PathBuf {
        let cfg = self.current_config();
        crate::storage::backup::resolve_backups_dir(&self.config.paths, &cfg.backup)
    }
    pub fn exports_dir(&self) -> std::path::PathBuf {
        self.config.paths.root().join("exports")
    }
    pub fn assets_dir(&self) -> std::path::PathBuf {
        self.config.paths.assets_dir()
    }
    pub fn artifacts_dir(&self) -> std::path::PathBuf {
        self.config.paths.artifacts_dir()
    }
    /// Returns `true` only if `candidate` is safely contained within `root` without
    /// traversing `..`, symlinks, or reparse points.
    pub fn is_safe_contained_path(&self, root: &Path, candidate: &Path) -> bool {
        crate::storage::safe_fs::is_contained_no_follow(root, candidate)
    }
    /// Generates a cryptographically random opaque handle for one-shot host path selections.
    pub fn new_selection_token() -> String {
        use rand::Rng;
        let mut bytes = [0u8; 24];
        rand::rng().fill_bytes(&mut bytes);
        let mut out = String::with_capacity(4 + bytes.len() * 2);
        out.push_str("sel_");
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(out, "{b:02x}");
        }
        out
    }
    // Keep startup routing stable. Settings and tool calls read fresh snapshots.
    pub(super) fn refresh(&self) -> Arc<LiveConfig> {
        let cfg = Config::load(self.config.paths.clone()).unwrap_or_else(|_| self.config.clone());
        let next = Arc::new(LiveConfig::new(
            cfg,
            self.db.clone(),
            self.google_auth.clone(),
            self.router.clone(),
        ));
        *self.live.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
        next
    }
    pub(super) fn reload(&self) -> Config {
        self.refresh().config.clone()
    }
    pub(crate) fn mcp(&self) -> Arc<McpManager> {
        self.refresh().mcp.clone()
    }
    pub(crate) fn router(&self) -> Arc<Router> {
        self.live
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .router
            .clone()
    }
    /// Return the last published snapshot without touching the filesystem.
    pub fn current_config(&self) -> NexusConfig {
        self.live
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .config
            .config
            .clone()
    }

    pub fn push_runtime_log(&self, level: &str, target: &str, message: &str) {
        let mut guard = self.runtime_logs.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= 500 {
            guard.pop_front();
        }
        guard.push_back(RuntimeLogEntry {
            ts: now_unix(),
            level: level.to_string(),
            target: target.to_string(),
            message: redact(message).into_owned(),
        });
    }
    pub async fn start_scheduler(self: &Arc<Self>) -> Result<(), crate::NexusError> {
        let agents = AgentRegistry::load_dir(&self.config.paths.agents_dir())
            .map(|(reg, _)| reg.list().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let jobs = collect_scheduled_jobs(&self.config.config, &agents);
        let weak = Arc::downgrade(self);
        let scheduler = ProactiveScheduler::start(jobs, move |job| {
            let runtime = weak.upgrade();
            async move {
                if let Some(runtime) = runtime
                    && let Err(err) = runtime.execute_scheduled_job(job).await
                {
                    tracing::warn!(error=%err_str(err),"scheduled proactive job failed");
                }
            }
        })
        .await?;
        *self.scheduler.lock().unwrap_or_else(|e| e.into_inner()) = Some(scheduler);
        let _ = self.sync_calendar_reminders().await;
        self.events.emit(RuntimeEvent::Status("ready"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ScheduledJobConfig;

    #[derive(Default)]
    struct Events(Mutex<Vec<String>>);
    impl EventEmitter for Events {
        fn emit(&self, event: RuntimeEvent<'_>) {
            if let RuntimeEvent::JobCompleted(run) = event {
                self.0.lock().unwrap().push(run.job_id.clone());
            }
        }
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            panic!("desktop notifications are disabled in this fixture")
        }
    }
    #[tokio::test]
    async fn runtime_reloads_preferences_records_jobs_and_reopens_legacy_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let events = Arc::new(Events::default());
        let runtime = NexusRuntime::at(paths.clone(), events.clone()).unwrap();
        let mut prefs = runtime.get_notifications_config().unwrap();
        prefs.desktop_enabled = false;
        runtime.update_notifications_config(prefs.clone()).unwrap();
        assert_eq!(runtime.current_config().notifications, prefs);
        let job = ScheduledJobConfig {
            id: "offline".into(),
            agent_id: "missing-agent".into(),
            ..Default::default()
        };
        let run = runtime.execute_scheduled_job(job).await.unwrap();
        assert_eq!(run.status, "failed");
        assert_eq!(runtime.current_config().notifications, prefs);
        assert_eq!(*events.0.lock().unwrap(), ["offline"]);
        drop(runtime);
        let runtime = NexusRuntime::at(paths, events).unwrap();
        let overview = serde_json::to_value(runtime.get_overview_summary().await.unwrap()).unwrap();
        assert_eq!(overview["recentActivity"][0]["status"], "failed");
        assert!(overview["pendingApprovalItems"].is_array());
        assert!(overview["scheduledJobs"].is_array());
        assert!(overview["upcomingEvents"].is_array());
    }

    #[tokio::test]
    async fn startup_recovers_stale_in_progress_runs_and_orphaned_worktrees() {
        use crate::domain::agent::ExternalAdapterKind;
        use crate::domain::task::{TaskPriority, TaskRecord, TaskRunRecord, TaskStatus};
        use crate::orchestrator::worktree::WorktreeManager;

        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let events = Arc::new(Events::default());

        {
            let rt = NexusRuntime::at(paths.clone(), events.clone()).unwrap();
            let now = now_unix();
            let db = rt.db.lock().unwrap();
            db.upsert_task(&TaskRecord {
                id: "goal-crash-1".into(),
                title: "Interrupted Audit".into(),
                project_id: None,
                goal_prompt: "Audit".into(),
                assigned_agent_id: Some("codex".into()),
                participating_agents: vec!["codex".into()],
                status: TaskStatus::InProgress,
                priority: TaskPriority::High,
                scheduled_at: None,
                started_at: Some(now - 30),
                completed_at: None,
                output_artifact_path: None,
                approval_id: None,
                summary: None,
                created_at: now - 30,
                updated_at: now - 30,
                sprint_id: None,
                due_date: None,
                assignee_type: crate::domain::task::AssigneeType::Agent,
                assignee_id: Some("codex".into()),
                acceptance_status: crate::domain::task::AcceptanceStatus::Pending,
                position: 0,
            })
            .unwrap();
            db.upsert_task_run(&TaskRunRecord {
                id: "goal-crash-1-run-1".into(),
                task_id: "goal-crash-1".into(),
                agent_id: "codex".into(),
                adapter: Some(ExternalAdapterKind::Codex),
                status: TaskStatus::InProgress,
                focus_area: "Auth".into(),
                started_at: now - 30,
                completed_at: None,
                exit_code: None,
                log_lines: vec!["running...".into()],
                log_path: None,
                parse_warning: None,
            })
            .unwrap();
            db.track_tree(
                "goal-crash-1-run-1",
                "proj-1",
                &WorktreeManager {
                    repo: dir.path().join("repo"),
                    path: dir.path().join("wt"),
                    branch: "nexus/crash-branch".into(),
                    base: "main".into(),
                },
            )
            .unwrap();
        }

        let reopened = NexusRuntime::at(paths, events).unwrap();
        let tasks = reopened.list_tasks().unwrap();
        assert_eq!(tasks[0].status, TaskStatus::Failed);
        assert_eq!(
            tasks[0].summary.as_deref(),
            Some("Interrupted by runtime restart")
        );

        let runs = reopened.get_task_logs("goal-crash-1".into()).unwrap();
        assert_eq!(runs[0].status, TaskStatus::Failed);
        assert!(
            runs[0]
                .log_lines
                .iter()
                .any(|l| l == "Interrupted by runtime restart")
        );

        let trees = reopened.list_worktrees().unwrap();
        assert_eq!(trees[0].status, "orphaned");

        let rt_logs = reopened.get_runtime_logs(Some("WARN".into())).unwrap();
        assert!(
            rt_logs
                .iter()
                .any(|l| l.message.contains("Recovered 1 interrupted run(s)"))
        );
    }
}
