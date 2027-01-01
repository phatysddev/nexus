//! SQLite persistence for persistent chat threads and structured message history.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::sqlite::{Database, Result};
use crate::domain::approval::ApprovalDelivery;
use crate::domain::chat::{
    ActiveSessionResolution, ActiveSessionStatus, ChatThreadDetail, ChatThreadSummary,
    PersistedChatMessage,
};
use crate::redact::redact;

pub(crate) fn pending_approvals(metadata: &Value) -> Option<&[Value]> {
    metadata
        .get("pendingApprovals")?
        .as_array()
        .map(Vec::as_slice)
}

pub(crate) fn pending_approval_ids(approvals: &[Value]) -> impl Iterator<Item = i64> + '_ {
    approvals
        .iter()
        .filter_map(|approval| approval.get("id")?.as_i64())
}

pub(crate) const CHAT_SESSIONS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chat_threads (
    id               TEXT    PRIMARY KEY,
    title            TEXT    NOT NULL,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    last_activity_at INTEGER NOT NULL,
    message_count    INTEGER NOT NULL DEFAULT 0,
    last_agent_id    TEXT,
    last_model_id    TEXT,
    is_archived      INTEGER NOT NULL DEFAULT 0,
    project_id       TEXT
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

pub(crate) const CHAT_VISUAL_CONTEXT_SCHEMA: &str = r#"
CREATE TABLE chat_visual_context (
    message_id INTEGER PRIMARY KEY REFERENCES chat_messages(id) ON DELETE CASCADE,
    thread_id TEXT NOT NULL,
    metadata_json TEXT NOT NULL
);
CREATE INDEX idx_chat_visual_context_thread ON chat_visual_context(thread_id, message_id DESC);

-- Keep preview payloads and message bodies out of the routing read path.
CREATE VIEW chat_visual_projection(message_id, thread_id, metadata_json) AS
SELECT id, thread_id, CASE WHEN json_valid(metadata_json) THEN json_object(
    'artifactId', json_extract(metadata_json, '$.artifactId'),
    'variants', json_extract(metadata_json, '$.variants'),
    'sourcePrompt', json_extract(metadata_json, '$.sourcePrompt'),
    'artifactPath', json_extract(metadata_json, '$.artifactPath'),
    'agent', json_extract(metadata_json, '$.agent'),
    'imageModel', json_extract(metadata_json, '$.imageModel'),
    'imageMimeType', json_extract(metadata_json, '$.imageMimeType'),
    'costUsd', json_extract(metadata_json, '$.costUsd')
) ELSE '{}' END
FROM chat_messages WHERE role = 'assistant';

INSERT INTO chat_visual_context SELECT * FROM chat_visual_projection;

CREATE TRIGGER chat_visual_context_insert AFTER INSERT ON chat_messages
WHEN NEW.role = 'assistant' BEGIN
    INSERT INTO chat_visual_context SELECT * FROM chat_visual_projection WHERE message_id = NEW.id;
END;

CREATE TRIGGER chat_visual_context_update AFTER UPDATE OF metadata_json ON chat_messages
WHEN NEW.role = 'assistant' BEGIN
    INSERT OR REPLACE INTO chat_visual_context
        SELECT * FROM chat_visual_projection WHERE message_id = NEW.id;
END;
"#;

pub(crate) const CHAT_APPROVAL_SCHEMA: &str = r#"
CREATE TABLE approval_deliveries (
    approval_id INTEGER PRIMARY KEY REFERENCES approvals(id) ON DELETE CASCADE,
    delivery_json TEXT NOT NULL
);
CREATE TABLE chat_approval_messages (
    approval_id INTEGER PRIMARY KEY,
    message_id INTEGER NOT NULL REFERENCES chat_messages(id) ON DELETE CASCADE
);
CREATE INDEX idx_chat_approval_message ON chat_approval_messages(message_id);
CREATE VIEW chat_approval_projection(approval_id, message_id) AS
SELECT json_extract(pending.value, '$.id'), messages.id
FROM chat_messages AS messages, json_each(CASE WHEN json_valid(messages.metadata_json)
    THEN json_extract(messages.metadata_json, '$.pendingApprovals') END) AS pending
WHERE messages.role = 'assistant' AND pending.type = 'object'
    AND CASE WHEN pending.type = 'object' THEN json_type(pending.value, '$.id') END = 'integer';
INSERT OR IGNORE INTO chat_approval_messages SELECT * FROM chat_approval_projection;
CREATE TRIGGER chat_approval_message_insert AFTER INSERT ON chat_messages
WHEN NEW.role = 'assistant' BEGIN
    INSERT OR IGNORE INTO chat_approval_messages
    SELECT * FROM chat_approval_projection WHERE message_id = NEW.id;
END;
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
        project_id: row.get(9)?,
        draft_text: row.get(10)?,
    })
}

