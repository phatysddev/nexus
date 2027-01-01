use rusqlite::{OptionalExtension, params};

use super::sqlite::{Database, Result, now_unix};
use crate::domain::agent::ExternalAdapterKind;
use crate::domain::task::{
    AcceptanceStatus, AssigneeType, SaveSprintInput, SprintRecord, SprintStatus, TaskPriority,
    TaskRecord, TaskRunRecord, TaskStatus, UpdateTaskInput,
};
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

const TASK_COLUMNS: &str =
    "id, title, project_id, goal_prompt, assigned_agent_id, participating_agents,
    status, priority, scheduled_at, started_at, completed_at,
    output_artifact_path, approval_id, summary, created_at, updated_at,
    sprint_id, due_date, assignee_type, assignee_id, acceptance_status, position";

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    let participating_raw: String = row.get(5)?;
    let status_raw: String = row.get(6)?;
    let priority_raw: String = row.get(7)?;
    let assignee_type_raw: Option<String> = row.get(18)?;
    let acceptance_raw: Option<String> = row.get(20)?;
    let position: Option<i64> = row.get(21)?;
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
        sprint_id: row.get(16)?,
        due_date: row.get(17)?,
        assignee_type: assignee_type_raw
            .as_deref()
            .map(AssigneeType::parse)
            .unwrap_or_default(),
        assignee_id: row.get(19)?,
        acceptance_status: acceptance_raw
            .as_deref()
            .map(AcceptanceStatus::parse)
            .unwrap_or_default(),
        position: position.unwrap_or(0),
    })
}

