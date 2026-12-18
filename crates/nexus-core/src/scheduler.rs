//! Proactive Cron Scheduler, SQLite job/activity history, and Quiet Hours policy.
//!
//! Uses `tokio-cron-scheduler` to execute scheduled proactive jobs defined in
//! `config.jsonc` (`schedules`) or agent frontmatter (`schedule`), persists
//! execution history to `job_runs` & `activity_log`, and evaluates notification
//! toggles + Quiet Hours (`23:00–07:00` with urgent override).

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;

use chrono::Timelike;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tokio_cron_scheduler::{Job, JobScheduler};

use crate::agents::Agent;
use crate::config::{NexusConfig, NotificationsConfig, QuietHoursConfig, ScheduledJobConfig};
use crate::db::{Database, DbError, now_unix};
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

// ---------------------------------------------------------------------------
// SQLite Job Runs & Activity Log DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRunRecord {
    pub id: i64,
    pub job_id: String,
    pub agent_id: String,
    pub cron: String,
    pub status: String,
    pub summary: String,
    pub started_at: i64,
    pub finished_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRecord {
    pub id: i64,
    pub ts: i64,
    pub kind: String,
    pub agent_id: String,
    pub title: String,
    pub detail: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledJobView {
    pub id: String,
    pub label: String,
    pub agent_id: String,
    pub cron: String,
    pub prompt: String,
    pub enabled: bool,
    pub last_status: Option<String>,
    pub last_run_at: Option<i64>,
    pub last_summary: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn record_job_run(
    db: &Database,
    job_id: &str,
    agent_id: &str,
    cron: &str,
    status: &str,
    summary: &str,
    started_at: i64,
    finished_at: i64,
) -> Result<JobRunRecord, DbError> {
    let clean_summary = redact(summary).into_owned();
    db.conn().execute(
        "INSERT INTO job_runs (job_id, agent_id, cron, status, summary, started_at, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            job_id,
            agent_id,
            cron,
            status,
            clean_summary,
            started_at,
            finished_at
        ],
    )?;
    Ok(JobRunRecord {
        id: db.conn().last_insert_rowid(),
        job_id: job_id.to_string(),
        agent_id: agent_id.to_string(),
        cron: cron.to_string(),
        status: status.to_string(),
        summary: clean_summary,
        started_at,
        finished_at,
    })
}

pub fn recent_job_runs(db: &Database, limit: usize) -> Result<Vec<JobRunRecord>, DbError> {
    let mut stmt = db.conn().prepare(
        "SELECT id, job_id, agent_id, cron, status, summary, started_at, finished_at
         FROM job_runs
         ORDER BY finished_at DESC, id DESC
         LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(JobRunRecord {
                id: r.get(0)?,
                job_id: r.get(1)?,
                agent_id: r.get(2)?,
                cron: r.get(3)?,
                status: r.get(4)?,
                summary: r.get(5)?,
                started_at: r.get(6)?,
                finished_at: r.get(7)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn record_activity(
    db: &Database,
    kind: &str,
    agent_id: &str,
    title: &str,
    detail: &str,
    status: &str,
) -> Result<ActivityRecord, DbError> {
    let ts = now_unix();
    let clean_title = redact(title).into_owned();
    let clean_detail = redact(detail).into_owned();
    db.conn().execute(
        "INSERT INTO activity_log (ts, kind, agent_id, title, detail, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![ts, kind, agent_id, clean_title, clean_detail, status],
    )?;
    Ok(ActivityRecord {
        id: db.conn().last_insert_rowid(),
        ts,
        kind: kind.to_string(),
        agent_id: agent_id.to_string(),
        title: clean_title,
        detail: clean_detail,
        status: status.to_string(),
    })
}

pub fn recent_activity(db: &Database, limit: usize) -> Result<Vec<ActivityRecord>, DbError> {
    let mut stmt = db.conn().prepare(
        "SELECT id, ts, kind, agent_id, title, detail, status
         FROM activity_log
         ORDER BY ts DESC, id DESC
         LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(ActivityRecord {
                id: r.get(0)?,
                ts: r.get(1)?,
                kind: r.get(2)?,
                agent_id: r.get(3)?,
                title: r.get(4)?,
                detail: r.get(5)?,
                status: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Counts job runs + activity items recorded in the last 24 hours.
pub fn tasks_today_count(db: &Database) -> Result<usize, DbError> {
    let since = now_unix() - 86_400;
    let count: i64 = db.conn().query_row(
        "SELECT COUNT(*) FROM job_runs WHERE finished_at >= ?1",
        params![since],
        |r| r.get(0),
    )?;
    Ok(count.max(0) as usize)
}

/// Merges scheduled jobs from `config.schedules` and agent frontmatter `schedule`
/// fields (deduplicating by `agent_id` when an explicit config schedule exists).
pub fn collect_scheduled_jobs(config: &NexusConfig, agents: &[Agent]) -> Vec<ScheduledJobConfig> {
    let mut jobs = config.schedules.clone();
    let mut covered_agents: BTreeSet<String> = jobs.iter().map(|j| j.agent_id.clone()).collect();

    for agent in agents {
        if let Some(cron) = agent.meta.schedule.as_deref().map(str::trim).filter(|c| !c.is_empty())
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
                SchedulerError::Cron(format!("invalid cron `{}` for `{}`: {e}", job_cfg.cron, job_cfg.id))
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
    use std::path::PathBuf;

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
        let cfg = NexusConfig::default();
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
        let sched = ProactiveScheduler::start(jobs, |_job| async {}).await.unwrap();
        sched.shutdown().await.unwrap();
    }
}
