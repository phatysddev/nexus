use crate::db::{Database, DbError, now_unix};
use crate::domain::schedule::*;
use crate::redact::redact;
use rusqlite::params;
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
