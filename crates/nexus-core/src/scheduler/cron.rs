//! Proactive Cron Scheduler, SQLite job/activity history, and Quiet Hours policy.
//!
//! Uses `tokio-cron-scheduler` to execute scheduled proactive jobs defined in
//! `config.jsonc` (`schedules`) or agent frontmatter (`schedule`), persists
//! execution history to `job_runs` & `activity_log`, and evaluates notification
//! toggles + Quiet Hours (`23:00–07:00` with urgent override).

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;

use crate::domain::approval::{ApprovalDelivery, ApprovalRecord};
use crate::domain::brain::BrainIndexSyncReport;
use crate::domain::task::{TaskLogEvent, TaskRecord};
use crate::governance::limits::EmergencyStopReport;
use chrono::Timelike;
pub enum RuntimeEvent<'a> {
    ApprovalCreated(&'a ApprovalRecord),
    ApprovalResolved(&'a ApprovalDelivery),
    ActivityUpdated,
    BrainIndexUpdated(&'a BrainIndexSyncReport),
    AgentRouted(crate::services::AgentRoutedEvent<'a>),
    ChatDelta(crate::services::ChatDeltaEvent<'a>),
    JobCompleted(&'a JobRunRecord),
    TaskUpdated(&'a TaskRecord),
    TaskLog(&'a TaskLogEvent),
    EmergencyStopped(&'a EmergencyStopReport),
    McpOAuthCompleted(&'a crate::mcp::GoogleOAuthCompletedEvent),
    Status(&'a str),
}
pub trait EventEmitter: Send + Sync {
    fn emit(&self, event: RuntimeEvent<'_>);
    fn notify(&self, title: &str, body: &str) -> Result<(), String>;
}

use tokio_cron_scheduler::{Job, JobScheduler};

use crate::agents::Agent;
use crate::config::{NexusConfig, NotificationsConfig, QuietHoursConfig, ScheduledJobConfig};
use crate::db::{Database, DbError};
use crate::redact::redact;

#[derive(Debug, thiserror::Error)]
pub enum SchedulerError {
    #[error("cron scheduler error: {0}")]
    Cron(String),
    #[error(transparent)]
    Db(#[from] DbError),
}

// ---------------------------------------------------------------------------
// Cron & Quiet Hours Helpers
// ---------------------------------------------------------------------------

/// Normalizes a 5-field standard cron expression into a 6-field expression
/// (`sec min hour dom month dow`) expected by `tokio-cron-scheduler`.
pub fn normalize_cron(expr: &str) -> String {
    let parts: Vec<&str> = expr.split_whitespace().collect();
    if parts.len() == 5 {
        format!("0 {}", parts.join(" "))
    } else {
        parts.join(" ")
    }
}

/// Parses `HH:MM` (24-hour clock) into minutes since midnight (`0..1440`).
pub fn parse_hhmm(raw: &str) -> Option<u32> {
    let (h_str, m_str) = raw.trim().split_once(':')?;
    let h: u32 = h_str.parse().ok()?;
    let m: u32 = m_str.parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Returns `true` if `(hour, minute)` falls inside `cfg` Quiet Hours.
/// Correctly handles overnight spans such as `23:00` -> `07:00`.
pub fn is_within_quiet_hours(cfg: &QuietHoursConfig, hour: u32, minute: u32) -> bool {
    if !cfg.enabled || hour >= 24 || minute >= 60 {
        return false;
    }
    let Some(start) = parse_hhmm(&cfg.start) else {
        return false;
    };
    let Some(end) = parse_hhmm(&cfg.end) else {
        return false;
    };
    let now = hour * 60 + minute;
    if start == end {
        return false;
    }
    if start < end {
        now >= start && now < end
    } else {
        // Overnight window (e.g. 23:00 .. 07:00)
        now >= start || now < end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationEventKind {
    AgentCompleted,
    AgentFailed,
    ApprovalRequired,
    RuntimeDisconnected,
    TaskReminder,
    ScheduledDigest,
}

/// Evaluates whether an OS notification should be dispatched given user toggles,
/// Quiet Hours, and urgency.
pub fn should_dispatch_notification(
    cfg: &NotificationsConfig,
    kind: NotificationEventKind,
    urgent: bool,
    now_hour: u32,
    now_minute: u32,
) -> bool {
    if !cfg.desktop_enabled {
        return false;
    }
    let category_enabled = match kind {
        NotificationEventKind::AgentCompleted => cfg.agent_completed,
        NotificationEventKind::AgentFailed => cfg.agent_failed,
        NotificationEventKind::ApprovalRequired => cfg.approval_required,
        NotificationEventKind::RuntimeDisconnected => cfg.runtime_disconnected,
        NotificationEventKind::TaskReminder => cfg.task_reminders,
        NotificationEventKind::ScheduledDigest => cfg.scheduled_digest,
    };
    if !category_enabled {
        return false;
    }
    if is_within_quiet_hours(&cfg.quiet_hours, now_hour, now_minute) {
        return urgent && cfg.quiet_hours.urgent_override;
    }
    true
}

/// Convenience wrapper evaluating against the local wall clock.
pub fn should_dispatch_now(
    cfg: &NotificationsConfig,
    kind: NotificationEventKind,
    urgent: bool,
) -> bool {
    let now = chrono::Local::now();
    should_dispatch_notification(cfg, kind, urgent, now.hour(), now.minute())
}

/// Formats a notification body, redacting secrets and obscuring sensitive
/// previews when `hide_sensitive_previews` is enabled.
pub fn format_notification_body(cfg: &NotificationsConfig, raw_body: &str) -> String {
    if cfg.hide_sensitive_previews {
        "Open NEXUS to review details (sensitive preview hidden).".to_string()
    } else {
        redact(raw_body).into_owned()
    }
}

/// Evaluates `notifications.task_reminders` and Quiet Hours for a calendar event
/// reminder at `(now_hour, now_minute)` and emits a native notification when allowed.
pub fn dispatch_calendar_reminder_if_allowed(
    events: &dyn EventEmitter,
    cfg: &NotificationsConfig,
    event: &CalendarEventView,
    now_hour: u32,
    now_minute: u32,
) -> bool {
    if !should_dispatch_notification(
        cfg,
        NotificationEventKind::TaskReminder,
        false,
        now_hour,
        now_minute,
    ) {
        return false;
    }
    let title = format!("Upcoming · {}", redact(&event.title));
    let raw_body = match event.location.as_deref().filter(|l| !l.trim().is_empty()) {
        Some(loc) => format!("{} – {} ({loc})", event.start, event.end),
        None => format!("{} – {}", event.start, event.end),
    };
    let body = format_notification_body(cfg, &raw_body);
    events.notify(&title, &body).is_ok()
}

pub use crate::domain::schedule::*;
pub use crate::storage::activity_repo::*;
/// Merges scheduled jobs from `config.schedules` and agent frontmatter `schedule`
/// fields (deduplicating by `agent_id` when an explicit config schedule exists).
pub fn collect_scheduled_jobs(config: &NexusConfig, agents: &[Agent]) -> Vec<ScheduledJobConfig> {
    let mut jobs = config.schedules.clone();
    let mut covered_agents: BTreeSet<String> = jobs.iter().map(|j| j.agent_id.clone()).collect();

    for agent in agents {
        if let Some(cron) = agent
            .meta
            .schedule
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            && !covered_agents.contains(&agent.name)
        {
            covered_agents.insert(agent.name.clone());
            let prompt = agent
                .meta
                .routing_examples
                .first()
                .cloned()
                .unwrap_or_else(|| format!("Run scheduled check for @{}", agent.name));
            jobs.push(ScheduledJobConfig {
                id: format!("{}-scheduled", agent.name),
                label: format!("{} · Scheduled", agent.name),
                agent_id: agent.name.clone(),
                cron: cron.to_string(),
                prompt,
                enabled: agent.is_enabled(),
            });
        }
    }
    if config.backup.auto_enabled && !jobs.iter().any(|j| j.id == "nexus-auto-backup") {
        let cron = match config.backup.frequency {
            crate::config::BackupFrequency::Daily => "0 3 * * *",
            crate::config::BackupFrequency::Weekly => "0 3 * * 0",
        };
        jobs.push(ScheduledJobConfig {
            id: "nexus-auto-backup".into(),
            label: "Automatic Local Backup".into(),
            agent_id: "nexus-system".into(),
            cron: cron.into(),
            prompt: "Run scheduled verified local backup and prune old archives.".into(),
            enabled: true,
        });
    }
    jobs
}

pub fn list_scheduled_job_views(
    db: &Database,
    config: &NexusConfig,
    agents: &[Agent],
) -> Result<Vec<ScheduledJobView>, DbError> {
    let jobs = collect_scheduled_jobs(config, agents);
    let runs = recent_job_runs(db, 100)?;
    Ok(jobs
        .into_iter()
        .map(|job| {
            let latest = runs.iter().find(|r| r.job_id == job.id);
            ScheduledJobView {
                id: job.id,
                label: job.label,
                agent_id: job.agent_id,
                cron: job.cron,
                prompt: job.prompt,
                enabled: job.enabled,
                last_status: latest.map(|r| r.status.clone()),
                last_run_at: latest.map(|r| r.finished_at),
                last_summary: latest.map(|r| r.summary.clone()),
            }
        })
        .collect())
}

// ---------------------------------------------------------------------------
// ProactiveScheduler (tokio-cron-scheduler)
// ---------------------------------------------------------------------------

pub struct ProactiveScheduler {
    scheduler: JobScheduler,
}

impl ProactiveScheduler {
    /// Starts `tokio-cron-scheduler` and registers every enabled job.
    pub async fn start<F, Fut>(
        jobs: Vec<ScheduledJobConfig>,
        on_trigger: F,
    ) -> Result<Self, SchedulerError>
    where
        F: Fn(ScheduledJobConfig) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let scheduler = JobScheduler::new()
            .await
            .map_err(|e| SchedulerError::Cron(e.to_string()))?;
        let callback = Arc::new(on_trigger);

        for job_cfg in jobs.into_iter().filter(|j| j.enabled) {
            let cron_expr = normalize_cron(&job_cfg.cron);
            let cb = callback.clone();
            let captured = job_cfg.clone();
            let job = Job::new_async(cron_expr.as_str(), move |_uuid, _lock| {
                let cb = cb.clone();
                let cfg = captured.clone();
                Box::pin(async move {
                    cb(cfg).await;
                })
            })
            .map_err(|e| {
                SchedulerError::Cron(format!(
                    "invalid cron `{}` for `{}`: {e}",
                    job_cfg.cron, job_cfg.id
                ))
            })?;

            scheduler
                .add(job)
                .await
                .map_err(|e| SchedulerError::Cron(e.to_string()))?;
        }

        scheduler
            .start()
            .await
            .map_err(|e| SchedulerError::Cron(e.to_string()))?;

        Ok(Self { scheduler })
    }

    pub async fn shutdown(mut self) -> Result<(), SchedulerError> {
        self.scheduler
            .shutdown()
            .await
            .map_err(|e| SchedulerError::Cron(e.to_string()))
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentFrontmatter, MY_SUBSCRIPTION};
    use crate::db::now_unix;
    use std::path::PathBuf;
    use std::sync::Mutex;

    #[test]
    fn normalizes_5_and_6_field_cron() {
        assert_eq!(normalize_cron("0 9 1 * *"), "0 0 9 1 * *");
        assert_eq!(normalize_cron("0 0 9 1 * *"), "0 0 9 1 * *");
    }

    #[test]
    fn quiet_hours_handles_overnight_and_daytime_windows() {
        let overnight = QuietHoursConfig {
            enabled: true,
            start: "23:00".into(),
            end: "07:00".into(),
            urgent_override: true,
        };
        assert!(is_within_quiet_hours(&overnight, 23, 0));
        assert!(is_within_quiet_hours(&overnight, 2, 30));
        assert!(is_within_quiet_hours(&overnight, 6, 59));
        assert!(!is_within_quiet_hours(&overnight, 7, 0));
        assert!(!is_within_quiet_hours(&overnight, 14, 15));

        let daytime = QuietHoursConfig {
            enabled: true,
            start: "12:00".into(),
            end: "13:30".into(),
            urgent_override: false,
        };
        assert!(is_within_quiet_hours(&daytime, 12, 45));
        assert!(!is_within_quiet_hours(&daytime, 13, 30));
    }

    #[test]
    fn notification_dispatch_respects_toggles_quiet_hours_and_urgent_override() {
        let cfg = NotificationsConfig::default();
        // Outside quiet hours (10:00): normal + urgent allowed
        assert!(should_dispatch_notification(
            &cfg,
            NotificationEventKind::AgentCompleted,
            false,
            10,
            0
        ));
        // Inside quiet hours (01:00): non-urgent suppressed, urgent approval allowed
        assert!(!should_dispatch_notification(
            &cfg,
            NotificationEventKind::AgentCompleted,
            false,
            1,
            0
        ));
        assert!(should_dispatch_notification(
            &cfg,
            NotificationEventKind::ApprovalRequired,
            true,
            1,
            0
        ));
        // Sensitive preview hiding + secret redaction
        assert_eq!(
            format_notification_body(&cfg, "Total 1536 THB"),
            "Open NEXUS to review details (sensitive preview hidden)."
        );
        let mut show_preview = cfg.clone();
        show_preview.hide_sensitive_previews = false;
        assert_eq!(
            format_notification_body(&show_preview, "Key sk-secret1234567890"),
            "Key [REDACTED]"
        );
    }

    #[test]
    fn calendar_reminder_respects_task_reminders_toggle_and_quiet_hours() {
        struct RecordingEvents(Mutex<Vec<(String, String)>>);
        impl EventEmitter for RecordingEvents {
            fn emit(&self, _event: RuntimeEvent<'_>) {}
            fn notify(&self, title: &str, body: &str) -> Result<(), String> {
                self.0
                    .lock()
                    .unwrap()
                    .push((title.to_string(), body.to_string()));
                Ok(())
            }
        }

        let emitter = RecordingEvents(Mutex::new(Vec::new()));
        let event = CalendarEventView {
            id: "evt_001".into(),
            title: "Architecture Sync".into(),
            start: "2026-12-19T09:30:00+07:00".into(),
            end: "2026-12-19T10:15:00+07:00".into(),
            calendar: "Primary".into(),
            location: Some("Google Meet".into()),
            attendees: vec![],
            source: "google-calendar".into(),
            is_mock: false,
        };

        let mut cfg = NotificationsConfig::default();
        // Suppressed during Quiet Hours (23:30)
        assert!(!dispatch_calendar_reminder_if_allowed(
            &emitter, &cfg, &event, 23, 30
        ));
        assert!(emitter.0.lock().unwrap().is_empty());

        // Allowed outside Quiet Hours (10:00)
        assert!(dispatch_calendar_reminder_if_allowed(
            &emitter, &cfg, &event, 10, 0
        ));
        assert_eq!(emitter.0.lock().unwrap().len(), 1);

        // Suppressed when task_reminders is disabled
        cfg.task_reminders = false;
        assert!(!dispatch_calendar_reminder_if_allowed(
            &emitter, &cfg, &event, 10, 0
        ));
        assert_eq!(emitter.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn job_runs_and_activity_persist_in_sqlite() {
        let db = Database::open_in_memory().unwrap();
        let now = now_unix();
        let run = record_job_run(
            &db,
            "my-subscription-monthly",
            "my-subscription",
            "0 0 9 1 * *",
            "ok",
            "Scanned 5 receipts (1536.00 THB/mo) sk-secret123456789",
            now - 2,
            now,
        )
        .unwrap();
        assert!(!run.summary.contains("sk-secret"));
        assert_eq!(tasks_today_count(&db).unwrap(), 1);

        record_activity(
            &db,
            "scheduled_run",
            "my-subscription",
            "Monthly receipt check completed",
            "1536.00 THB/mo across 5 sources",
            "ok",
        )
        .unwrap();

        let runs = recent_job_runs(&db, 10).unwrap();
        assert_eq!(runs.len(), 1);
        let activity = recent_activity(&db, 10).unwrap();
        assert_eq!(activity.len(), 1);
    }

    #[test]
    fn collect_scheduled_jobs_deduplicates_and_merges_agent_frontmatter() {
        let mut cfg = NexusConfig::default();
        cfg.schedules.push(ScheduledJobConfig {
            id: "my-subscription-monthly".into(),
            label: "Monthly Subscription Receipt Check".into(),
            agent_id: MY_SUBSCRIPTION.into(),
            cron: "0 0 9 1 * *".into(),
            prompt: "Summarize monthly subscriptions".into(),
            enabled: true,
        });
        let agents = vec![
            Agent {
                name: MY_SUBSCRIPTION.into(),
                meta: AgentFrontmatter {
                    schedule: Some("0 0 9 1 * *".into()),
                    ..Default::default()
                },
                system_prompt: String::new(),
                source: PathBuf::from("my-subscription.md"),
            },
            Agent {
                name: "weekly-digest".into(),
                meta: AgentFrontmatter {
                    schedule: Some("0 8 * * 1".into()),
                    routing_examples: vec!["Summarize weekly tasks".into()],
                    ..Default::default()
                },
                system_prompt: String::new(),
                source: PathBuf::from("weekly-digest.md"),
            },
        ];

        let jobs = collect_scheduled_jobs(&cfg, &agents);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].id, "my-subscription-monthly");
        assert_eq!(jobs[1].agent_id, "weekly-digest");
        assert_eq!(jobs[1].cron, "0 8 * * 1");
    }

    #[tokio::test]
    async fn proactive_scheduler_starts_and_shuts_down() {
        let jobs = NexusConfig::default().schedules;
        let sched = ProactiveScheduler::start(jobs, |_job| async {})
            .await
            .unwrap();
        sched.shutdown().await.unwrap();
    }
}
