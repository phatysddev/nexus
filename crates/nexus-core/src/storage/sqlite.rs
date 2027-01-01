//! SQLite persistence: API usage log, message history, and the Budget Guard.

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use rusqlite::ffi::sqlite3_auto_extension;
use sqlite_vec::sqlite3_vec_init;

static SQLITE_VEC_INIT: Once = Once::new();

#[allow(clippy::missing_transmute_annotations)]
pub(crate) fn ensure_sqlite_vec_registered() {
    SQLITE_VEC_INIT.call_once(|| unsafe {
        let init_fn: unsafe extern "C" fn(
            *mut rusqlite::ffi::sqlite3,
            *mut *mut std::ffi::c_char,
            *const rusqlite::ffi::sqlite3_api_routines,
        ) -> std::os::raw::c_int = std::mem::transmute(sqlite3_vec_init as *const ());
        sqlite3_auto_extension(Some(init_fn));
    });
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("SQLite backup did not complete within the retry budget")]
    BackupIncomplete,
    #[error("SQLite integrity check failed")]
    Integrity,
    #[error("approval #{0} is already resolved or executing")]
    ApprovalConflict(i64),
    #[error("invalid approval execution arguments")]
    InvalidApprovalArguments,
    #[error("invalid approval delivery metadata")]
    InvalidApprovalDelivery,
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not access database path {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, DbError>;

const WORKTREE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS worktrees (
    id             INTEGER PRIMARY KEY,
    run_id         TEXT UNIQUE NOT NULL,
    project_id     TEXT NOT NULL,
    branch_name    TEXT NOT NULL,
    worktree_path  TEXT NOT NULL,
    repo_path      TEXT NOT NULL,
    base           TEXT NOT NULL,
    approval_id    INTEGER UNIQUE,
    status         TEXT NOT NULL CHECK(status IN ('active','awaiting_approval','applied','discarded','orphaned')),
    files_changed  INTEGER NOT NULL DEFAULT 0,
    insertions     INTEGER NOT NULL DEFAULT 0,
    deletions      INTEGER NOT NULL DEFAULT 0,
    created_at     INTEGER NOT NULL,
    cleaned_at     INTEGER
);
"#;

const LEGACY_APPROVALS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS approvals (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id       TEXT    NOT NULL,
    agent_id     TEXT    NOT NULL,
    project_name TEXT    NOT NULL DEFAULT 'Personal Workspace',
    server_id    TEXT    NOT NULL,
    tool_name    TEXT    NOT NULL,
    action_label TEXT    NOT NULL,
    destination  TEXT    NOT NULL,
    risk_level   TEXT    NOT NULL,
    status       TEXT    NOT NULL DEFAULT 'pending',
    payload_json TEXT    NOT NULL DEFAULT '{}',
    created_at   INTEGER NOT NULL,
    resolved_at  INTEGER
);
CREATE INDEX IF NOT EXISTS idx_approvals_status_created ON approvals(status, created_at DESC);
"#;

/// Adds `origin` / `source_label` to `approvals` (idempotent) and classifies legacy rows that
/// are linked to a chat thread as `chat_inline`. Every other row stays `autonomous`, so no
/// pending request can disappear from the global inbox after an upgrade.
fn ensure_approval_origin_columns(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    let mut stmt = tx.prepare("SELECT name FROM pragma_table_info('approvals')")?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(stmt);
    if columns.is_empty() {
        return Ok(());
    }
    if !columns.iter().any(|c| c == "origin") {
        tx.execute_batch(
            "ALTER TABLE approvals ADD COLUMN origin TEXT NOT NULL DEFAULT 'autonomous';",
        )?;
    }
    if !columns.iter().any(|c| c == "source_label") {
        tx.execute_batch("ALTER TABLE approvals ADD COLUMN source_label TEXT;")?;
    }
    tx.execute_batch(
        "UPDATE approvals SET origin = 'chat_inline', source_label = COALESCE(source_label, 'Chat')
         WHERE origin = 'autonomous' AND (
             id IN (SELECT approval_id FROM chat_approval_messages)
             OR id IN (SELECT approval_id FROM chat_approval_projection WHERE approval_id IS NOT NULL)
         );
         CREATE INDEX IF NOT EXISTS idx_approvals_origin_status
             ON approvals(origin, status, created_at DESC);",
    )?;
    Ok(())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS api_usage (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    ts            INTEGER NOT NULL,              -- unix seconds (UTC)
    provider      TEXT    NOT NULL,
    model         TEXT    NOT NULL,
    tier          TEXT    NOT NULL,
    kind          TEXT    NOT NULL,              -- 'chat' | 'image'
    input_tokens  INTEGER NOT NULL DEFAULT 0,
    cached_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    images        INTEGER NOT NULL DEFAULT 0,
    cost_usd      REAL    NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_api_usage_provider_ts ON api_usage(provider, ts);

CREATE TABLE IF NOT EXISTS messages (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    ts              INTEGER NOT NULL,
    conversation_id TEXT    NOT NULL,
    role            TEXT    NOT NULL,
    content         TEXT    NOT NULL,
    model           TEXT,
    agent           TEXT,
    cost_usd        REAL    NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, id);

CREATE TABLE IF NOT EXISTS audit_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    ts          INTEGER NOT NULL,
    approval_id INTEGER,
    agent_id    TEXT    NOT NULL,
    action      TEXT    NOT NULL,
    outcome     TEXT    NOT NULL,
    detail      TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_log_ts ON audit_log(ts DESC);

CREATE TABLE IF NOT EXISTS job_runs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id      TEXT    NOT NULL,
    agent_id    TEXT    NOT NULL,
    cron        TEXT    NOT NULL,
    status      TEXT    NOT NULL,
    summary     TEXT    NOT NULL,
    started_at  INTEGER NOT NULL,
    finished_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_job_runs_job_finished ON job_runs(job_id, finished_at DESC);

CREATE TABLE IF NOT EXISTS activity_log (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    ts       INTEGER NOT NULL,
    kind     TEXT    NOT NULL,
    agent_id TEXT    NOT NULL,
    title    TEXT    NOT NULL,
    detail   TEXT    NOT NULL,
    status   TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_activity_log_ts ON activity_log(ts DESC);
"#;

const PROJECTS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id              TEXT    PRIMARY KEY,
    name            TEXT    NOT NULL,
    root_path       TEXT    NOT NULL,
    git_connected   INTEGER NOT NULL DEFAULT 0,
    default_access  TEXT    NOT NULL DEFAULT 'read_only',
    permission_mode TEXT    NOT NULL DEFAULT 'ask',
    description     TEXT    NOT NULL DEFAULT '',
    brain_doc       TEXT,
    linked_agents   TEXT    NOT NULL DEFAULT '[]',
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_projects_updated ON projects(updated_at DESC);
"#;

const TASKS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tasks (
    id                   TEXT    PRIMARY KEY,
    title                TEXT    NOT NULL,
    project_id           TEXT,
    goal_prompt          TEXT    NOT NULL,
    assigned_agent_id    TEXT,
    participating_agents TEXT    NOT NULL DEFAULT '[]',
    status               TEXT    NOT NULL DEFAULT 'todo',
    priority             TEXT    NOT NULL DEFAULT 'normal',
    scheduled_at         INTEGER,
    started_at           INTEGER,
    completed_at         INTEGER,
    output_artifact_path TEXT,
    approval_id          INTEGER,
    summary              TEXT,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_tasks_status_updated ON tasks(status, updated_at DESC);

CREATE TABLE IF NOT EXISTS task_runs (
    id           TEXT    PRIMARY KEY,
    task_id      TEXT    NOT NULL,
    agent_id     TEXT    NOT NULL,
    adapter      TEXT,
    status       TEXT    NOT NULL,
    focus_area   TEXT    NOT NULL DEFAULT '',
    started_at   INTEGER NOT NULL,
    completed_at INTEGER,
    exit_code    INTEGER,
    log_lines    TEXT    NOT NULL DEFAULT '[]',
    log_path     TEXT,
    parse_warning TEXT
);
CREATE INDEX IF NOT EXISTS idx_task_runs_task_id ON task_runs(task_id, started_at ASC);
"#;

const BRAIN_INDEX_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS brain_files (
    file_path       TEXT    PRIMARY KEY,
    scope           TEXT    NOT NULL,
    sha256          TEXT    NOT NULL,
    mtime           INTEGER NOT NULL DEFAULT 0,
    embedding_model TEXT,
    embedding_dim   INTEGER,
    indexed_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS brain_chunks (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    file_path      TEXT    NOT NULL,
    scope          TEXT    NOT NULL,
    heading        TEXT    NOT NULL DEFAULT '',
    content        TEXT    NOT NULL,
    token_estimate INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (file_path) REFERENCES brain_files(file_path) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_brain_chunks_file ON brain_chunks(file_path);
CREATE INDEX IF NOT EXISTS idx_brain_chunks_scope ON brain_chunks(scope);

CREATE VIRTUAL TABLE IF NOT EXISTS brain_chunks_fts USING fts5(
    content,
    heading,
    file_path UNINDEXED,
    scope UNINDEXED,
    content='brain_chunks',
    content_rowid='id',
    tokenize='unicode61'
);

CREATE TRIGGER IF NOT EXISTS brain_chunks_ai AFTER INSERT ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts(rowid, content, heading, file_path, scope)
    VALUES (new.id, new.content, new.heading, new.file_path, new.scope);
END;

CREATE TRIGGER IF NOT EXISTS brain_chunks_ad AFTER DELETE ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts(brain_chunks_fts, rowid, content, heading, file_path, scope)
    VALUES ('delete', old.id, old.content, old.heading, old.file_path, old.scope);
END;

CREATE TRIGGER IF NOT EXISTS brain_chunks_au AFTER UPDATE ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts(brain_chunks_fts, rowid, content, heading, file_path, scope)
    VALUES ('delete', old.id, old.content, old.heading, old.file_path, old.scope);
    INSERT INTO brain_chunks_fts(rowid, content, heading, file_path, scope)
    VALUES (new.id, new.content, new.heading, new.file_path, new.scope);
END;

CREATE TABLE IF NOT EXISTS brain_index_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

const BRAIN_TRIGRAM_FTS_SCHEMA: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS brain_chunks_fts_trigram USING fts5(
    content,
    heading,
    file_path UNINDEXED,
    scope UNINDEXED,
    content='brain_chunks',
    content_rowid='id',
    tokenize='trigram'
);

CREATE TRIGGER IF NOT EXISTS brain_chunks_trigram_ai AFTER INSERT ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts_trigram(rowid, content, heading, file_path, scope)
    VALUES (new.id, new.content, new.heading, new.file_path, new.scope);
END;

CREATE TRIGGER IF NOT EXISTS brain_chunks_trigram_ad AFTER DELETE ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts_trigram(brain_chunks_fts_trigram, rowid, content, heading, file_path, scope)
    VALUES ('delete', old.id, old.content, old.heading, old.file_path, old.scope);
END;

CREATE TRIGGER IF NOT EXISTS brain_chunks_trigram_au AFTER UPDATE ON brain_chunks BEGIN
    INSERT INTO brain_chunks_fts_trigram(brain_chunks_fts_trigram, rowid, content, heading, file_path, scope)
    VALUES ('delete', old.id, old.content, old.heading, old.file_path, old.scope);
    INSERT INTO brain_chunks_fts_trigram(rowid, content, heading, file_path, scope)
    VALUES (new.id, new.content, new.heading, new.file_path, new.scope);
END;
"#;

const ARTIFACTS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS artifacts (
    id                 TEXT    PRIMARY KEY,
    run_id             TEXT    NOT NULL,
    agent_id           TEXT    NOT NULL,
    kind               TEXT    NOT NULL CHECK(kind IN ('image','variant')),
    parent_artifact_id TEXT,
    variant_index      INTEGER NOT NULL DEFAULT 0,
    file_path          TEXT    NOT NULL,
    prompt_used        TEXT    NOT NULL,
    provider           TEXT    NOT NULL,
    model              TEXT    NOT NULL,
    reference_ids_json TEXT    NOT NULL DEFAULT '[]',
    cost_usd           REAL    NOT NULL DEFAULT 0,
    created_at         INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_artifacts_agent_created ON artifacts(agent_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_artifacts_run ON artifacts(run_id);
"#;

const ROUND3_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS scoped_approvals (
    id                       TEXT    PRIMARY KEY,
    agent_id                 TEXT    NOT NULL,
    project_id               TEXT,
    tool_name                TEXT    NOT NULL,
    action_kind              TEXT    NOT NULL,
    destination_pattern      TEXT    NOT NULL,
    max_uses                 INTEGER,
    uses_count               INTEGER NOT NULL DEFAULT 0,
    expires_at               TEXT,
    active                   INTEGER NOT NULL DEFAULT 1,
    created_at               TEXT    NOT NULL,
    revoked_at               TEXT,
    created_from_approval_id INTEGER
);
CREATE INDEX IF NOT EXISTS idx_scoped_approvals_lookup
    ON scoped_approvals(active, agent_id, tool_name);

CREATE TABLE IF NOT EXISTS sprints (
    id         TEXT    PRIMARY KEY,
    project_id TEXT    NOT NULL,
    name       TEXT    NOT NULL,
    goal       TEXT    NOT NULL DEFAULT '',
    start_date TEXT,
    end_date   TEXT,
    status     TEXT    NOT NULL DEFAULT 'planned' CHECK(status IN ('planned','active','completed')),
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sprints_project ON sprints(project_id, status);
"#;

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub use super::usage_repo::{ModelPrice, Pricing, budget_level};
pub use crate::domain::usage::*;
// ---------------------------------------------------------------------------
// Database
// ---------------------------------------------------------------------------

pub struct Database {
    pub(super) conn: Connection,
    pub(super) pricing: Pricing,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        ensure_sqlite_vec_registered();
        if let Some(parent) = path.parent() {
            super::safe_fs::mkdir(parent).map_err(|source| DbError::Io {
                path: parent.into(),
                source,
            })?;
        }
        Self::init(open_private_database(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        ensure_sqlite_vec_registered();
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL").ok(); // not supported in-memory; harmless
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let tx = conn.unchecked_transaction()?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < 1 {
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", 1)?;
        }
        if version < 2 {
            ensure_cached_tokens_column(&tx)?;
            tx.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            tx.execute_batch(PROJECTS_SCHEMA)?;
            tx.pragma_update(None, "user_version", 3)?;
        }
        if version < 4 {
            tx.execute_batch(TASKS_SCHEMA)?;
            tx.pragma_update(None, "user_version", 4)?;
        }
        if version < 5 {
            tx.execute_batch(BRAIN_INDEX_SCHEMA)?;
            tx.pragma_update(None, "user_version", 5)?;
        }
        if version < 6 {
            tx.execute_batch(WORKTREE_SCHEMA)?;
            tx.pragma_update(None, "user_version", 6)?;
        }
        if version < 7 {
            ensure_task_runs_columns(&tx)?;
            tx.pragma_update(None, "user_version", 7)?;
        }
        if version < 8 {
            tx.execute_batch(ARTIFACTS_SCHEMA)?;
            tx.pragma_update(None, "user_version", 8)?;
        }
        if version < 9 {
            tx.execute_batch(ROUND3_SCHEMA)?;
            ensure_round3_audit_and_task_columns(&tx)?;
            tx.pragma_update(None, "user_version", 9)?;
        }
        if version < 10 {
            tx.execute_batch(LEGACY_APPROVALS_SCHEMA)?;
            tx.execute_batch(
                "ALTER TABLE approvals RENAME COLUMN payload_json TO preview_payload_json;
                 ALTER TABLE approvals ADD COLUMN execution_args_json TEXT;
                 ALTER TABLE approvals ADD COLUMN idempotency_key TEXT;
                 ALTER TABLE approvals ADD COLUMN execution_error TEXT;
                 CREATE UNIQUE INDEX idx_approvals_idempotency_key ON approvals(idempotency_key);
                 ALTER TABLE scoped_approvals ADD COLUMN target_key TEXT;
                 UPDATE approvals
                 SET preview_payload_json = json_remove(preview_payload_json, '$.resumeInput')
                 WHERE server_id = 'cloud_image_transfer' AND json_valid(preview_payload_json);
                 UPDATE scoped_approvals
                 SET active = 0, revoked_at = COALESCE(revoked_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                 WHERE active = 1;",
            )?;
            tx.pragma_update(None, "user_version", 10)?;
        }
        if version < 11 {
            tx.execute_batch(
                "ALTER TABLE approvals ADD COLUMN stop_generation INTEGER NOT NULL DEFAULT 0;",
            )?;
            tx.pragma_update(None, "user_version", 11)?;
        }
        if version < 12 {
            tx.execute_batch(super::agent_index::SCHEMA)?;
            tx.pragma_update(None, "user_version", 12)?;
        }
        if version < 13 {
            tx.execute_batch(super::chat_repo::CHAT_SESSIONS_SCHEMA)?;
            super::chat_repo::ensure_chat_thread_columns(&tx)?;
            tx.pragma_update(None, "user_version", 13)?;
        }
        if version < 14 {
            tx.execute_batch(super::chat_repo::CHAT_VISUAL_CONTEXT_SCHEMA)?;
            tx.pragma_update(None, "user_version", 14)?;
        }
        if version < 15 {
            tx.execute_batch(super::chat_repo::CHAT_APPROVAL_SCHEMA)?;
            tx.pragma_update(None, "user_version", 15)?;
        }
        if version < 16 {
            tx.execute_batch(ARTIFACTS_SCHEMA)?;
            tx.execute_batch("ALTER TABLE artifacts ADD COLUMN edited_from TEXT;")?;
            tx.pragma_update(None, "user_version", 16)?;
        }
        if version < 17 {
            ensure_approval_origin_columns(&tx)?;
            tx.pragma_update(None, "user_version", 17)?;
        }
        if version < 18 {
            ensure_project_permission_and_chat_project_columns(&tx)?;
            tx.pragma_update(None, "user_version", 18)?;
        }
        if version < 19 {
            let has_brain_chunks: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='brain_chunks')",
                [],
                |r| r.get(0),
            )?;
            if has_brain_chunks {
                tx.execute_batch(BRAIN_TRIGRAM_FTS_SCHEMA)?;
                tx.execute_batch(
                    "INSERT INTO brain_chunks_fts_trigram(brain_chunks_fts_trigram) VALUES ('rebuild');",
                )?;
            }
            tx.pragma_update(None, "user_version", 19)?;
        }
        if version < 20 {
            let columns = table_columns(&tx, "chat_threads")?;
            if !columns.is_empty() && !columns.contains("draft_text") {
                tx.execute_batch("ALTER TABLE chat_threads ADD COLUMN draft_text TEXT;")?;
            }
            tx.pragma_update(None, "user_version", 20)?;
        }
        tx.commit()?;
        Ok(Self {
            conn,
            pricing: Pricing::default(),
        })
    }

    pub fn pricing(&self) -> &Pricing {
        &self.pricing
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Creates a consistent online backup of the current database (including WAL frames)
    /// into `dest` using SQLite's online backup API.
    pub fn backup_to_path(&self, dest: &Path) -> Result<()> {
        use super::safe_fs as safe;
        use rusqlite::backup::StepResult;
        let io_error = |source| DbError::Io {
            path: dest.into(),
            source,
        };
        let parent = safe::parent(dest).map_err(io_error)?;
        if safe::check(parent, dest).map_err(io_error)?.is_some() {
            return Err(io_error(safe::denied(dest)));
        }
        let private = safe::private_dir(parent).map_err(io_error)?;
        let staging = private.path().join("snapshot.db");
        let mut dst_conn = open_private_database(&staging)?;
        {
            let backup = rusqlite::backup::Backup::new(&self.conn, &mut dst_conn)?;
            let mut retries = 0;
            let start = std::time::Instant::now();
            loop {
                if start.elapsed() > std::time::Duration::from_secs(60) {
                    return Err(DbError::BackupIncomplete);
                }
                match backup.step(256)? {
                    StepResult::Done => break,
                    StepResult::More => continue,
                    StepResult::Busy | StepResult::Locked if retries < 50 => {
                        retries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    _ => return Err(DbError::BackupIncomplete),
                }
            }
        }
        dst_conn.pragma_update(None, "journal_mode", "DELETE")?;
        dst_conn.execute_batch(
            "UPDATE approvals SET execution_args_json = NULL, status = 'failed',
                 execution_error = 'Execution arguments are excluded from backups. Submit a new request.',
                 resolved_at = unixepoch()
             WHERE execution_args_json IS NOT NULL OR status = 'executing';
             VACUUM;",
        )?;
        dst_conn.close().map_err(|(_, e)| DbError::Sqlite(e))?;
        verify_snapshot(&staging)?;
        safe::check(parent, dest).map_err(io_error)?;
        safe::rename(&staging, dest).map_err(io_error)?;
        Ok(())
    }

    /// Releases the underlying file handle by swapping to a transient in-memory connection.
    /// Must be followed by [`Self::reopen_at`] after filesystem restore/reset completes.
    pub fn close_for_swap(&mut self) -> Result<()> {
        let placeholder = Connection::open_in_memory()?;
        let old = std::mem::replace(&mut self.conn, placeholder);
        if let Err((original, err)) = old.close() {
            self.conn = original;
            return Err(err.into());
        }
        Ok(())
    }

    /// Reopens the SQLite database at `path` and ensures migrations are applied.
    pub fn reopen_at(&mut self, path: &Path) -> Result<()> {
        ensure_sqlite_vec_registered();
        if let Some(parent) = path.parent() {
            super::safe_fs::mkdir(parent).map_err(|source| DbError::Io {
                path: parent.into(),
                source,
            })?;
        }
        let reopened = Self::init(open_private_database(path)?)?;
        self.conn = reopened.conn;
        Ok(())
    }
}
// Resolve the validated parent so macOS /var and /tmp aliases never
// require weakening SQLite's NOFOLLOW protection on the database.
fn database_path(path: &Path) -> Result<PathBuf> {
    let io_error = |source| DbError::Io {
        path: path.into(),
        source,
    };
    let parent = super::safe_fs::parent(path).map_err(io_error)?;
    super::safe_fs::check(parent, path).map_err(io_error)?;
    Ok(parent.canonicalize().map_err(io_error)?.join(
        path.file_name()
            .ok_or_else(|| io_error(super::safe_fs::denied(path)))?,
    ))
}
pub(crate) fn verify_snapshot(path: &Path) -> Result<()> {
    ensure_sqlite_vec_registered();
    let db = Connection::open_with_flags(
        database_path(path)?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.pragma_update(None, "trusted_schema", "OFF")?;
    let result: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if result != "ok"
        || !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='approvals')",
            [],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Err(DbError::Integrity);
    }
    Ok(())
}

fn open_private_database(path: &Path) -> Result<Connection> {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut raw = path.as_os_str().to_os_string();
        raw.push(suffix);
        let p = Path::new(&raw);
        super::safe_fs::check(p, p).map_err(|source| DbError::Io {
            path: p.into(),
            source,
        })?;
    }
    #[cfg(unix)]
    {
        use std::fs::{OpenOptions, Permissions};
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

        let io_error = |source| DbError::Io {
            path: path.into(),
            source,
        };
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .custom_flags(libc::O_NOFOLLOW)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(io_error)?;
        file.set_permissions(Permissions::from_mode(0o600))
            .map_err(io_error)?;
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = path.as_os_str().to_os_string();
            sidecar.push(suffix);
            if let Err(source) = std::fs::set_permissions(&sidecar, Permissions::from_mode(0o600))
                && source.kind() != std::io::ErrorKind::NotFound
            {
                return Err(DbError::Io {
                    path: sidecar.into(),
                    source,
                });
            }
        }
    }
    Ok(Connection::open_with_flags(
        database_path(path)?,
        rusqlite::OpenFlags::default() | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?)
}

fn ensure_cached_tokens_column(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(api_usage)")?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut has_cached = false;
    for col in cols {
        if col? == "cached_tokens" {
            has_cached = true;
            break;
        }
    }
    if !has_cached {
        conn.execute(
            "ALTER TABLE api_usage ADD COLUMN cached_tokens INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}

fn ensure_task_runs_columns(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(task_runs)")?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut has_log_path = false;
    let mut has_parse_warning = false;
    for col in cols {
        match col?.as_str() {
            "log_path" => has_log_path = true,
            "parse_warning" => has_parse_warning = true,
            _ => {}
        }
    }
    if !has_log_path {
        conn.execute("ALTER TABLE task_runs ADD COLUMN log_path TEXT", [])?;
    }
    if !has_parse_warning {
        conn.execute("ALTER TABLE task_runs ADD COLUMN parse_warning TEXT", [])?;
    }
    Ok(())
}

fn table_columns(conn: &Connection, table: &str) -> Result<std::collections::HashSet<String>> {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&sql)?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut set = std::collections::HashSet::new();
    for col in cols {
        set.insert(col?);
    }
    Ok(set)
}

fn ensure_project_permission_and_chat_project_columns(conn: &Connection) -> Result<()> {
    let project_cols = table_columns(conn, "projects")?;
    if !project_cols.is_empty() && !project_cols.contains("permission_mode") {
        conn.execute_batch(
            "ALTER TABLE projects ADD COLUMN permission_mode TEXT NOT NULL DEFAULT 'ask';",
        )?;
    }

    let chat_cols = table_columns(conn, "chat_threads")?;
    if !chat_cols.is_empty() {
        if !chat_cols.contains("project_id") {
            conn.execute_batch("ALTER TABLE chat_threads ADD COLUMN project_id TEXT;")?;
        }
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_chat_threads_project_activity
                 ON chat_threads(project_id, is_archived, last_activity_at DESC);",
        )?;
    }
    Ok(())
}

fn ensure_round3_audit_and_task_columns(conn: &Connection) -> Result<()> {
    let mut audit_cols = table_columns(conn, "audit_log")?;
    if audit_cols.is_empty() {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS audit_log (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                ts          INTEGER NOT NULL,
                approval_id INTEGER,
                agent_id    TEXT    NOT NULL,
                action      TEXT    NOT NULL,
                outcome     TEXT    NOT NULL,
                detail      TEXT    NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_audit_log_ts ON audit_log(ts DESC);",
        )?;
        audit_cols = table_columns(conn, "audit_log")?;
    }
    for (name, decl) in [
        ("timestamp", "TEXT"),
        ("actor", "TEXT"),
        ("tool_name", "TEXT"),
        ("destination", "TEXT"),
        ("project_id", "TEXT"),
        ("run_id", "TEXT"),
        ("risk_level", "TEXT"),
        ("details_json", "TEXT"),
    ] {
        if !audit_cols.contains(name) {
            conn.execute(
                &format!("ALTER TABLE audit_log ADD COLUMN {name} {decl}"),
                [],
            )?;
        }
    }

    let task_cols = table_columns(conn, "tasks")?;
    for (name, decl) in [
        ("sprint_id", "TEXT"),
        ("due_date", "TEXT"),
        ("assignee_type", "TEXT NOT NULL DEFAULT 'owner'"),
        ("assignee_id", "TEXT"),
        ("acceptance_status", "TEXT NOT NULL DEFAULT 'pending'"),
        ("position", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !task_cols.contains(name) {
            conn.execute(&format!("ALTER TABLE tasks ADD COLUMN {name} {decl}"), [])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BudgetConfig;
    use tempfile::TempDir;

    // 2026-12-15T00:00:00Z and 2026-11-15T00:00:00Z
    const DEC: i64 = 1_797_292_800;
    const NOV: i64 = 1_794_700_800;

    fn usage(ts: i64, provider: &str, cost: f64) -> UsageRecord {
        UsageRecord {
            ts,
            provider: provider.into(),
            model: format!("{provider}/m"),
            tier: "primary".into(),
            kind: "chat".into(),
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            images: 0,
            cost_usd: cost,
        }
    }

    #[test]
    fn upgrades_legacy_approvals_without_trusting_preview_or_scope() {
        use crate::approvals::{ApprovalStatus, get_approval};
        use crate::storage::scoped_approval_repo::list_scoped_approvals;

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("legacy.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(LEGACY_APPROVALS_SCHEMA).unwrap();
        conn.execute_batch(ROUND3_SCHEMA).unwrap();
        conn.execute_batch(
            r#"INSERT INTO approvals
                 (id, run_id, agent_id, server_id, tool_name, action_label, destination,
                  risk_level, payload_json, created_at)
             VALUES (1, 'run', 'agent', 'cloud_image_transfer', 'transfer_reference_images',
                 'Image Transfer', 'openai/model', 'medium',
                 '{"kind":"cloud_image_transfer","resumeInput":{"prompt":"legacy"}}', 1000);
             INSERT INTO scoped_approvals (id, agent_id, tool_name, action_kind,
                 destination_pattern, created_at)
             VALUES ('old', '*', '*', '*', '*', '2020-01-01T00:00:00Z');
             PRAGMA user_version = 9;"#,
        )
        .unwrap();
        drop(conn);

        let db = Database::open(&path).unwrap();
        let migrated = get_approval(&db, 1).unwrap().unwrap();
        assert_eq!(migrated.status, ApprovalStatus::Pending);
        assert_eq!(migrated.payload_json, r#"{"kind":"cloud_image_transfer"}"#);
        let claim = crate::approvals::ClaimedApproval::claim(
            &db,
            1,
            crate::approvals::ApprovalDecision::ApproveOnce,
            None,
        )
        .unwrap();
        assert!(claim.execution.is_none());
        assert!(list_scoped_approvals(&db, false).unwrap().is_empty());
        assert_eq!(list_scoped_approvals(&db, true).unwrap().len(), 1);
    }

    #[test]
    fn backup_excludes_internal_execution_arguments_from_database_bytes() {
        use crate::approvals::{
            ApprovalStatus, NewApproval, RiskLevel, get_approval, queue_mcp_approval,
        };

        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("local.db")).unwrap();
        let approval = queue_mcp_approval(
            &db,
            NewApproval {
                origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                source_label: None,
                run_id: "run".into(),
                agent_id: "agent".into(),
                project_name: "project".into(),
                server_id: "google-sheets".into(),
                tool_name: "append_rows".into(),
                action_label: "Append rows".into(),
                destination: "sheet-123".into(),
                risk_level: RiskLevel::High,
                payload_json: r#"{"previewRows":[["[REDACTED]"]]}"#.into(),
            },
            serde_json::json!({"values": [["sk-private-executable-args"]]}),
            None,
            false,
        )
        .unwrap();

        let backup = dir.path().join("backup.db");
        db.backup_to_path(&backup).unwrap();
        let backup_bytes = std::fs::read(&backup).unwrap();
        assert!(!String::from_utf8_lossy(&backup_bytes).contains("sk-private-executable-args"));
        let restored = Database::open(&backup).unwrap();
        let restored_approval = get_approval(&restored, approval.id).unwrap().unwrap();
        assert_eq!(restored_approval.status, ApprovalStatus::Failed);
        assert_eq!(restored_approval.payload_json, approval.payload_json);
        assert_eq!(
            get_approval(&db, approval.id).unwrap().unwrap().status,
            ApprovalStatus::Pending
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(backup).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn cost_calculation_with_cached_tokens() {
        let p = Pricing::default();
        // 1M input tokens, 800k cached (0.625/M) + 200k uncached (1.25/M) = 0.50 + 0.25 = 0.75
        let c = p.cost_with_cache("openai/gpt-6.1-terra", 1_000_000, 800_000, 0, 0);
        assert!((c - 0.75).abs() < 1e-9);
        // Clamp cached_tokens > input_tokens safely without underflow.
        let clamped = p.cost_with_cache("gemini/gemini-3.8-flash", 1_000_000, 2_000_000, 0, 0);
        assert!((clamped - 0.075).abs() < 1e-9);
    }

    #[test]
    fn record_and_read_usage_with_cached_tokens() {
        let db = Database::open_in_memory().unwrap();
        let r = db
            .record_usage_with_cache(
                "openai/gpt-6.1-terra",
                "primary",
                "chat",
                1_000_000,
                500_000,
                0,
                0,
            )
            .unwrap();
        assert_eq!(r.cached_tokens, 500_000);
        assert!((r.cost_usd - (0.625 + 0.3125)).abs() < 1e-9);
        let recent = db.recent_usage(10).unwrap();
        assert_eq!(recent, vec![r]);
    }

    #[test]
    fn migrates_legacy_api_usage_table_without_cached_tokens() {
        let d = TempDir::new().unwrap();
        let path = d.path().join("legacy.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE api_usage (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL,
                    provider TEXT NOT NULL,
                    model TEXT NOT NULL,
                    tier TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    input_tokens INTEGER NOT NULL DEFAULT 0,
                    output_tokens INTEGER NOT NULL DEFAULT 0,
                    images INTEGER NOT NULL DEFAULT 0,
                    cost_usd REAL NOT NULL DEFAULT 0
                );",
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let rec = db
            .record_usage_with_cache(
                "gemini/gemini-3.8-flash",
                "fallback",
                "chat",
                1000,
                400,
                100,
                0,
            )
            .unwrap();
        assert_eq!(rec.cached_tokens, 400);
        assert_eq!(db.recent_usage(5).unwrap(), vec![rec]);
    }

    #[test]
    fn record_and_read_usage() {
        let db = Database::open_in_memory().unwrap();
        let r = db
            .record_usage("gemini/gemini-3.8-flash", "fallback", "chat", 1000, 500, 0)
            .unwrap();
        assert_eq!(r.provider, "gemini");
        let recent = db.recent_usage(10).unwrap();
        assert_eq!(recent, vec![r]);
    }

    #[test]
    fn monthly_spend_filters_by_provider_and_month() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.month_of(DEC).unwrap(), "2026-12");
        db.insert_usage(&usage(DEC, "openai", 10.0)).unwrap();
        db.insert_usage(&usage(DEC + 60, "openai", 5.5)).unwrap();
        db.insert_usage(&usage(NOV, "openai", 100.0)).unwrap();
        db.insert_usage(&usage(DEC, "gemini", 2.0)).unwrap();
        assert!((db.monthly_spend("openai", "2026-12").unwrap() - 15.5).abs() < 1e-9);
        assert!((db.monthly_spend("gemini", "2026-12").unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(db.monthly_spend("openai", "2026-10").unwrap(), 0.0);
    }

    #[test]
    fn budget_levels_follow_thresholds() {
        let mut cfg = BudgetConfig::default();
        cfg.monthly_usd.insert("openai".into(), 40.0);
        cfg.monthly_usd.insert("gemini".into(), 10.0);
        let db = Database::open_in_memory().unwrap();
        let level = |db: &Database, p: &str| db.budget_status_at(p, &cfg, DEC).unwrap().level;

        assert_eq!(level(&db, "openai"), BudgetLevel::Normal);
        db.insert_usage(&usage(DEC, "openai", 29.0)).unwrap(); // 72.5%
        assert_eq!(level(&db, "openai"), BudgetLevel::Normal);
        db.insert_usage(&usage(DEC, "openai", 1.0)).unwrap(); // 75%
        assert_eq!(level(&db, "openai"), BudgetLevel::Downgrade);
        db.insert_usage(&usage(DEC, "openai", 6.0)).unwrap(); // 90%
        assert_eq!(level(&db, "openai"), BudgetLevel::Pause);
        db.insert_usage(&usage(DEC, "openai", 4.0)).unwrap(); // 100%
        let s = db.budget_status_at("openai", &cfg, DEC).unwrap();
        assert_eq!(s.level, BudgetLevel::Exhausted);
        assert_eq!(s.cap_usd, Some(40.0));
        assert!((s.fraction - 1.0).abs() < 1e-9);
        assert!((s.percentage() - 100.0).abs() < 1e-9);

        db.insert_usage(&usage(DEC, "gemini", 8.0)).unwrap(); // 80% of $10
        let gs = db.budget_status_at("gemini", &cfg, DEC).unwrap();
        assert_eq!(gs.level, BudgetLevel::Downgrade);
        assert!((gs.percentage() - 80.0).abs() < 1e-9);
        // Next month resets.
        assert_eq!(
            db.budget_status_at("openai", &cfg, DEC + 31 * 86_400)
                .unwrap()
                .level,
            BudgetLevel::Normal
        );
    }

    #[test]
    fn billing_cycle_day_excludes_spend_before_cycle_start() {
        let mut cfg = BudgetConfig {
            billing_cycle_day: 15,
            ..BudgetConfig::default()
        };
        cfg.monthly_usd.insert("openai".into(), 20.0);
        let db = Database::open_in_memory().unwrap();
        // 2026-12-10 UTC (before Dec 15 cycle start)
        let before_cycle = chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        // 2026-12-16 UTC (inside Dec 15..Jan 14 cycle)
        let inside_cycle = chrono::NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        // 2026-12-20 UTC (query time)
        let now_ts = chrono::NaiveDate::from_ymd_opt(2026, 12, 20)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        db.insert_usage(&usage(before_cycle, "openai", 15.0))
            .unwrap();
        db.insert_usage(&usage(inside_cycle, "openai", 5.0))
            .unwrap();
        let s = db.budget_status_at("openai", &cfg, now_ts).unwrap();
        assert!((s.spent_usd - 5.0).abs() < 1e-9);
        assert_eq!(s.cap_usd, Some(20.0));
        assert_eq!(s.level, BudgetLevel::Normal);

        // When disabled, even 100%+ spend stays Normal.
        db.insert_usage(&usage(inside_cycle, "openai", 25.0))
            .unwrap();
        cfg.enabled = false;
        let disabled = db.budget_status_at("openai", &cfg, now_ts).unwrap();
        assert_eq!(disabled.level, BudgetLevel::Normal);
    }

    #[test]
    fn uncapped_provider_is_always_normal() {
        let db = Database::open_in_memory().unwrap();
        db.insert_usage(&usage(DEC, "local", 1e6)).unwrap();
        let s = db
            .budget_status_at("local", &BudgetConfig::default(), DEC)
            .unwrap();
        assert_eq!((s.cap_usd, s.level), (None, BudgetLevel::Normal));
    }

    #[test]
    fn messages_roundtrip_and_persist_on_disk() {
        let d = TempDir::new().unwrap();
        let path = d.path().join("sub/nexus.db");
        {
            let db = Database::open(&path).unwrap();
            db.insert_message("c1", "user", "hi", None, Some("pixel-gen-style"), 0.0)
                .unwrap();
            db.insert_message(
                "c1",
                "assistant",
                "hello",
                Some("openai/gpt-6.1-terra"),
                None,
                0.01,
            )
            .unwrap();
            db.insert_message("c2", "user", "other", None, None, 0.0)
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let conv = db.conversation("c1").unwrap();
        assert_eq!(conv.len(), 2);
        assert_eq!(conv[0].agent.as_deref(), Some("pixel-gen-style"));
        assert_eq!(conv[1].model.as_deref(), Some("openai/gpt-6.1-terra"));
        assert_eq!(db.message_count().unwrap(), 3);
    }

    #[test]
    fn wal_snapshot_includes_committed_rows_and_busy_is_bounded() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("live.db");
        let db = Database::open(&path).unwrap();
        db.conn().execute_batch("PRAGMA wal_autocheckpoint=0; CREATE TABLE probe(v TEXT); PRAGMA wal_checkpoint(TRUNCATE); INSERT INTO probe VALUES('committed');").unwrap();
        assert!(
            std::fs::metadata(dir.path().join("live.db-wal"))
                .unwrap()
                .len()
                > 0
        );
        let dest = dir.path().join("snapshot.db");
        db.backup_to_path(&dest).unwrap();
        let copy = Connection::open(dest).unwrap();
        assert_eq!(
            copy.query_row("SELECT v FROM probe", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "committed"
        );
        db.conn()
            .execute_batch("BEGIN IMMEDIATE; INSERT INTO probe VALUES('pending');")
            .unwrap();
        let blocked = dir.path().join("blocked.db");
        assert!(matches!(
            db.backup_to_path(&blocked),
            Err(DbError::BackupIncomplete)
        ));
        assert!(!blocked.exists());
    }

    #[test]
    fn upgrades_v17_projects_and_chat_threads_preserving_rows() {
        use crate::domain::project::ProjectPermissionMode;

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("v17.db");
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
                VALUES ('alpha', 'Alpha', '/tmp', 100, 200);
                CREATE TABLE chat_threads (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    last_activity_at INTEGER NOT NULL,
                    message_count INTEGER NOT NULL DEFAULT 0,
                    last_agent_id TEXT,
                    last_model_id TEXT,
                    is_archived INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO chat_threads (id, title, created_at, updated_at, last_activity_at, message_count)
                VALUES ('global-1', 'Global thread', 100, 200, 200, 1);
                PRAGMA user_version = 17;",
            )
            .unwrap();
        }

        let db = Database::open(&path).unwrap();
        let version: i64 = db
            .conn()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 20);

        let project = db.get_project("alpha").unwrap().unwrap();
        assert_eq!(project.permission_mode, ProjectPermissionMode::Ask);
        assert_eq!(project.name, "Alpha");

        let thread = db.get_chat_thread_summary("global-1").unwrap().unwrap();
        assert_eq!(thread.project_id, None);
        assert_eq!(thread.title, "Global thread");

        let idx_exists: bool = db
            .conn()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_chat_threads_project_activity')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(idx_exists);
    }

    #[test]
    fn upgrades_v18_adds_brain_trigram_fts_and_backfills_thai_chunks() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("v18.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(BRAIN_INDEX_SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO brain_files (file_path, scope, sha256, mtime, indexed_at)
                 VALUES ('personal/coffee.md', 'personal', 'abc', 1, 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO brain_chunks (file_path, scope, heading, content, token_estimate)
                 VALUES ('personal/coffee.md', 'personal', 'Preferences', 'NEXUS-BRAIN-2026: ชอบกาแฟคั่วกลางไม่ใส่น้ำตาล', 12)",
                [],
            )
            .unwrap();
            conn.execute_batch("PRAGMA user_version = 18;").unwrap();
        }

        let db = Database::open(&path).unwrap();
        let version: i64 = db
            .conn()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 20);

        let chunk_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM brain_chunks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(chunk_count, 1);

        for trigram in ["กาแ", "าแฟ"] {
            let hits: i64 = db
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM brain_chunks_fts_trigram WHERE brain_chunks_fts_trigram MATCH ?1",
                    [format!("\"{trigram}\"")],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                hits, 1,
                "expected trigram `{trigram}` to match backfilled Thai chunk"
            );
        }
    }
}