fn map_message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PersistedChatMessage> {
    let id: i64 = row.get(0)?;
    let metadata_raw: String = row.get(4)?;
    let metadata = serde_json::from_str::<Value>(&metadata_raw)
        .unwrap_or_else(|_| Value::Object(Default::default()));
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
    pub project_id: Option<&'a str>,
    pub now: i64,
}

fn load_delivery(conn: &Connection, id: i64) -> Result<Option<ApprovalDelivery>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT delivery_json FROM approval_deliveries WHERE approval_id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    raw.map(|raw| {
        serde_json::from_str(&raw).map_err(|_| super::sqlite::DbError::InvalidApprovalDelivery)
    })
    .transpose()
}

fn write_delivery(conn: &Connection, delivery: &ApprovalDelivery) -> Result<()> {
    let json = serde_json::to_string(delivery)
        .map_err(|_| super::sqlite::DbError::InvalidApprovalDelivery)?;
    conn.execute(
        "INSERT INTO approval_deliveries (approval_id, delivery_json) VALUES (?1, ?2)
         ON CONFLICT(approval_id) DO UPDATE SET delivery_json = excluded.delivery_json",
        params![delivery.approval_id, json],
    )?;
    Ok(())
}

fn approval_confirmation(outcome: &Value, thai: bool) -> String {
    let action = outcome["actionLabel"].as_str().unwrap_or_default();
    let summary = outcome["summaryText"].as_str().unwrap_or_default();
    match outcome["status"].as_str() {
        Some("approved_once" | "approved_scoped") => {
            let path = &outcome["structuredOutput"]["path"];
            let mode = &outcome["structuredOutput"]["mode"];
            if thai && let Some(path) = path.as_str() {
                match mode.as_str() {
                    Some("create") => return format!("สร้างบันทึก `{path}` แล้ว"),
                    Some("append" | "overwrite") => return format!("อัปเดตบันทึก `{path}` แล้ว"),
                    _ => {}
                }
            }
            if summary.is_empty() {
                format!("Completed {action}.")
            } else {
                summary.into()
            }
        }
        Some("denied") if thai => format!("ยกเลิกการดำเนินการ {action} แล้ว"),
        Some("denied") => format!("Skipped {action} after approval was denied."),
        Some("emergency_stopped") => format!("Stopped {action}."),
        _ if thai => format!("ดำเนินการ {action} ไม่สำเร็จ"),
        _ => format!("Could not complete {action}."),
    }
}

