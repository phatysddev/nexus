use std::fs;
use std::path::Path;

use rusqlite::{OptionalExtension, params};

use super::sqlite::{Database, Result, now_unix};
use crate::domain::project::{Project, ProjectPermissionMode, WorkspaceAccess};

fn parse_linked_agents(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

fn row_to_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    let access_raw: String = row.get(4)?;
    let linked_raw: String = row.get(7)?;
    let permission_raw: String = row.get(10)?;

    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        root_path: row.get(2)?,
        git_connected: row.get::<_, i64>(3)? != 0,
        git_branch: None,
        default_access: WorkspaceAccess::parse(&access_raw),
        permission_mode: ProjectPermissionMode::parse(&permission_raw),
        description: row.get(5)?,
        brain_doc: row.get(6)?,
        linked_agents: parse_linked_agents(&linked_raw),
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn with_live_git_status(mut project: Project) -> Project {
    let (connected, branch) = detect_git_status(Path::new(&project.root_path));
    project.git_connected |= connected;
    project.git_branch = branch;
    project
}

/// Inspects `<root_path>/.git` without spawning git subprocesses.
/// Supports standard `.git/` directories and `.git` gitdir pointer files (worktrees).
pub fn detect_git_status(root_path: &Path) -> (bool, Option<String>) {
    let dot_git = root_path.join(".git");
    if !dot_git.exists() {
        return (false, None);
    }

    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else if dot_git.is_file() {
        let Ok(pointer) = fs::read_to_string(&dot_git) else {
            return (true, None);
        };
        let Some(raw_gitdir) = pointer.trim().strip_prefix("gitdir:") else {
            return (true, None);
        };
        let gitdir = Path::new(raw_gitdir.trim());
        let resolved = if gitdir.is_absolute() {
            gitdir.to_path_buf()
        } else {
            root_path.join(gitdir)
        };
        resolved.join("HEAD")
    } else {
        return (false, None);
    };

    let Ok(head) = fs::read_to_string(head_path) else {
        return (true, None);
    };
    let head = head.trim();
    if let Some(ref_path) = head.strip_prefix("ref:") {
        let ref_path = ref_path.trim();
        let branch = ref_path
            .strip_prefix("refs/heads/")
            .unwrap_or(ref_path)
            .to_string();
        return (true, Some(branch));
    }

    if head.is_empty() {
        (true, None)
    } else {
        let short: String = head.chars().take(7).collect();
        (true, Some(format!("detached@{short}")))
    }
}

impl Database {
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, root_path, git_connected, default_access, description,
                    brain_doc, linked_agents, created_at, updated_at, permission_mode
             FROM projects
             ORDER BY updated_at DESC, name ASC",
        )?;
        let rows = stmt.query_map([], row_to_project)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(with_live_git_status(row?));
        }
        Ok(out)
    }

    pub fn get_project(&self, id: &str) -> Result<Option<Project>> {
        Ok(self.get_stored_project(id)?.map(with_live_git_status))
    }

    fn get_stored_project(&self, id: &str) -> Result<Option<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, root_path, git_connected, default_access, description,
                    brain_doc, linked_agents, created_at, updated_at, permission_mode
             FROM projects
             WHERE id = ?1",
        )?;
        stmt.query_row([id], row_to_project)
            .optional()
            .map_err(Into::into)
    }

    pub fn upsert_project(&self, project: &Project) -> Result<Project> {
        self.write_project(project).map(with_live_git_status)
    }

    /// Use the Git snapshot already taken by the save operation.
    pub(crate) fn upsert_project_with_inspected_git(&self, project: &Project) -> Result<Project> {
        let mut saved = self.write_project(project)?;
        saved.git_branch.clone_from(&project.git_branch);
        Ok(saved)
    }

    fn write_project(&self, project: &Project) -> Result<Project> {
        let now = now_unix();
        let existing_created: Option<i64> = self
            .conn
            .query_row(
                "SELECT created_at FROM projects WHERE id = ?1",
                [&project.id],
                |row| row.get(0),
            )
            .optional()?;
        let created_at = existing_created.unwrap_or(if project.created_at > 0 {
            project.created_at
        } else {
            now
        });
        let updated_at = now;
        let linked_json =
            serde_json::to_string(&project.linked_agents).unwrap_or_else(|_| "[]".to_string());

        self.conn.execute(
            "INSERT INTO projects (
                id, name, root_path, git_connected, default_access, permission_mode, description,
                brain_doc, linked_agents, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                root_path = excluded.root_path,
                git_connected = excluded.git_connected,
                default_access = excluded.default_access,
                permission_mode = excluded.permission_mode,
                description = excluded.description,
                brain_doc = excluded.brain_doc,
                linked_agents = excluded.linked_agents,
                updated_at = excluded.updated_at",
            params![
                project.id,
                project.name,
                project.root_path,
                i64::from(project.git_connected),
                project.default_access.as_str(),
                project.permission_mode.as_str(),
                project.description,
                project.brain_doc,
                linked_json,
                created_at,
                updated_at,
            ],
        )?;

        self.get_stored_project(&project.id)?
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    pub fn update_project_permission(
        &self,
        id: &str,
        permission_mode: ProjectPermissionMode,
    ) -> Result<Option<Project>> {
        let affected = self.conn.execute(
            "UPDATE projects
             SET permission_mode = ?2,
                 default_access = CASE WHEN default_access = 'read_only' THEN 'direct' ELSE default_access END,
                 updated_at = ?3
             WHERE id = ?1",
            params![id, permission_mode.as_str(), now_unix()],
        )?;
        if affected == 0 {
            return Ok(None);
        }
        self.get_project(id)
    }

    pub fn delete_project(&self, id: &str) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM chat_threads WHERE project_id = ?1", [id])?;
        let affected = tx.execute("DELETE FROM projects WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::TempDir;

    #[test]
    fn projects_crud_roundtrip_and_git_detection() {
        let dir = TempDir::new().unwrap();
        let repo_dir = dir.path().join("proovexa");
        fs::create_dir_all(repo_dir.join(".git")).unwrap();
        fs::write(repo_dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let (git_connected, branch) = detect_git_status(&repo_dir);
        assert!(git_connected);
        assert_eq!(branch.as_deref(), Some("main"));

        let db = Database::open_in_memory().unwrap();
        let project = Project {
            id: "proovexa".into(),
            name: "Proovexa".into(),
            root_path: repo_dir.display().to_string(),
            git_connected,
            git_branch: branch,
            default_access: WorkspaceAccess::ReadOnly,
            permission_mode: ProjectPermissionMode::Ask,
            description: "Security audit target".into(),
            brain_doc: Some("projects/proovexa.md".into()),
            linked_agents: vec!["sec-audit-codex".into()],
            created_at: 0,
            updated_at: 0,
        };

        let saved = db.upsert_project(&project).unwrap();
        assert_eq!(saved.id, "proovexa");
        assert!(saved.git_connected);
        assert_eq!(saved.git_branch.as_deref(), Some("main"));
        assert_eq!(saved.default_access, WorkspaceAccess::ReadOnly);
        assert_eq!(saved.linked_agents, ["sec-audit-codex"]);
        assert!(saved.created_at > 0);

        let list = db.list_projects().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Proovexa");

        let mut updated = saved.clone();
        updated.default_access = WorkspaceAccess::Worktree;
        updated.description = "Updated description".into();
        let re_saved = db.upsert_project(&updated).unwrap();
        assert_eq!(re_saved.created_at, saved.created_at);
        assert_eq!(re_saved.default_access, WorkspaceAccess::Worktree);

        assert!(db.delete_project("proovexa").unwrap());
        assert!(db.list_projects().unwrap().is_empty());
    }

    #[test]
    fn inspected_save_uses_snapshot_and_reads_refresh_the_branch() {
        let dir = TempDir::new().unwrap();
        let git = dir.path().join(".git");
        fs::create_dir(&git).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/snapshot\n").unwrap();
        let (git_connected, git_branch) = detect_git_status(dir.path());
        let project = Project {
            id: "project".into(),
            name: "Project".into(),
            root_path: dir.path().display().to_string(),
            git_connected,
            git_branch,
            default_access: WorkspaceAccess::ReadOnly,
            permission_mode: ProjectPermissionMode::Ask,
            description: String::new(),
            brain_doc: None,
            linked_agents: Vec::new(),
            created_at: 0,
            updated_at: 0,
        };
        fs::write(git.join("HEAD"), "ref: refs/heads/current\n").unwrap();

        let db = Database::open_in_memory().unwrap();
        let saved = db.upsert_project_with_inspected_git(&project).unwrap();
        assert_eq!(saved.git_branch.as_deref(), Some("snapshot"));
        let current = db.get_project(&project.id).unwrap().unwrap();
        assert_eq!(current.git_branch.as_deref(), Some("current"));
        assert_eq!(db.list_projects().unwrap(), [current]);

        fs::remove_dir_all(git).unwrap();
        let current = db.get_project(&project.id).unwrap().unwrap();
        assert!(current.git_connected);
        assert_eq!(current.git_branch, None);
    }

    #[test]
    fn migrates_v2_database_and_preserves_existing_rows() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("v2.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE api_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL,
                    provider TEXT NOT NULL,
                    model TEXT NOT NULL,
                    tier TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    input_tokens INTEGER NOT NULL DEFAULT 0,
                    cached_tokens INTEGER NOT NULL DEFAULT 0,
                    output_tokens INTEGER NOT NULL DEFAULT 0,
                    images INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0
                );
                CREATE TABLE messages (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL,
                    conversation_id TEXT NOT NULL,
                    role TEXT NOT NULL,
                    content TEXT NOT NULL,
                    model TEXT,
                    agent TEXT,
                    cost_usd REAL NOT NULL DEFAULT 0
                );
                INSERT INTO messages (ts, conversation_id, role, content, cost_usd)
                VALUES (1000, 'c1', 'user', 'preserved', 0.0);
                PRAGMA user_version = 2;",
            )
            .unwrap();
        }

        let db = Database::open(&db_path).unwrap();
        assert_eq!(db.message_count().unwrap(), 1);
        assert!(db.list_projects().unwrap().is_empty());
    }

    #[test]
    fn detects_worktree_gitdir_pointer() {
        let dir = TempDir::new().unwrap();
        let actual_git = dir.path().join("actual-git");
        fs::create_dir_all(&actual_git).unwrap();
        fs::write(actual_git.join("HEAD"), "ref: refs/heads/feat/audit\n").unwrap();

        let worktree_dir = dir.path().join("wt");
        fs::create_dir_all(&worktree_dir).unwrap();
        fs::write(
            worktree_dir.join(".git"),
            format!("gitdir: {}\n", actual_git.display()),
        )
        .unwrap();

        let (connected, branch) = detect_git_status(&worktree_dir);
        assert!(connected);
        assert_eq!(branch.as_deref(), Some("feat/audit"));
    }
}
