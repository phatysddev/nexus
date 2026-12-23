use crate::{
    db::{Database, Result, now_unix},
    orchestrator::worktree::{Diff, WorktreeManager},
};
use rusqlite::{OptionalExtension, Row, params};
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

const SELECT_OPEN_WORKTREES: &str =
    "SELECT run_id, project_id, branch_name, worktree_path, status, approval_id,
            files_changed, insertions, deletions, repo_path, base
     FROM worktrees WHERE cleaned_at IS NULL";

fn row_to_worktree(row: &Row<'_>) -> rusqlite::Result<WorktreeRecord> {
    let branch_name: String = row.get(2)?;
    let worktree_path: String = row.get(3)?;
    let manager = WorktreeManager {
        repo: row.get::<_, String>(9)?.into(),
        path: worktree_path.as_str().into(),
        branch: branch_name.clone(),
        base: row.get(10)?,
    };
    Ok(WorktreeRecord {
        run_id: row.get(0)?,
        project_id: row.get(1)?,
        branch_name,
        worktree_path,
        status: row.get(4)?,
        approval_id: row.get(5)?,
        files_changed: row.get(6)?,
        insertions: row.get(7)?,
        deletions: row.get(8)?,
        manager,
    })
}

impl Database {
    pub fn open_worktrees(&self) -> Result<Vec<WorktreeRecord>> {
        let mut stmt = self
            .conn()
            .prepare(&format!("{SELECT_OPEN_WORKTREES} ORDER BY created_at DESC"))?;
        let rows = stmt.query_map([], row_to_worktree)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn get_open_worktree(&self, run: &str) -> Result<Option<WorktreeRecord>> {
        Ok(self
            .conn()
            .query_row(
                &format!("{SELECT_OPEN_WORKTREES} AND run_id = ?1"),
                [run],
                row_to_worktree,
            )
            .optional()?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_lookup_maps_open_records_and_excludes_cleaned_runs() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("nexus.db")).unwrap();
        let manager = WorktreeManager {
            repo: dir.path().join("repo"),
            path: dir.path().join("worktree"),
            branch: "branch".into(),
            base: "HEAD".into(),
        };
        db.track_tree("other-run", "project", &manager).unwrap();
        db.track_tree("requested-run", "project", &manager).unwrap();

        let keyed = db.get_open_worktree("requested-run").unwrap().unwrap();
        let listed = db
            .open_worktrees()
            .unwrap()
            .into_iter()
            .find(|row| row.run_id == "requested-run")
            .unwrap();
        assert_eq!(
            serde_json::to_value(&keyed).unwrap(),
            serde_json::to_value(&listed).unwrap()
        );
        assert_eq!(keyed.manager.repo, manager.repo);
        assert_eq!(keyed.manager.path, manager.path);
        assert_eq!(keyed.manager.branch, manager.branch);
        assert_eq!(keyed.manager.base, manager.base);

        db.tree_status("requested-run", "discarded", true).unwrap();
        assert!(db.get_open_worktree("requested-run").unwrap().is_none());
        assert!(db.get_open_worktree("other-run").unwrap().is_some());
    }
}
