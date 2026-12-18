use crate::{
    db::{Database, Result, now_unix},
    orchestrator::worktree::{Diff, WorktreeManager},
};
use rusqlite::params;
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRecord {
    pub run_id: String,
    pub project_id: String,
    pub branch_name: String,
    pub worktree_path: String,
    pub status: String,
    pub approval_id: Option<i64>,
    pub files_changed: i64,
    pub insertions: i64,
    pub deletions: i64,
    #[serde(skip)]
    pub manager: WorktreeManager,
}
impl Database {
    pub fn open_worktrees(&self) -> Result<Vec<WorktreeRecord>> {
        let mut stmt = self.conn().prepare(
            "SELECT run_id, project_id, branch_name, worktree_path, status, approval_id,
                    files_changed, insertions, deletions, repo_path, base
             FROM worktrees WHERE cleaned_at IS NULL ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(WorktreeRecord {
                run_id: r.get(0)?,
                project_id: r.get(1)?,
                branch_name: r.get(2)?,
                worktree_path: r.get(3)?,
                status: r.get(4)?,
                approval_id: r.get(5)?,
                files_changed: r.get(6)?,
                insertions: r.get(7)?,
                deletions: r.get(8)?,
                manager: WorktreeManager {
                    repo: r.get::<_, String>(9)?.into(),
                    path: r.get::<_, String>(3)?.into(),
                    branch: r.get(2)?,
                    base: r.get(10)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn track_tree(&self, run: &str, project: &str, m: &WorktreeManager) -> Result<()> {
        self.conn().execute(
            "INSERT INTO worktrees(run_id, project_id, branch_name, worktree_path,
                                    repo_path, base, status, created_at)
             VALUES(?,?,?,?,?,?,'active',?)",
            params![
                run,
                project,
                m.branch,
                m.path.to_string_lossy(),
                m.repo.to_string_lossy(),
                m.base,
                now_unix()
            ],
        )?;
        Ok(())
    }
    pub fn interrupt_trees(&self) -> Result<()> {
        self.conn().execute(
            "UPDATE worktrees SET status='orphaned' WHERE status='active'",
            [],
        )?;
        Ok(())
    }
    pub fn review_tree(&self, run: &str, d: &Diff, id: i64) -> Result<()> {
        let changed = self.conn().execute(
            "UPDATE worktrees SET status='awaiting_approval', approval_id=?,
                    files_changed=?, insertions=?, deletions=?
             WHERE run_id=? AND status='active'",
            params![
                id,
                d.files.len() as i64,
                d.insertions as i64,
                d.deletions as i64,
                run
            ],
        )?;
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows.into());
        }
        Ok(())
    }
    pub fn tree_status(&self, run: &str, status: &str, clean: bool) -> Result<()> {
        self.conn().execute(
            "UPDATE worktrees SET status=?,cleaned_at=? WHERE run_id=?",
            params![status, clean.then(now_unix), run],
        )?;
        Ok(())
    }
}