/// Update the original assistant turn once, for both SQLite and Temporary Chat.
pub(crate) fn apply_approval_delivery(
    meta: &mut Value,
    content: &mut String,
    delivery: &mut ApprovalDelivery,
) -> Result<bool> {
    use serde_json::json;

    let Some(fields) = meta.as_object_mut() else {
        return Ok(false);
    };
    let Some(pending) = fields
        .get_mut("pendingApprovals")
        .and_then(Value::as_array_mut)
    else {
        return Ok(false);
    };
    let Some(index) = pending
        .iter()
        .position(|item| item["id"].as_i64() == Some(delivery.approval_id))
    else {
        return Ok(false);
    };
    let approval = pending.remove(index);
    let approval_run_id = approval["runId"].as_str().filter(|id| !id.is_empty());
    let all_resolved = pending.is_empty();
    let mut patch = serde_json::Map::new();
    if all_resolved {
        patch.insert("statusMessage".into(), Value::Null);
    }
    let mut traces = fields
        .get("toolCalls")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let trace_suffix = format!("#{}", delivery.approval_id);
    let awaiting = |trace: &Value| {
        matches!(
            trace["status"].as_str(),
            Some("approval_required" | "awaiting_approval" | "pending")
        )
    };
    let trace_index = traces
        .iter()
        .position(|trace| {
            awaiting(trace)
                && trace["summary"]
                    .as_str()
                    .is_some_and(|summary| summary.ends_with(&trace_suffix))
        })
        .or_else(|| {
            traces.iter().position(|trace| {
                awaiting(trace)
                    && trace["serverId"] == approval["serverId"]
                    && trace["toolName"] == approval["toolName"]
                    && trace["summary"]
                        .as_str()
                        .is_none_or(|summary| !summary.contains("Approval #"))
            })
        });
    let status = match delivery.status {
        crate::domain::approval::ApprovalStatus::ApprovedOnce
        | crate::domain::approval::ApprovalStatus::ApprovedScoped => "executed",
        status => status.as_str(),
    };
    if let Some(index) = trace_index {
        traces[index]["status"] = json!(status);
        traces[index]["summary"] = json!(delivery.summary_text);
    } else {
        traces.push(json!({
            "serverId": approval["serverId"],
            "toolName": approval["toolName"],
            "status": status,
            "summary": delivery.summary_text,
            "sourceCount": null
        }));
    }
    patch.insert("toolCalls".into(), Value::Array(traces));
    if let Some(goal) = fields.get_mut("goalResult")
        && goal["pendingApproval"]["id"].as_i64() == Some(delivery.approval_id)
    {
        goal["pendingApproval"] = Value::Null;
    }
    // The receipt embedded in metadata does not need its own copy of the patch.
    delivery.message_patch = None;
    let receipt = serde_json::to_value(&*delivery)
        .map_err(|_| super::sqlite::DbError::InvalidApprovalDelivery)?;
    if let Some(outcomes) = fields
        .entry("approvalOutcomes")
        .or_insert_with(|| json!([]))
        .as_array_mut()
    {
        outcomes.push(receipt);
    }
    if let Some(primary) = delivery.artifacts.first() {
        fields.insert("variants".into(), json!(delivery.artifacts));
        patch.insert("artifactId".into(), json!(primary.artifact_id));
        if let Some(parent_id) = &primary.parent_artifact_id {
            patch.insert("parentArtifactId".into(), json!(parent_id));
        }
        if let Some(run_id) = approval_run_id {
            patch.insert("runId".into(), json!(run_id));
        }
        patch.insert("artifactPath".into(), json!(primary.file_path));
        patch.insert("editedFrom".into(), json!(delivery.edited_from));
        if let Some(prompt) = &delivery.enhanced_prompt {
            patch.insert("enhancedPrompt".into(), json!(prompt));
        }
        patch.insert(
            "exifStripped".into(),
            json!(delivery.artifacts.iter().all(|item| item.exif_stripped)),
        );
        patch.insert(
            "imageModel".into(),
            json!(delivery.model.as_ref().unwrap_or(&delivery.destination)),
        );
    }
    if !delivery.artifacts.is_empty() || delivery.execution_cost_usd.is_some() {
        let execution_cost = delivery
            .execution_cost_usd
            .unwrap_or_else(|| delivery.artifacts.iter().map(|item| item.cost_usd).sum());
        let cost = fields
            .get("costUsd")
            .and_then(Value::as_f64)
            .unwrap_or_default()
            + execution_cost;
        patch.insert("costUsd".into(), json!(cost));
        if fields.get("model").is_none_or(Value::is_null) {
            patch.insert(
                "model".into(),
                json!(delivery.model.as_ref().unwrap_or(&delivery.destination)),
            );
        }
        if let Some(duration) = delivery.duration_ms {
            patch.insert("totalMs".into(), json!(duration));
        }
    }
    if !delivery.steps.is_empty() || all_resolved {
        let mut existing_steps = fields
            .get("steps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if all_resolved {
            for step in &mut existing_steps {
                if step.get("status").and_then(Value::as_str) == Some("waiting_approval") {
                    step["status"] = json!("done");
                }
            }
        }
        if !delivery.steps.is_empty() {
            let mut next_index = existing_steps.len() + 1;
            for raw_step in &delivery.steps {
                let mut step = raw_step.clone();
                if let Some(obj) = step.as_object_mut() {
                    obj.insert("index".into(), json!(next_index));
                    let req = obj
                        .get("requestId")
                        .and_then(Value::as_str)
                        .unwrap_or("approval");
                    obj.insert("stepId".into(), json!(format!("{req}-{next_index}")));
                    next_index += 1;
                }
                existing_steps.push(step);
            }
        }
        if !existing_steps.is_empty() {
            patch.insert("steps".into(), Value::Array(existing_steps));
        }
    }
    let replace_pause = all_resolved
        && (content.is_empty()
            || content.starts_with("Execution paused for Governed Autonomy review.")
            || content.ends_with("paused at the Approval Gate."));
    let updated_content = if replace_pause {
        let thai = fields
            .get("sourcePrompt")
            .and_then(Value::as_str)
            .is_some_and(|prompt| {
                prompt
                    .chars()
                    .any(|ch| ('\u{0e01}'..='\u{0e5b}').contains(&ch))
            });
        let summaries = fields
            .get("approvalOutcomes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|outcome| approval_confirmation(outcome, thai))
            .collect::<Vec<_>>();
        Some(summaries.join("\n\n"))
    } else if all_resolved
        && (!delivery.artifacts.is_empty() || delivery.execution_cost_usd.is_some())
    {
        Some(delivery.summary_text.clone())
    } else {
        None
    };
    fields.extend(patch.clone());
    if let Some(updated_content) = updated_content {
        *content = updated_content;
        patch.insert("content".into(), json!(content));
    }
    delivery.message_patch = Some(Value::Object(patch));
    Ok(true)
}

fn attach_delivery(conn: &Connection, delivery: &mut ApprovalDelivery) -> Result<()> {
    let origin: Option<(i64, String, String, String)> = conn
        .query_row(
            "SELECT m.id, m.thread_id, m.metadata_json, m.content FROM chat_approval_messages a
         JOIN chat_messages m ON m.id = a.message_id WHERE a.approval_id = ?1",
            [delivery.approval_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let Some((id, thread_id, raw, mut content)) = origin else {
        return Ok(());
    };
    delivery.thread_id = Some(thread_id.clone());
    let mut meta: Value =
        serde_json::from_str(&raw).map_err(|_| super::sqlite::DbError::InvalidApprovalDelivery)?;
    if !apply_approval_delivery(&mut meta, &mut content, delivery)? {
        return Ok(());
    }
    conn.execute(
        "UPDATE chat_messages SET content = ?2, metadata_json = ?3 WHERE id = ?1",
        params![id, content, meta.to_string()],
    )?;
    conn.execute(
        "UPDATE chat_threads SET updated_at = MAX(updated_at, ?2), last_activity_at = MAX(last_activity_at, ?2)
         WHERE id = ?1", params![thread_id, super::sqlite::now_unix()],
    )?;
    Ok(())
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

        let project_id = msg.project_id.map(str::trim).filter(|s| !s.is_empty());

        tx.execute(
            "INSERT OR IGNORE INTO chat_threads
                (id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id)
             VALUES (?1, ?2, ?3, ?3, ?3, 0, ?4, ?5, 0, ?6)",
            params![
                msg.thread_id,
                initial_title,
                msg.now,
                agent_id,
                model_id,
                project_id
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
                 last_model_id = COALESCE(?6, last_model_id),
                 draft_text = CASE WHEN ?7 = 'user' THEN NULL ELSE draft_text END
             WHERE id = ?1",
            params![
                msg.thread_id,
                DEFAULT_THREAD_TITLE,
                derived_user_title,
                msg.now,
                agent_id,
                model_id,
                msg.role
            ],
        )?;

        if msg.role == "assistant"
            && let Some(approvals) = pending_approvals(&clean_metadata)
        {
            for id in pending_approval_ids(approvals) {
                if let Some(mut delivery) = load_delivery(&tx, id)? {
                    attach_delivery(&tx, &mut delivery)?;
                    write_delivery(&tx, &delivery)?;
                }
            }
        }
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

    pub fn save_chat_thread_draft(&self, thread_id: &str, draft: Option<&str>) -> Result<()> {
        let draft = draft.filter(|text| !text.trim().is_empty()).map(redact);
        self.conn.execute(
            "UPDATE chat_threads SET draft_text = ?2 WHERE id = ?1 AND is_archived = 0",
            params![thread_id, draft],
        )?;
        Ok(())
    }

    pub(crate) fn update_stopped_chat_message(
        &self,
        previous: &PersistedChatMessage,
        content: &str,
        metadata: &Value,
        now: i64,
    ) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let mut merged = previous.metadata.clone();
        if let (Some(old), Some(new)) = (merged.as_object_mut(), metadata.as_object()) {
            old.extend(new.clone());
        }
        let updated = tx.execute(
            "UPDATE chat_messages SET content = ?4, metadata_json = ?5
             WHERE thread_id = ?1 AND id = ?2 AND content = ?3 AND role = 'assistant'
               AND json_extract(metadata_json, '$.completionStatus') = 'stopped'
               AND id = (SELECT MAX(id) FROM chat_messages WHERE thread_id = ?1)",
            params![
                previous.thread_id,
                previous.id,
                previous.content,
                redact(content),
                redact_json_value(&merged).to_string()
            ],
        )?;
        if updated != 0 {
            tx.execute(
                "UPDATE chat_threads SET updated_at = MAX(updated_at, ?2),
                    last_activity_at = MAX(last_activity_at, ?2)
                 WHERE id = ?1",
                params![previous.thread_id, now],
            )?;
        }
        tx.commit()?;
        Ok(updated != 0)
    }

    /// Explicitly creates an empty chat thread scoped to an optional project.
    pub fn create_chat_thread(
        &self,
        thread_id: &str,
        title: Option<&str>,
        project_id: Option<&str>,
        now: i64,
    ) -> Result<ChatThreadSummary> {
        let resolved_title = title
            .map(derive_thread_title)
            .unwrap_or_else(|| DEFAULT_THREAD_TITLE.to_string());
        let scoped_pid = project_id.map(str::trim).filter(|s| !s.is_empty());
        self.conn.execute(
            "INSERT OR IGNORE INTO chat_threads
                (id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id)
             VALUES (?1, ?2, ?3, ?3, ?3, 0, NULL, NULL, 0, ?4)",
            params![thread_id, resolved_title, now, scoped_pid],
        )?;
        self.get_chat_thread_summary(thread_id)?
            .ok_or_else(|| rusqlite::Error::QueryReturnedNoRows.into())
    }

    pub fn get_chat_thread_summary(&self, thread_id: &str) -> Result<Option<ChatThreadSummary>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, draft_text
                 FROM chat_threads
                 WHERE id = ?1",
                [thread_id],
                map_thread_row,
            )
            .optional()?)
    }

    pub fn get_latest_active_chat_thread(
        &self,
        project_id: Option<&str>,
    ) -> Result<Option<ChatThreadSummary>> {
        let scoped = project_id.map(str::trim).filter(|s| !s.is_empty());
        if let Some(pid) = scoped {
            Ok(self
                .conn
                .query_row(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, draft_text
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id = ?1
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT 1",
                    [pid],
                    map_thread_row,
                )
                .optional()?)
        } else {
            Ok(self
                .conn
                .query_row(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, draft_text
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id IS NULL
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT 1",
                    [],
                    map_thread_row,
                )
                .optional()?)
        }
    }

    pub(crate) fn latest_stopped_chat_message(
        &self,
        thread_id: &str,
    ) -> Result<Option<PersistedChatMessage>> {
        Ok(self.conn.query_row(
            "SELECT id, thread_id, role, content, metadata_json, created_at
             FROM chat_messages
             WHERE id = (SELECT MAX(id) FROM chat_messages WHERE thread_id = ?1)
               AND role = 'assistant'
               AND CASE WHEN json_valid(metadata_json) THEN json_extract(metadata_json, '$.completionStatus') END = 'stopped'",
            [thread_id],
            map_message_row,
        ).optional()?)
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

    pub(crate) fn save_approval_delivery(&self, delivery: &mut ApprovalDelivery) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if let Some(saved) = load_delivery(&tx, delivery.approval_id)? {
            *delivery = saved;
            return Ok(());
        }
        attach_delivery(&tx, delivery)?;
        write_delivery(&tx, delivery)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn latest_chat_command_output(
        &self,
        thread_id: &str,
        local_only: bool,
    ) -> Result<Option<Value>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT json_extract(d.delivery_json, '$.structuredOutput')
             FROM approval_deliveries d
             JOIN approvals a ON a.id = d.approval_id
             JOIN chat_approval_messages link ON link.approval_id = a.id
             JOIN chat_messages m ON m.id = link.message_id
             WHERE m.thread_id = ?1 AND a.server_id = 'builtin'
               AND a.tool_name = 'shell_run' AND a.status = 'approved_once'
               AND (?2 OR json_extract(d.delivery_json, '$.structuredOutput.localOnly') = 0)
             ORDER BY a.resolved_at DESC, a.id DESC LIMIT 1",
                rusqlite::params![thread_id, local_only],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        raw.map(|json| {
            serde_json::from_str(&json).map_err(|_| super::sqlite::DbError::InvalidApprovalDelivery)
        })
        .transpose()
    }

    pub(crate) fn approval_delivery(&self, id: i64) -> Result<Option<ApprovalDelivery>> {
        load_delivery(&self.conn, id)
    }

    pub(crate) fn recent_assistant_visual_metadata(
        &self,
        thread_id: &str,
    ) -> Result<Vec<(String, Value)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.message_id, c.metadata_json,
                    CASE WHEN json_valid(m.metadata_json)
                         THEN json_extract(m.metadata_json, '$.enhancedPrompt')
                         ELSE NULL
                    END AS enhanced_prompt
             FROM chat_visual_context c
             LEFT JOIN chat_messages m ON m.id = c.message_id
             WHERE c.thread_id = ?1 AND (
                 json_type(c.metadata_json, '$.artifactId') = 'text'
                 OR json_array_length(c.metadata_json, '$.variants') > 0
                 OR (json_type(c.metadata_json, '$.artifactPath') = 'text'
                     AND json_type(c.metadata_json, '$.imageMimeType') = 'text')
             ) ORDER BY c.message_id DESC",
        )?;
        let rows = stmt.query_map([thread_id], |row| {
            let id: i64 = row.get(0)?;
            let metadata: String = row.get(1)?;
            let enhanced: Option<String> = row.get(2)?;
            let mut val: Value = serde_json::from_str(&metadata).unwrap_or_default();
            if let Some(ep) = enhanced.filter(|s| !s.trim().is_empty())
                && let Some(obj) = val.as_object_mut()
                && obj.get("enhancedPrompt").and_then(Value::as_str).is_none()
            {
                obj.insert("enhancedPrompt".into(), Value::String(ep));
            }
            Ok((id.to_string(), val))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Resolves whether the latest non-archived session should resume or roll over after inactivity.
    pub fn resolve_active_chat_session_at(
        &self,
        now: i64,
        idle_reset_hours: u32,
    ) -> Result<ActiveSessionResolution> {
        self.resolve_active_chat_session_for_project_at(now, idle_reset_hours, None)
    }

    /// Resolves the latest non-archived session strictly scoped to `project_id`
    /// (`None` matches global non-project threads only).
    pub fn resolve_active_chat_session_for_project_at(
        &self,
        now: i64,
        idle_reset_hours: u32,
        project_id: Option<&str>,
    ) -> Result<ActiveSessionResolution> {
        let Some(latest) = self.get_latest_active_chat_thread(project_id)? else {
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
    /// When `project_id` is `Some(pid)`, returns ONLY threads belonging to `pid`.
    /// When `project_id` is `None`, returns ONLY global non-project threads (`project_id IS NULL`).
    pub fn list_chat_threads(
        &self,
        query: Option<&str>,
        limit: Option<usize>,
        project_id: Option<&str>,
    ) -> Result<Vec<ChatThreadSummary>> {
        let effective_limit = limit
            .unwrap_or(DEFAULT_THREAD_LIST_LIMIT)
            .clamp(1, MAX_THREAD_LIST_LIMIT) as i64;
        let trimmed = query.map(str::trim).filter(|s| !s.is_empty());
        let scoped = project_id.map(str::trim).filter(|s| !s.is_empty());

        match (scoped, trimmed) {
            (Some(pid), Some(q)) => {
                let pattern = format!("%{}%", escape_like_pattern(&q.to_lowercase()));
                let mut stmt = self.conn.prepare(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, NULL
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id = ?1 AND LOWER(title) LIKE ?2 ESCAPE '\\'
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT ?3",
                )?;
                let rows =
                    stmt.query_map(params![pid, pattern, effective_limit], map_thread_row)?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            }
            (Some(pid), None) => {
                let mut stmt = self.conn.prepare(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, NULL
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id = ?1
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![pid, effective_limit], map_thread_row)?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            }
            (None, Some(q)) => {
                let pattern = format!("%{}%", escape_like_pattern(&q.to_lowercase()));
                let mut stmt = self.conn.prepare(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, NULL
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id IS NULL AND LOWER(title) LIKE ?1 ESCAPE '\\'
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![pattern, effective_limit], map_thread_row)?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            }
            (None, None) => {
                let mut stmt = self.conn.prepare(
                    "SELECT id, title, created_at, updated_at, last_activity_at, message_count, last_agent_id, last_model_id, is_archived, project_id, NULL
                     FROM chat_threads
                     WHERE is_archived = 0 AND message_count > 0 AND project_id IS NULL
                     ORDER BY last_activity_at DESC, updated_at DESC, rowid DESC
                     LIMIT ?1",
                )?;
                let rows = stmt.query_map([effective_limit], map_thread_row)?;
                Ok(rows.collect::<std::result::Result<_, _>>()?)
            }
        }
    }

    /// Loads a thread summary and all ordered messages for viewing or resuming.
    pub fn get_chat_thread(&self, thread_id: &str) -> Result<Option<ChatThreadDetail>> {
        let Some(thread) = self.get_chat_thread_summary(thread_id)? else {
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
    fn approval_metadata_adds_execution_cost_to_existing_usage_once() {
        let mut receipt: ApprovalDelivery = serde_json::from_value(json!({
            "approvalId": 42,
            "status": "approved_once",
            "actionLabel": "Cloud Image Transfer",
            "destination": "openai/image",
            "summaryText": "Edited image",
            "artifacts": [{
                "artifactId": "edited",
                "parentArtifactId": "original",
                "variantIndex": 0,
                "filePath": "edited.png",
                "exifStripped": true,
                "costUsd": 0.04
            }],
            "editedFrom": "original.png",
        }))
        .unwrap();
        let mut meta = json!({
            "pendingApprovals": [{"id": 42}],
            "costUsd": 0.01,
            "runId": "original-run",
            "model": "openai/enhancer",
        });
        let mut content = "Pending approval".to_string();
        assert!(apply_approval_delivery(&mut meta, &mut content, &mut receipt).unwrap());
        assert!(!apply_approval_delivery(&mut meta, &mut content, &mut receipt).unwrap());
        assert_eq!(meta["costUsd"], 0.05);
        assert_eq!(meta["runId"], "original-run");
        assert_eq!(meta["model"], "openai/enhancer");
        assert_eq!(meta["imageModel"], "openai/image");
        assert_eq!(meta["approvalOutcomes"].as_array().unwrap().len(), 1);
        assert_eq!(meta["variants"][0]["parentArtifactId"], "original");
    }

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
            project_id: None,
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
            project_id: None,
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
            expired
                .expired_previous_thread
                .as_ref()
                .map(|t| t.id.as_str()),
            Some("t-1")
        );
        // Old thread remains intact in History.
        let history = db.list_chat_threads(None, None, None).unwrap();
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
            project_id: None,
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
            project_id: None,
            now: t0 + 100,
        })
        .unwrap();

        let all = db.list_chat_threads(None, None, None).unwrap();
        assert_eq!(
            all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["t-b", "t-a"]
        );

        // Literal % and _ must not act as wildcards.
        let filtered_pct = db.list_chat_threads(Some("100%_"), None, None).unwrap();
        assert!(filtered_pct.is_empty());
        let filtered_exact = db
            .list_chat_threads(Some("100% of billing_"), None, None)
            .unwrap();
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
            project_id: None,
            now: t0 + 200,
        })
        .unwrap();
        let reordered = db.list_chat_threads(None, None, None).unwrap();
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
    fn migration_projects_visual_metadata_and_tracks_approval_completion() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("v13.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(CHAT_SESSIONS_SCHEMA).unwrap();
        conn.execute_batch(
            r#"INSERT INTO chat_threads (id, title, created_at, updated_at, last_activity_at)
             VALUES ('legacy', 'Legacy Chat', 1, 1, 1);
             INSERT INTO chat_messages (thread_id, role, content, metadata_json, created_at)
             VALUES ('legacy', 'assistant', 'image', '{"artifactId":"source"}', 1),
                    ('legacy', 'assistant', 'paused', '{"runId":"edit","pendingApprovals":[{"payloadJson":"preview"}]}', 2),
                    ('legacy', 'user', 'another request', '{}', 3);
             PRAGMA user_version = 13;"#,
        )
        .unwrap();
        drop(conn);

        let db = Database::open(&path).unwrap();
        let recent = db.recent_assistant_visual_metadata("legacy").unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].1["artifactId"], "source");
        db.conn.execute(
            "UPDATE chat_messages SET metadata_json = ?1 WHERE thread_id = 'legacy' AND created_at = 2",
            [serde_json::json!({ "variants": [{ "artifactId": "edited" }] }).to_string()],
        ).unwrap();
        let recent = db.recent_assistant_visual_metadata("legacy").unwrap();
        assert_eq!(recent[0].1["variants"][0]["artifactId"], "edited");
        assert!(db.delete_chat_thread("legacy").unwrap());
        assert!(
            db.recent_assistant_visual_metadata("legacy")
                .unwrap()
                .is_empty()
        );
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

    #[test]
    fn project_scoped_threads_are_isolated_from_global_and_other_projects() {
        let db = Database::open_in_memory().unwrap();
        let t0 = 1_790_000_000;

        for (tid, content, pid, ts) in [
            ("global-1", "Global chat alpha", None, t0),
            ("proj-a-1", "Project A chat one", Some("proj-a"), t0 + 10),
            ("proj-a-2", "Project A chat two", Some("proj-a"), t0 + 20),
            ("proj-b-1", "Project B chat one", Some("proj-b"), t0 + 30),
        ] {
            db.append_chat_message(&NewChatMessage {
                thread_id: tid,
                role: "user",
                content,
                metadata: &json!({}),
                agent_id: None,
                model_id: None,
                title_hint: None,
                project_id: pid,
                now: ts,
            })
            .unwrap();
        }

        let global_threads = db.list_chat_threads(None, None, None).unwrap();
        assert_eq!(
            global_threads
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            vec!["global-1"]
        );

        let a_threads = db.list_chat_threads(None, None, Some("proj-a")).unwrap();
        assert_eq!(
            a_threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["proj-a-2", "proj-a-1"]
        );
        assert!(
            a_threads
                .iter()
                .all(|t| t.project_id.as_deref() == Some("proj-a"))
        );

        let a_filtered = db
            .list_chat_threads(Some("two"), None, Some("proj-a"))
            .unwrap();
        assert_eq!(a_filtered.len(), 1);
        assert_eq!(a_filtered[0].id, "proj-a-2");

        let b_threads = db.list_chat_threads(None, None, Some("proj-b")).unwrap();
        assert_eq!(
            b_threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["proj-b-1"]
        );

        let active_global = db
            .resolve_active_chat_session_for_project_at(t0 + 60, 24, None)
            .unwrap();
        assert_eq!(
            active_global.thread.as_ref().map(|t| t.id.as_str()),
            Some("global-1")
        );
        let active_a = db
            .resolve_active_chat_session_for_project_at(t0 + 60, 24, Some("proj-a"))
            .unwrap();
        assert_eq!(
            active_a.thread.as_ref().map(|t| t.id.as_str()),
            Some("proj-a-2")
        );
    }
}
