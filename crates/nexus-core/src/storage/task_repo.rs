use rusqlite::{OptionalExtension, params};

use super::sqlite::{Database, Result, now_unix};
use crate::domain::agent::ExternalAdapterKind;
use crate::domain::task::{TaskPriority, TaskRecord, TaskRunRecord, TaskStatus};
use crate::redact::redact;

fn parse_adapter(raw: Option<String>) -> Option<ExternalAdapterKind> {
    match raw.as_deref().map(str::trim) {
        Some("codex") => Some(ExternalAdapterKind::Codex),
        Some("claude_code") => Some(ExternalAdapterKind::ClaudeCode),
        Some("antigravity") => Some(ExternalAdapterKind::Antigravity),
        _ => None,
    }
}

fn parse_string_vec(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    let participating_raw: String = row.get(5)?;
    let status_raw: String = row.get(6)?;
    let priority_raw: String = row.get(7)?;
    Ok(TaskRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        project_id: row.get(2)?,
        goal_prompt: row.get(3)?,
        assigned_agent_id: row.get(4)?,
        participating_agents: parse_string_vec(&participating_raw),
        status: TaskStatus::parse(&status_raw),
        priority: TaskPriority::parse(&priority_raw),
        scheduled_at: row.get(8)?,
        started_at: row.get(9)?,
        completed_at: row.get(10)?,
        output_artifact_path: row.get(11)?,
        approval_id: row.get(12)?,
        summary: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}

fn row_to_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRunRecord> {
    let adapter_raw: Option<String> = row.get(3)?;
    let status_raw: String = row.get(4)?;
    let logs_raw: String = row.get(9)?;
    Ok(TaskRunRecord {
        id: row.get(0)?,
        task_id: row.get(1)?,
        agent_id: row.get(2)?,
        adapter: parse_adapter(adapter_raw),
        status: TaskStatus::parse(&status_raw),
        focus_area: row.get(5)?,
        started_at: row.get(6)?,
        completed_at: row.get(7)?,
        exit_code: row.get(8)?,
        log_lines: parse_string_vec(&logs_raw),
        log_path: row.get(10)?,
        parse_warning: row.get(11)?,
    })
}

impl Database {
    pub fn list_tasks(&self) -> Result<Vec<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, project_id, goal_prompt, assigned_agent_id, participating_agents,
                    status, priority, scheduled_at, started_at, completed_at,
                    output_artifact_path, approval_id, summary, created_at, updated_at
             FROM tasks
             ORDER BY updated_at DESC, created_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_task)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_task(&self, id: &str) -> Result<Option<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, project_id, goal_prompt, assigned_agent_id, participating_agents,
                    status, priority, scheduled_at, started_at, completed_at,
                    output_artifact_path, approval_id, summary, created_at, updated_at
             FROM tasks
             WHERE id = ?1",
        )?;
        stmt.query_row([id], row_to_task)
            .optional()
            .map_err(Into::into)
    }

    pub fn upsert_task(&self, task: &TaskRecord) -> Result<TaskRecord> {
        let now = now_unix();
        let existing_created: Option<i64> = self
            .conn
            .query_row(
                "SELECT created_at FROM tasks WHERE id = ?1",
                [&task.id],
                |row| row.get(0),
            )
            .optional()?;
        let created_at = existing_created.unwrap_or(if task.created_at > 0 {
            task.created_at
        } else {
            now
        });
        let updated_at = now;
        let clean_title = redact(&task.title).into_owned();
        let clean_goal = redact(&task.goal_prompt).into_owned();
        let clean_summary = task.summary.as_deref().map(|s| redact(s).into_owned());
        let participating_json =
            serde_json::to_string(&task.participating_agents).unwrap_or_else(|_| "[]".into());

        self.conn.execute(
            "INSERT INTO tasks (
                id, title, project_id, goal_prompt, assigned_agent_id, participating_agents,
                status, priority, scheduled_at, started_at, completed_at,
                output_artifact_path, approval_id, summary, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                project_id = excluded.project_id,
                goal_prompt = excluded.goal_prompt,
                assigned_agent_id = excluded.assigned_agent_id,
                participating_agents = excluded.participating_agents,
                status = excluded.status,
                priority = excluded.priority,
                scheduled_at = excluded.scheduled_at,
                started_at = excluded.started_at,
                completed_at = excluded.completed_at,
                output_artifact_path = excluded.output_artifact_path,
                approval_id = excluded.approval_id,
                summary = excluded.summary,
                updated_at = excluded.updated_at",
            params![
                task.id,
                clean_title,
                task.project_id,
                clean_goal,
                task.assigned_agent_id,
                participating_json,
                task.status.as_str(),
                task.priority.as_str(),
                task.scheduled_at,
                task.started_at,
                task.completed_at,
                task.output_artifact_path,
                task.approval_id,
                clean_summary,
                created_at,
                updated_at,
            ],
        )?;

        self.get_task(&task.id)?
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    pub fn update_task_status(
        &self,
        id: &str,
        status: TaskStatus,
        completed_at: Option<i64>,
        summary: Option<&str>,
    ) -> Result<Option<TaskRecord>> {
        let now = now_unix();
        let clean_summary = summary.map(|s| redact(s).into_owned());
        let affected = self.conn.execute(
            "UPDATE tasks
             SET status = ?2,
                 completed_at = COALESCE(?3, completed_at),
                 summary = COALESCE(?4, summary),
                 updated_at = ?5
             WHERE id = ?1",
            params![id, status.as_str(), completed_at, clean_summary, now],
        )?;
        if affected == 0 {
            return Ok(None);
        }
        self.get_task(id)
    }

    pub fn upsert_task_run(&self, run: &TaskRunRecord) -> Result<()> {
        let redacted_logs: Vec<String> = run
            .log_lines
            .iter()
            .map(|l| redact(l).into_owned())
            .collect();
        let logs_json = serde_json::to_string(&redacted_logs).unwrap_or_else(|_| "[]".into());
        let clean_warning = run
            .parse_warning
            .as_deref()
            .map(|w| redact(w).into_owned());
        self.conn.execute(
            "INSERT INTO task_runs (
                id, task_id, agent_id, adapter, status, focus_area,
                started_at, completed_at, exit_code, log_lines, log_path, parse_warning
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                focus_area = excluded.focus_area,
                completed_at = excluded.completed_at,
                exit_code = excluded.exit_code,
                log_lines = excluded.log_lines,
                log_path = COALESCE(excluded.log_path, task_runs.log_path),
                parse_warning = excluded.parse_warning",
            params![
                run.id,
                run.task_id,
                run.agent_id,
                run.adapter.map(|a| a.as_str().to_string()),
                run.status.as_str(),
                run.focus_area,
                run.started_at,
                run.completed_at,
                run.exit_code,
                logs_json,
                run.log_path,
                clean_warning,
            ],
        )?;
        Ok(())
    }

    pub fn list_task_runs(&self, task_id: &str) -> Result<Vec<TaskRunRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, task_id, agent_id, adapter, status, focus_area,
                    started_at, completed_at, exit_code, log_lines, log_path, parse_warning
             FROM task_runs
             WHERE task_id = ?1
             ORDER BY started_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([task_id], row_to_run)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Reconciles any `task_runs` and `tasks` left `in_progress` after an abrupt crash/restart.
    pub fn recover_orphaned_runs(&self, now: i64) -> Result<(usize, usize)> {
        let mut stmt = self.conn.prepare(
            "SELECT id, log_lines FROM task_runs WHERE status = 'in_progress'",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut stale_runs = Vec::new();
        for row in rows {
            stale_runs.push(row?);
        }
        drop(stmt);

        let mut recovered_runs = 0usize;
        for (run_id, logs_raw) in stale_runs {
            let mut logs = parse_string_vec(&logs_raw);
            logs.push("Interrupted by runtime restart".to_string());
            let logs_json = serde_json::to_string(&logs).unwrap_or_else(|_| "[]".into());
            let changed = self.conn.execute(
                "UPDATE task_runs
                 SET status = 'failed',
                     completed_at = COALESCE(completed_at, ?2),
                     log_lines = ?3
                 WHERE id = ?1 AND status = 'in_progress'",
                params![run_id, now, logs_json],
            )?;
            recovered_runs += changed;
        }

        let recovered_tasks = self.conn.execute(
            "UPDATE tasks
             SET status = 'failed',
                 completed_at = COALESCE(completed_at, ?1),
                 summary = 'Interrupted by runtime restart',
                 updated_at = ?1
             WHERE status = 'in_progress'",
            params![now],
        )?;

        Ok((recovered_runs, recovered_tasks))
    }

    pub fn active_tasks_count(&self) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE status = 'in_progress'",
            [],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn tasks_created_today_count(&self) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE date(created_at, 'unixepoch') = date('now')",
            [],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::TempDir;

    #[test]
    fn tasks_and_runs_crud_roundtrip_and_redaction() {
        let db = Database::open_in_memory().unwrap();
        let now = now_unix();
        let task = TaskRecord {
            id: "task-001".into(),
            title: "Security Audit · Proovexa".into(),
            project_id: Some("proovexa".into()),
            goal_prompt: "Audit Proovexa with sk-secretkey12345".into(),
            assigned_agent_id: Some("sec-audit-codex".into()),
            participating_agents: vec!["sec-audit-codex".into(), "sec-audit-claude".into()],
            status: TaskStatus::InProgress,
            priority: TaskPriority::High,
            scheduled_at: None,
            started_at: Some(now),
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now,
            updated_at: now,
        };
        let saved = db.upsert_task(&task).unwrap();
        assert!(!saved.goal_prompt.contains("sk-secret"));
        assert_eq!(db.active_tasks_count().unwrap(), 1);
        assert_eq!(db.tasks_created_today_count().unwrap(), 1);

        let run = TaskRunRecord {
            id: "run-001".into(),
            task_id: "task-001".into(),
            agent_id: "sec-audit-codex".into(),
            adapter: Some(ExternalAdapterKind::Codex),
            status: TaskStatus::Done,
            focus_area: "Auth".into(),
            started_at: now,
            completed_at: Some(now + 2),
            exit_code: Some(0),
            log_lines: vec!["key AIzaSySecretKey123456 leaked".into()],
            log_path: None,
            parse_warning: None,
        };
        db.upsert_task_run(&run).unwrap();
        let runs = db.list_task_runs("task-001").unwrap();
        assert_eq!(runs.len(), 1);
        assert!(!runs[0].log_lines[0].contains("AIzaSy"));
        assert!(runs[0].log_lines[0].contains("[REDACTED]"));

        let updated = db
            .update_task_status(
                "task-001",
                TaskStatus::AwaitingApproval,
                Some(now + 5),
                Some("Ready for Sheets"),
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.status, TaskStatus::AwaitingApproval);
        assert_eq!(db.active_tasks_count().unwrap(), 0);
    }

    #[test]
    fn migrates_v3_database_preserving_projects() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("v3.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE projects (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    root_path TEXT NOT NULL,
                    git_connected INTEGER NOT NULL DEFAULT 0,
                    default_access TEXT NOT NULL DEFAULT 'read_only',
                    description TEXT NOT NULL DEFAULT '',
                    brain_doc TEXT,
                    linked_agents TEXT NOT NULL DEFAULT '[]',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                INSERT INTO projects (id, name, root_path, created_at, updated_at)
                VALUES ('proovexa', 'Proovexa', '/tmp', 1000, 1000);
                PRAGMA user_version = 3;",
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.list_projects().unwrap().len(), 1);
        assert!(db.list_tasks().unwrap().is_empty());
    }

    #[test]
    fn recovers_orphaned_in_progress_tasks_and_runs() {
        let db = Database::open_in_memory().unwrap();
        let now = now_unix();
        db.upsert_task(&TaskRecord {
            id: "task-orphan".into(),
            title: "Orphaned audit".into(),
            project_id: None,
            goal_prompt: "Audit".into(),
            assigned_agent_id: Some("codex".into()),
            participating_agents: vec!["codex".into()],
            status: TaskStatus::InProgress,
            priority: TaskPriority::High,
            scheduled_at: None,
            started_at: Some(now - 60),
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now - 60,
            updated_at: now - 60,
        })
        .unwrap();
        db.upsert_task_run(&TaskRunRecord {
            id: "task-orphan-run-1".into(),
            task_id: "task-orphan".into(),
            agent_id: "codex".into(),
            adapter: Some(ExternalAdapterKind::Codex),
            status: TaskStatus::InProgress,
            focus_area: "Auth".into(),
            started_at: now - 60,
            completed_at: None,
            exit_code: None,
            log_lines: vec!["started".into()],
            log_path: None,
            parse_warning: None,
        })
        .unwrap();

        let (runs, tasks) = db.recover_orphaned_runs(now).unwrap();
        assert_eq!(runs, 1);
        assert_eq!(tasks, 1);

        let task = db.get_task("task-orphan").unwrap().unwrap();
        assert_eq!(task.status, TaskStatus::Failed);
        assert_eq!(task.summary.as_deref(), Some("Interrupted by runtime restart"));

        let run_list = db.list_task_runs("task-orphan").unwrap();
        assert_eq!(run_list[0].status, TaskStatus::Failed);
        assert!(run_list[0]
            .log_lines
            .iter()
            .any(|l| l == "Interrupted by runtime restart"));
    }
}
