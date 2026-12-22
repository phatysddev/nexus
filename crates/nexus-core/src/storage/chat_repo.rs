//! SQLite persistence for persistent chat threads and structured message history.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::sqlite::{Database, Result};
use crate::domain::chat::{
    ActiveSessionResolution, ActiveSessionStatus, ChatThreadDetail, ChatThreadSummary,
    PersistedChatMessage,
};
use crate::redact::redact;

pub(crate) const CHAT_SESSIONS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chat_threads (
    id              TEXT    PRIMARY KEY,
    title           TEXT    NOT NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL,
    last_activity_at INTEGER NOT NULL,
    message_count   INTEGER NOT NULL DEFAULT 0,
    last_agent_id   TEXT,
    last_model_id   TEXT,
    is_archived     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS chat_messages (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    thread_id     TEXT    NOT NULL,
    role          TEXT    NOT NULL,
    content       TEXT    NOT NULL,
    metadata_json TEXT    NOT NULL DEFAULT '{}',
    created_at    INTEGER NOT NULL,
    FOREIGN KEY (thread_id) REFERENCES chat_threads(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_chat_messages_thread
    ON chat_messages(thread_id, id ASC);
"#;

const DEFAULT_THREAD_TITLE: &str = "New conversation";
const MAX_THREAD_TITLE_CHARS: usize = 60;
const DEFAULT_THREAD_LIST_LIMIT: usize = 100;
const MAX_THREAD_LIST_LIMIT: usize = 500;

/// Additively migrates pre-existing `chat_threads` tables missing metadata columns.
pub(crate) fn ensure_chat_thread_columns(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(chat_threads)")?;
    let mut cols = HashSet::new();
    for col in stmt.query_map([], |row| row.get::<_, String>(1))? {
        cols.insert(col?);
    }
    if cols.is_empty() {
        return Ok(());
    }

    let mut added_last_activity = false;
    for (name, decl) in [
        ("last_activity_at", "INTEGER NOT NULL DEFAULT 0"),
        ("message_count", "INTEGER NOT NULL DEFAULT 0"),
        ("last_agent_id", "TEXT"),
        ("last_model_id", "TEXT"),
        ("is_archived", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !cols.contains(name) {
            conn.execute(
                &format!("ALTER TABLE chat_threads ADD COLUMN {name} {decl}"),
                [],
            )?;
            if name == "last_activity_at" {
                added_last_activity = true;
            }
        }
    }
    if added_last_activity {
        conn.execute(
            "UPDATE chat_threads SET last_activity_at = COALESCE(updated_at, created_at, 0) WHERE last_activity_at = 0",
            [],
        )?;
    }
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_chat_threads_activity ON chat_threads(is_archived, last_activity_at DESC)",
        [],
    )?;
    Ok(())
}

/// Derives a safe single-line redacted thread title (max 60 Unicode chars).
pub fn derive_thread_title(raw: &str) -> String {
    let redacted = redact(raw);
    let collapsed = redacted.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return DEFAULT_THREAD_TITLE.to_string();
    }
    let char_count = trimmed.chars().count();
    if char_count <= MAX_THREAD_TITLE_CHARS {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(MAX_THREAD_TITLE_CHARS - 1).collect();
    out.push('…');
    out
}

/// Recursively redacts all string leaves inside a JSON value.
pub fn redact_json_value(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(redact(s).into_owned()),
        Value::Array(items) => Value::Array(items.iter().map(redact_json_value).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), redact_json_value(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn escape_like_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn map_thread_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ChatThreadSummary> {
    let count: i64 = row.get(5)?;
    let archived: i64 = row.get(8)?;
    Ok(ChatThreadSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
        last_activity_at: row.get(4)?,
        message_count: count.max(0).try_into().unwrap_or(u32::MAX),
        last_agent_id: row.get(6)?,
        last_model_id: row.get(7)?,
        is_archived: archived != 0,
    })
}

fn map_message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PersistedChatMessage> {
    let id: i64 = row.get(0)?;
    let metadata_raw: String = row.get(4)?;
    let metadata = serde_json::from_str::<Value>(&metadata_raw).unwrap_or_else(|_| Value::Object(Default::default()));
    Ok(PersistedChatMessage {
        id: id.to_string(),
        thread_id: row.get(1)?,
        role: row.get(2)?,
        content: row.get(3)?,
        metadata,
        created_at: row.get(5)?,
    })
}

pub struct NewChatMessage<'a> {
    pub thread_id: &'a str,
    pub role: &'a str,
    pub content: &'a str,
    pub metadata: &'a Value,
    pub agent_id: Option<&'a str>,
    pub model_id: Option<&'a str>,
    pub title_hint: Option<&'a str>,
    pub now: i64,
}

impl Database {
    /// Appends a message to a persistent chat thread, creating the thread lazily on first write.
    pub fn append_chat_message(&self, msg: &NewChatMessage<'_>) -> Result<PersistedChatMessage> {
        let tx = self.conn.unchecked_transaction()?;
        let initial_title = derive_thread_title(msg.title_hint.unwrap_or(msg.content));
        let clean_content = redact(msg.content).into_owned();
        let clean_metadata = redact_json_value(msg.metadata);
        let metadata_json =
            serde_json::to_string(&clean_metadata).unwrap_or_else(|_| "{}".to_string());
        let agent_id = msg
            .agent_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| redact(s).into_owned());
        let model_id = msg
            .model_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| redact(s).into_owned());

        tx.execute(
            "INSERT OR IGNORE INTO chat_threads
                (id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived)
             VALUES (?1, ?2, ?3, ?3, ?3, 0, ?4, ?5, 0)",
            params![
                msg.thread_id,
                initial_title,
                msg.now,
                agent_id,
                model_id
            ],
        )?;

        tx.execute(
            "INSERT INTO chat_messages (thread_id, role, content, metadata_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                msg.thread_id,
                msg.role,
                clean_content,
                metadata_json,
                msg.now
            ],
        )?;
        let message_id = tx.last_insert_rowid();

        let derived_user_title = (msg.role == "user").then(|| derive_thread_title(msg.content));
        tx.execute(
            "UPDATE chat_threads
             SET title = CASE
                     WHEN title = ?2 AND ?3 IS NOT NULL AND ?3 != ?2 THEN ?3
                     ELSE title
                 END,
                 updated_at = ?4,
                 last_activity_at = ?4,
                 message_count = message_count + 1,
                 last_agent_id = COALESCE(?5, last_agent_id),
                 last_model_id = COALESCE(?6, last_model_id)
             WHERE id = ?1",
            params![
                msg.thread_id,
                DEFAULT_THREAD_TITLE,
                derived_user_title,
                msg.now,
                agent_id,
                model_id
            ],
        )?;

        tx.commit()?;
        Ok(PersistedChatMessage {
            id: message_id.to_string(),
            thread_id: msg.thread_id.to_string(),
            role: msg.role.to_string(),
            content: clean_content,
            metadata: clean_metadata,
            created_at: msg.now,
        })
    }

    pub fn get_latest_active_chat_thread(&self) -> Result<Option<ChatThreadSummary>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived
                 FROM chat_threads
                 WHERE is_archived = 0 AND message_count > 0
                 ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                 LIMIT 1",
                [],
                map_thread_row,
            )
            .optional()?)
    }

    fn load_chat_messages(&self, thread_id: &str) -> Result<Vec<PersistedChatMessage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, thread_id, role, content, metadata_json, created_at
             FROM chat_messages
             WHERE thread_id = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([thread_id], map_message_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Resolves whether the latest non-archived session should resume or roll over after inactivity.
    pub fn resolve_active_chat_session_at(
        &self,
        now: i64,
        idle_reset_hours: u32,
    ) -> Result<ActiveSessionResolution> {
        let Some(latest) = self.get_latest_active_chat_thread()? else {
            return Ok(ActiveSessionResolution {
                status: ActiveSessionStatus::Empty,
                thread: None,
                messages: Vec::new(),
                expired_previous_thread: None,
                session_idle_reset_hours: idle_reset_hours,
            });
        };

        let elapsed = now.saturating_sub(latest.last_activity_at);
        let threshold_secs = i64::from(idle_reset_hours).saturating_mul(3600);
        if idle_reset_hours > 0 && elapsed >= threshold_secs {
            return Ok(ActiveSessionResolution {
                status: ActiveSessionStatus::ExpiredReset,
                thread: None,
                messages: Vec::new(),
                expired_previous_thread: Some(latest),
                session_idle_reset_hours: idle_reset_hours,
            });
        }

        let messages = self.load_chat_messages(&latest.id)?;
        Ok(ActiveSessionResolution {
            status: ActiveSessionStatus::Resumed,
            thread: Some(latest),
            messages,
            expired_previous_thread: None,
            session_idle_reset_hours: idle_reset_hours,
        })
    }

    /// Lists non-archived, non-empty chat threads ordered by most recent activity.
    pub fn list_chat_threads(
        &self,
        query: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<ChatThreadSummary>> {
        let effective_limit = limit
            .unwrap_or(DEFAULT_THREAD_LIST_LIMIT)
            .clamp(1, MAX_THREAD_LIST_LIMIT) as i64;
        let trimmed = query.map(str::trim).filter(|s| !s.is_empty());

        if let Some(q) = trimmed {
            let pattern = format!("%{}%", escape_like_pattern(&q.to_lowercase()));
            let mut stmt = self.conn.prepare(
                "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived
                 FROM chat_threads
                 WHERE is_archived = 0 AND message_count > 0 AND LOWER(title) LIKE ?1 ESCAPE '\\'
                 ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, effective_limit], map_thread_row)?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived
                 FROM chat_threads
                 WHERE is_archived = 0 AND message_count > 0
                 ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map([effective_limit], map_thread_row)?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        }
    }

    /// Loads a thread summary and all ordered messages for viewing or resuming.
    pub fn get_chat_thread(&self, thread_id: &str) -> Result<Option<ChatThreadDetail>> {
        let thread = self
            .conn
            .query_row(
                "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived
                 FROM chat_threads
                 WHERE id = ?1",
                [thread_id],
                map_thread_row,
            )
            .optional()?;
        let Some(thread) = thread else {
            return Ok(None);
        };
        let messages = self.load_chat_messages(&thread.id)?;
        Ok(Some(ChatThreadDetail { thread, messages }))
    }

    /// Deletes a chat thread and cascades message deletion via foreign key constraints.
    pub fn delete_chat_thread(&self, thread_id: &str) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let deleted = tx.execute("DELETE FROM chat_threads WHERE id = ?1", [thread_id])?;
        let has_routing_runs: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='chat_routing_runs')",
            [],
            |r| r.get(0),
        )?;
        if has_routing_runs {
            tx.execute(
                "DELETE FROM chat_routing_runs WHERE conversation_id = ?1",
                [thread_id],
            )?;
        }
        tx.commit()?;
        Ok(deleted > 0)
    }

    pub fn chat_thread_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM chat_threads", [], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    pub fn chat_message_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM chat_messages", [], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn title_derivation_collapses_whitespace_redacts_and_truncates() {
        let raw = "  Check   my\nAPI key sk-1234567890abcdefghijklmnop   and summarize all billing items for this month in detail  ";
        let title = derive_thread_title(raw);
        assert!(!title.contains('\n'));
        assert!(!title.contains("sk-1234567890"));
        assert!(title.contains("[REDACTED]"));
        assert!(title.chars().count() <= 60);
        assert!(title.ends_with('…'));

        assert_eq!(derive_thread_title("   \n\t  "), DEFAULT_THREAD_TITLE);
    }

    #[test]
    fn resolves_resumed_within_24h_and_expired_reset_at_or_beyond_24h() {
        let db = Database::open_in_memory().unwrap();
        let t0 = 1_790_000_000;
        db.append_chat_message(&NewChatMessage {
            thread_id: "t-1",
            role: "user",
            content: "Hello NEXUS",
            metadata: &json!({"agent": "general"}),
            agent_id: Some("general"),
            model_id: None,
            title_hint: None,
            now: t0,
        })
        .unwrap();
        db.append_chat_message(&NewChatMessage {
            thread_id: "t-1",
            role: "assistant",
            content: "Hi there! Key sk-secretvalue123456789",
            metadata: &json!({
                "model": "openai/gpt-6.1-terra",
                "nested": {"token": "AIzaSySecretKey12345678901234567890"}
            }),
            agent_id: None,
            model_id: Some("openai/gpt-6.1-terra"),
            title_hint: None,
            now: t0 + 10,
        })
        .unwrap();

        let last = t0 + 10;
        let resumed = db
            .resolve_active_chat_session_at(last + 23 * 3600 + 59 * 60, 24)
            .unwrap();
        assert_eq!(resumed.status, ActiveSessionStatus::Resumed);
        let thread = resumed.thread.unwrap();
        assert_eq!(thread.id, "t-1");
        assert_eq!(thread.title, "Hello NEXUS");
        assert_eq!(thread.message_count, 2);
        assert_eq!(thread.last_activity_at, last);
        assert!(resumed.expired_previous_thread.is_none());
        assert_eq!(resumed.messages.len(), 2);
        assert!(!resumed.messages[1].content.contains("sk-secretvalue"));
        assert!(
            !resumed.messages[1].metadata["nested"]["token"]
                .as_str()
                .unwrap()
                .contains("AIzaSy")
        );

        let expired = db
            .resolve_active_chat_session_at(last + 24 * 3600 + 60, 24)
            .unwrap();
        assert_eq!(expired.status, ActiveSessionStatus::ExpiredReset);
        assert!(expired.thread.is_none());
        assert!(expired.messages.is_empty());
        assert_eq!(
            expired.expired_previous_thread.as_ref().map(|t| t.id.as_str()),
            Some("t-1")
        );
        // Old thread remains intact in History.
        let history = db.list_chat_threads(None, None).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, "t-1");

        // `0` disables auto-reset.
        let disabled = db
            .resolve_active_chat_session_at(last + 365 * 86_400, 0)
            .unwrap();
        assert_eq!(disabled.status, ActiveSessionStatus::Resumed);
        assert_eq!(disabled.thread.unwrap().id, "t-1");
    }

    #[test]
    fn list_filters_safely_excludes_empty_and_delete_cascades() {
        let db = Database::open_in_memory().unwrap();
        let t0 = 1_790_000_000;
        // Insert an empty 0-message thread row directly to verify exclusion.
        db.conn
            .execute(
                "INSERT INTO chat_threads (id, title, created_at, updated_at, last_activity_at, message_count, is_archived)
                 VALUES ('empty', 'Empty Draft', ?1, ?1, ?1, 0, 0)",
                [t0],
            )
            .unwrap();

        db.append_chat_message(&NewChatMessage {
            thread_id: "t-a",
            role: "user",
            content: "Save 100% of billing_reports",
            metadata: &json!({}),
            agent_id: None,
            model_id: None,
            title_hint: None,
            now: t0,
        })
        .unwrap();
        db.append_chat_message(&NewChatMessage {
            thread_id: "t-b",
            role: "user",
            content: "Pixel art mage sprite",
            metadata: &json!({}),
            agent_id: None,
            model_id: None,
            title_hint: None,
            now: t0 + 100,
        })
        .unwrap();

        let all = db.list_chat_threads(None, None).unwrap();
        assert_eq!(all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["t-b", "t-a"]);

        // Literal % and _ must not act as wildcards.
        let filtered_pct = db.list_chat_threads(Some("100%_"), None).unwrap();
        assert!(filtered_pct.is_empty());
        let filtered_exact = db.list_chat_threads(Some("100% of billing_"), None).unwrap();
        assert_eq!(filtered_exact.len(), 1);
        assert_eq!(filtered_exact[0].id, "t-a");

        // Continuing an older thread promotes its last_activity_at to the top.
        db.append_chat_message(&NewChatMessage {
            thread_id: "t-a",
            role: "user",
            content: "Follow-up turn",
            metadata: &json!({}),
            agent_id: None,
            model_id: None,
            title_hint: None,
            now: t0 + 200,
        })
        .unwrap();
        let reordered = db.list_chat_threads(None, None).unwrap();
        assert_eq!(reordered[0].id, "t-a");
        assert_eq!(reordered[0].last_activity_at, t0 + 200);
        assert_eq!(reordered[0].message_count, 2);

        assert!(db.delete_chat_thread("t-a").unwrap());
        assert!(!db.delete_chat_thread("t-a").unwrap());
        assert!(db.get_chat_thread("t-a").unwrap().is_none());
        let remaining_for_a: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM chat_messages WHERE thread_id = 't-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining_for_a, 0);
    }

    #[test]
    fn migration_upgrades_v12_and_partial_chat_threads_table() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("v12.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE chat_threads (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            INSERT INTO chat_threads (id, title, created_at, updated_at)
            VALUES ('legacy-1', 'Legacy Chat', 1000, 1500);
            PRAGMA user_version = 12;",
        )
        .unwrap();
        drop(conn);

        let db = Database::open(&path).unwrap();
        let detail = db.get_chat_thread("legacy-1").unwrap().unwrap();
        assert_eq!(detail.thread.last_activity_at, 1500);
        assert_eq!(detail.thread.message_count, 0);
        assert!(!detail.thread.is_archived);
        let version: i64 = db
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 13);
    }
}
