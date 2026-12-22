use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::sqlite::{Database, Result, now_unix};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRecord {
    pub id: String,
    pub run_id: String,
    pub agent_id: String,
    pub kind: String,
    pub parent_artifact_id: Option<String>,
    pub edited_from: Option<String>,
    pub variant_index: u32,
    pub file_path: String,
    pub prompt_used: String,
    pub provider: String,
    pub model: String,
    pub reference_ids_json: String,
    pub cost_usd: f64,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewArtifact {
    pub id: String,
    pub run_id: String,
    pub agent_id: String,
    pub kind: String,
    pub parent_artifact_id: Option<String>,
    pub edited_from: Option<String>,
    pub variant_index: u32,
    pub file_path: String,
    pub prompt_used: String,
    pub provider: String,
    pub model: String,
    pub reference_ids_json: String,
    pub cost_usd: f64,
}

impl Database {
    pub fn insert_artifact(&self, item: NewArtifact) -> Result<ArtifactRecord> {
        let created_at = now_unix();
        self.conn.execute(
            "INSERT INTO artifacts (
                id, run_id, agent_id, kind, parent_artifact_id, variant_index,
                file_path, prompt_used, provider, model, reference_ids_json, cost_usd, created_at, edited_from
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                item.id,
                item.run_id,
                item.agent_id,
                item.kind,
                item.parent_artifact_id,
                item.variant_index as i64,
                item.file_path,
                item.prompt_used,
                item.provider,
                item.model,
                item.reference_ids_json,
                item.cost_usd,
                created_at,
                item.edited_from,
            ],
        )?;
        Ok(ArtifactRecord {
            id: item.id,
            run_id: item.run_id,
            agent_id: item.agent_id,
            kind: item.kind,
            parent_artifact_id: item.parent_artifact_id,
            edited_from: item.edited_from,
            variant_index: item.variant_index,
            file_path: item.file_path,
            prompt_used: item.prompt_used,
            provider: item.provider,
            model: item.model,
            reference_ids_json: item.reference_ids_json,
            cost_usd: item.cost_usd,
            created_at,
        })
    }

    pub fn list_artifacts(
        &self,
        agent_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ArtifactRecord>> {
        let clamped = limit.clamp(1, 200) as i64;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<ArtifactRecord> {
            Ok(ArtifactRecord {
                id: row.get(0)?,
                run_id: row.get(1)?,
                agent_id: row.get(2)?,
                kind: row.get(3)?,
                parent_artifact_id: row.get(4)?,
                edited_from: row.get(13)?,
                variant_index: row.get::<_, i64>(5)? as u32,
                file_path: row.get(6)?,
                prompt_used: row.get(7)?,
                provider: row.get(8)?,
                model: row.get(9)?,
                reference_ids_json: row.get(10)?,
                cost_usd: row.get(11)?,
                created_at: row.get(12)?,
            })
        };

        let mut out = Vec::new();
        if let Some(aid) = agent_id.map(str::trim).filter(|s| !s.is_empty()) {
            let mut stmt = self.conn.prepare(
                "SELECT id, run_id, agent_id, kind, parent_artifact_id, variant_index,
                        file_path, prompt_used, provider, model, reference_ids_json, cost_usd, created_at, edited_from
                 FROM artifacts WHERE agent_id = ?1
                 ORDER BY created_at DESC, variant_index ASC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![aid, clamped], map_row)?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, run_id, agent_id, kind, parent_artifact_id, variant_index,
                        file_path, prompt_used, provider, model, reference_ids_json, cost_usd, created_at, edited_from
                 FROM artifacts
                 ORDER BY created_at DESC, variant_index ASC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![clamped], map_row)?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn get_artifact(&self, id: &str) -> Result<Option<ArtifactRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, run_id, agent_id, kind, parent_artifact_id, variant_index,
                    file_path, prompt_used, provider, model, reference_ids_json, cost_usd, created_at, edited_from
             FROM artifacts WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(ArtifactRecord {
                id: row.get(0)?,
                run_id: row.get(1)?,
                agent_id: row.get(2)?,
                kind: row.get(3)?,
                parent_artifact_id: row.get(4)?,
                edited_from: row.get(13)?,
                variant_index: row.get::<_, i64>(5)? as u32,
                file_path: row.get(6)?,
                prompt_used: row.get(7)?,
                provider: row.get(8)?,
                model: row.get(9)?,
                reference_ids_json: row.get(10)?,
                cost_usd: row.get(11)?,
                created_at: row.get(12)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }
}