fn row_to_sprint(row: &rusqlite::Row<'_>) -> rusqlite::Result<SprintRecord> {
    let status_raw: String = row.get(6)?;
    Ok(SprintRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        goal: row.get(3)?,
        start_date: row.get(4)?,
        end_date: row.get(5)?,
        status: SprintStatus::parse(&status_raw),
        created_at: row.get(7)?,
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
        let sql = format!(
            "SELECT {TASK_COLUMNS} FROM tasks ORDER BY position ASC, updated_at DESC, created_at DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_to_task)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_tasks_filtered(
        &self,
        project_id: Option<&str>,
        sprint_id: Option<&str>,
        status: Option<&str>,
    ) -> Result<Vec<TaskRecord>> {
        let mut out = self.list_tasks()?;
        if let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty()) {
            out.retain(|t| t.project_id.as_deref() == Some(pid));
        }
        if let Some(sid) = sprint_id.map(str::trim).filter(|s| !s.is_empty()) {
            if sid.eq_ignore_ascii_case("backlog") || sid.eq_ignore_ascii_case("none") {
                out.retain(|t| t.sprint_id.is_none());
            } else {
                out.retain(|t| t.sprint_id.as_deref() == Some(sid));
            }
        }
        if let Some(st) = status.map(str::trim).filter(|s| !s.is_empty()) {
            let want = TaskStatus::parse(st);
            out.retain(|t| t.status == want);
        }
        Ok(out)
    }

    pub fn get_task(&self, id: &str) -> Result<Option<TaskRecord>> {
        let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        stmt.query_row([id], row_to_task)
            .optional()
            .map_err(Into::into)
    }

    pub(crate) fn delete_task(&self, id: &str) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let deleted = tx.execute("DELETE FROM tasks WHERE id = ?1", [id])? != 0;
        if deleted {
            tx.execute("DELETE FROM task_runs WHERE task_id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(deleted)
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
        let assignee_id = task
            .assignee_id
            .clone()
            .or_else(|| task.assigned_agent_id.clone());
        let assignee_type = if task.assignee_id.is_none() && task.assigned_agent_id.is_some() {
            AssigneeType::Agent
        } else {
            task.assignee_type
        };

        self.conn.execute(
            "INSERT INTO tasks (
                id, title, project_id, goal_prompt, assigned_agent_id, participating_agents,
                status, priority, scheduled_at, started_at, completed_at,
                output_artifact_path, approval_id, summary, created_at, updated_at,
                sprint_id, due_date, assignee_type, assignee_id, acceptance_status, position
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)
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
                updated_at = excluded.updated_at,
                sprint_id = excluded.sprint_id,
                due_date = excluded.due_date,
                assignee_type = excluded.assignee_type,
                assignee_id = excluded.assignee_id,
                acceptance_status = excluded.acceptance_status,
                position = excluded.position",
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
                task.sprint_id,
                task.due_date,
                assignee_type.as_str(),
                assignee_id,
                task.acceptance_status.as_str(),
                task.position,
            ],
        )?;

        self.get_task(&task.id)?
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    pub fn update_task_fields(
        &self,
        id: &str,
        input: &UpdateTaskInput,
    ) -> Result<Option<TaskRecord>> {
        let Some(mut task) = self.get_task(id)? else {
            return Ok(None);
        };
        if let Some(ref title) = input.title {
            task.title = redact(title).into_owned();
        }
        if let Some(ref goal) = input.goal_prompt {
            task.goal_prompt = redact(goal).into_owned();
        }
        if let Some(priority) = input.priority {
            task.priority = priority;
        }
        if let Some(ref sprint_opt) = input.sprint_id {
            task.sprint_id = sprint_opt.clone();
        }
        if let Some(ref due_opt) = input.due_date {
            task.due_date = due_opt.clone();
        }
        if let Some(atype) = input.assignee_type {
            task.assignee_type = atype;
        }
        if let Some(ref aid_opt) = input.assignee_id {
            task.assignee_id = aid_opt.clone();
            if task.assignee_type == AssigneeType::Agent {
                task.assigned_agent_id = aid_opt.clone();
            } else {
                task.assigned_agent_id = None;
            }
        }
        if let Some(pos) = input.position {
            task.position = pos;
        }
        self.upsert_task(&task).map(Some)
    }

    pub fn move_task_status(
        &self,
        id: &str,
        status: TaskStatus,
        position: Option<i64>,
    ) -> Result<Option<TaskRecord>> {
        let now = now_unix();
        let completed_at = match status {
            TaskStatus::Done | TaskStatus::Failed | TaskStatus::Cancelled => Some(now),
            _ => None,
        };
        let affected = self.conn.execute(
            "UPDATE tasks
             SET status = ?2,
                 position = COALESCE(?3, position),
                 completed_at = COALESCE(?4, completed_at),
                 acceptance_status = CASE WHEN ?2 = 'in_review' THEN 'pending' ELSE acceptance_status END,
                 updated_at = ?5
             WHERE id = ?1",
            params![id, status.as_str(), position, completed_at, now],
        )?;
        if affected == 0 {
            return Ok(None);
        }
        self.get_task(id)
    }

    pub fn accept_task(&self, id: &str) -> Result<Option<TaskRecord>> {
        let now = now_unix();
        let affected = self.conn.execute(
            "UPDATE tasks
             SET status = 'done',
                 acceptance_status = 'accepted',
                 completed_at = COALESCE(completed_at, ?2),
                 updated_at = ?2
             WHERE id = ?1",
            params![id, now],
        )?;
        if affected == 0 {
            return Ok(None);
        }
        self.get_task(id)
    }

    pub fn find_task_by_approval_id(&self, approval_id: i64) -> Result<Option<TaskRecord>> {
        let sql = format!(
            "SELECT {TASK_COLUMNS} FROM tasks WHERE approval_id = ?1 ORDER BY updated_at DESC LIMIT 1"
        );
        self.conn
            .query_row(&sql, params![approval_id], row_to_task)
            .optional()
            .map_err(Into::into)
    }

    pub fn list_sprints(&self, project_id: Option<&str>) -> Result<Vec<SprintRecord>> {
        let sql = if project_id.is_some() {
            "SELECT id, project_id, name, goal, start_date, end_date, status, created_at
             FROM sprints WHERE project_id = ?1
             ORDER BY CASE status WHEN 'active' THEN 0 WHEN 'planned' THEN 1 ELSE 2 END, created_at DESC"
        } else {
            "SELECT id, project_id, name, goal, start_date, end_date, status, created_at
             FROM sprints
             ORDER BY CASE status WHEN 'active' THEN 0 WHEN 'planned' THEN 1 ELSE 2 END, created_at DESC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let out = if let Some(pid) = project_id {
            stmt.query_map(params![pid], row_to_sprint)?
                .collect::<std::result::Result<Vec<_>, _>>()?
        } else {
            stmt.query_map([], row_to_sprint)?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        Ok(out)
    }

    pub fn save_sprint(&self, input: &SaveSprintInput) -> Result<SprintRecord> {
        let now = now_unix();
        let id = input.id.clone().unwrap_or_else(|| {
            let slug: String = input
                .name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            let trimmed = slug.trim_matches('-');
            let base = if trimmed.is_empty() {
                "sprint"
            } else {
                trimmed
            };
            format!("{base}-{now}")
        });
        let status = input.status.unwrap_or(SprintStatus::Planned);
        let goal = redact(input.goal.as_deref().unwrap_or("")).into_owned();
        let name = redact(&input.name).into_owned();

        self.conn.execute(
            "INSERT INTO sprints (id, project_id, name, goal, start_date, end_date, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                project_id = excluded.project_id,
                name = excluded.name,
                goal = excluded.goal,
                start_date = excluded.start_date,
                end_date = excluded.end_date,
                status = excluded.status",
            params![
                id,
                input.project_id,
                name,
                goal,
                input.start_date,
                input.end_date,
                status.as_str(),
                now,
            ],
        )?;
        self.conn
            .query_row(
                "SELECT id, project_id, name, goal, start_date, end_date, status, created_at
                 FROM sprints WHERE id = ?1",
                params![id],
                row_to_sprint,
            )
            .map_err(Into::into)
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
        let clean_warning = run.parse_warning.as_deref().map(|w| redact(w).into_owned());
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
        let mut stmt = self
            .conn
            .prepare("SELECT id, log_lines FROM task_runs WHERE status = 'in_progress'")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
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

    /// Reconciles any `task_runs` still `in_progress` during `emergency_stop_all()`.
    pub fn cancel_in_progress_runs_for_emergency_stop(&self, now: i64) -> Result<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, log_lines FROM task_runs WHERE status = 'in_progress'")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut active_runs = Vec::new();
        for row in rows {
            active_runs.push(row?);
        }
        drop(stmt);

        let mut cancelled = 0usize;
        for (run_id, logs_raw) in active_runs {
            let mut logs = parse_string_vec(&logs_raw);
            logs.push("Interrupted by Global Emergency Stop.".to_string());
            let logs_json = serde_json::to_string(&logs).unwrap_or_else(|_| "[]".into());
            let changed = self.conn.execute(
                "UPDATE task_runs
                 SET status = 'emergency_stopped',
                     completed_at = COALESCE(completed_at, ?2),
                     log_lines = ?3
                 WHERE id = ?1 AND status = 'in_progress'",
                params![run_id, now, logs_json],
            )?;
            cancelled += changed;
        }
        Ok(cancelled)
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
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Agent,
            assignee_id: Some("sec-audit-codex".into()),
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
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

        let other = db
            .upsert_task(&TaskRecord {
                id: "task-002".into(),
                ..task
            })
            .unwrap();
        assert!(db.delete_task("task-001").unwrap());
        assert!(db.get_task("task-001").unwrap().is_none());
        assert!(db.list_task_runs("task-001").unwrap().is_empty());
        assert_eq!(db.get_task("task-002").unwrap().unwrap().id, other.id);
        assert!(!db.delete_task("task-001").unwrap());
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
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Agent,
            assignee_id: Some("codex".into()),
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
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
        assert_eq!(
            task.summary.as_deref(),
            Some("Interrupted by runtime restart")
        );

        let run_list = db.list_task_runs("task-orphan").unwrap();
        assert_eq!(run_list[0].status, TaskStatus::Failed);
        assert!(
            run_list[0]
                .log_lines
                .iter()
                .any(|l| l == "Interrupted by runtime restart")
        );
    }

    #[test]
    fn round3_sprint_lifecycle_and_acceptance_transitions() {
        let db = Database::open_in_memory().unwrap();
        let now = now_unix();
        let sprint = db
            .save_sprint(&SaveSprintInput {
                id: Some("sprint-04".into()),
                project_id: "proovexa".into(),
                name: "Sprint 04".into(),
                goal: Some("Hardening & Audit".into()),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-14".into()),
                status: Some(SprintStatus::Active),
            })
            .unwrap();
        assert_eq!(db.list_sprints(Some("proovexa")).unwrap().len(), 1);

        let task = db
            .upsert_task(&TaskRecord {
                id: "t-r3".into(),
                title: "Security Audit".into(),
                project_id: Some("proovexa".into()),
                goal_prompt: "Audit repo".into(),
                assigned_agent_id: Some("codex".into()),
                participating_agents: vec!["codex".into()],
                status: TaskStatus::InProgress,
                priority: TaskPriority::High,
                scheduled_at: None,
                started_at: Some(now),
                completed_at: None,
                output_artifact_path: None,
                approval_id: Some(77),
                summary: None,
                created_at: now,
                updated_at: now,
                sprint_id: Some(sprint.id.clone()),
                due_date: Some("2026-12-12".into()),
                assignee_type: AssigneeType::Agent,
                assignee_id: Some("codex".into()),
                acceptance_status: AcceptanceStatus::Pending,
                position: 0,
            })
            .unwrap();
        assert_eq!(task.sprint_id.as_deref(), Some("sprint-04"));
        assert_eq!(db.find_task_by_approval_id(77).unwrap().unwrap().id, "t-r3");

        let blocked = db
            .move_task_status("t-r3", TaskStatus::Blocked, Some(1))
            .unwrap()
            .unwrap();
        assert_eq!(blocked.status, TaskStatus::Blocked);

        let in_review = db
            .move_task_status("t-r3", TaskStatus::InReview, Some(2))
            .unwrap()
            .unwrap();
        assert_eq!(in_review.status, TaskStatus::InReview);
        assert_eq!(in_review.acceptance_status, AcceptanceStatus::Pending);

        let accepted = db.accept_task("t-r3").unwrap().unwrap();
        assert_eq!(accepted.status, TaskStatus::Done);
        assert_eq!(accepted.acceptance_status, AcceptanceStatus::Accepted);

        let sprint_tasks = db
            .list_tasks_filtered(Some("proovexa"), Some("sprint-04"), Some("done"))
            .unwrap();
        assert_eq!(sprint_tasks.len(), 1);
    }
}
