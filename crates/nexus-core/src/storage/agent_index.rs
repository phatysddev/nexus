//! Incremental routing metadata index. Markdown remains the authoritative catalog.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::agent_store::{Agent, AgentRegistry, RoutingDocument};
use super::brain_index::{build_fts5_query, embedding_to_le_bytes};
use super::sqlite::{Database, DbError, now_unix};
use crate::providers::router::Router;

pub(crate) const SCHEMA: &str = "
CREATE TABLE agent_routing_docs (
    agent_id TEXT PRIMARY KEY, content_hash TEXT NOT NULL, routing_text TEXT NOT NULL,
    embedding_model TEXT, updated_at INTEGER NOT NULL, eligible INTEGER NOT NULL
);
CREATE VIRTUAL TABLE agent_routing_fts USING fts5(
    agent_id UNINDEXED, name, category, routing_tags, capabilities, routing_examples,
    description, tokenize='unicode61 categories ''L* N* Co M*'''
);
CREATE TABLE agent_routing_vector_space (singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    model TEXT NOT NULL, dimension INTEGER NOT NULL);
CREATE TABLE chat_routing_runs (
    id INTEGER PRIMARY KEY, conversation_id TEXT NOT NULL, created_at INTEGER NOT NULL,
    routing_decision_json TEXT NOT NULL, outcome TEXT NOT NULL
);
";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingCandidate {
    pub agent_id: String,
    pub confidence: f32,
    pub retrieval_score: f32,
}

pub(crate) fn vector_ready(db: &Database, agent: &Agent) -> Result<bool, DbError> {
    let (_, _, hash) = agent.routing_document();
    Ok(db.conn().query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_routing_docs
         WHERE agent_id = ?1 AND content_hash = ?2 AND embedding_model IS NOT NULL)",
        params![agent.name, hash],
        |row| row.get(0),
    )?)
}

pub(crate) fn sync_catalog(db: &Database, registry: &AgentRegistry) -> Result<usize, DbError> {
    let tx = db.conn().unchecked_transaction()?;
    let has_vectors = vector_space(&tx)?.is_some();
    let mut previous: BTreeMap<String, (String, bool)> = {
        let mut stmt =
            tx.prepare("SELECT agent_id, content_hash, eligible FROM agent_routing_docs")?;
        stmt.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
            .collect::<Result<_, _>>()?
    };
    let mut changed = 0;
    for agent in registry.list() {
        let (doc, text, hash) = agent.routing_document();
        let eligible = agent.is_enabled() && agent.meta.auto_route_enabled;
        if let Some((old_hash, old_eligible)) = previous.remove(&agent.name)
            && old_hash == hash
        {
            if old_eligible != eligible {
                tx.execute(
                    "UPDATE agent_routing_docs SET eligible = ?1 WHERE agent_id = ?2",
                    params![eligible, agent.name],
                )?;
                changed += 1;
            }
            continue;
        }
        remove_document(&tx, &agent.name, has_vectors)?;
        tx.execute(
            "INSERT INTO agent_routing_docs (agent_id,content_hash,routing_text,updated_at,eligible)
             VALUES (?1,?2,?3,?4,?5)",
            params![agent.name, hash, text, now_unix(), eligible],
        )?;
        tx.execute(
            "INSERT INTO agent_routing_fts VALUES (?1,?1,?2,?3,?4,?5,?6)",
            params![
                doc.name,
                doc.category,
                doc.routing_tags.join("\n"),
                doc.capabilities.join("\n"),
                doc.routing_examples.join("\n"),
                doc.description
            ],
        )?;
        changed += 1;
    }
    for id in previous.keys() {
        remove_document(&tx, id, has_vectors)?;
        changed += 1;
    }
    tx.commit()?;
    Ok(changed)
}

fn remove_document(
    conn: &rusqlite::Connection,
    id: &str,
    has_vectors: bool,
) -> Result<(), DbError> {
    if has_vectors {
        conn.execute("DELETE FROM agent_routing_vec WHERE agent_id = ?1", [id])?;
    }
    conn.execute("DELETE FROM agent_routing_fts WHERE agent_id = ?1", [id])?;
    conn.execute("DELETE FROM agent_routing_docs WHERE agent_id = ?1", [id])?;
    Ok(())
}

fn vector_space(conn: &rusqlite::Connection) -> Result<Option<(String, u32)>, DbError> {
    Ok(conn
        .query_row(
            "SELECT model, dimension FROM agent_routing_vector_space",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn valid_vector(vector: &[f32]) -> bool {
    !vector.is_empty()
        && vector.len() <= 8192
        && vector.iter().all(|v| v.is_finite())
        && vector.iter().any(|v| *v != 0.0)
}

fn store_vector(
    db: &Database,
    id: &str,
    hash: &str,
    model: &str,
    vector: &[f32],
) -> Result<bool, DbError> {
    if !valid_vector(vector) {
        return Ok(false);
    }
    let tx = db.conn().unchecked_transaction()?;
    let current = tx
        .query_row(
            "SELECT content_hash FROM agent_routing_docs WHERE agent_id = ?1 AND eligible",
            [id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    if current.as_deref() != Some(hash) {
        return Ok(false);
    }
    let dimension = vector.len() as u32;
    if vector_space(&tx)?
        .as_ref()
        .is_none_or(|(m, d)| m != model || *d != dimension)
    {
        tx.execute_batch(&format!(
            "DROP TABLE IF EXISTS agent_routing_vec;
             CREATE VIRTUAL TABLE agent_routing_vec USING vec0(
                 agent_id TEXT PRIMARY KEY, embedding float[{dimension}] distance_metric=cosine
             );
             UPDATE agent_routing_docs SET embedding_model = NULL;"
        ))?;
        tx.execute(
            "INSERT OR REPLACE INTO agent_routing_vector_space VALUES (1, ?1, ?2)",
            params![model, dimension],
        )?;
    }
    tx.execute("DELETE FROM agent_routing_vec WHERE agent_id = ?1", [id])?;
    tx.execute(
        "INSERT INTO agent_routing_vec VALUES (?1, ?2)",
        params![id, embedding_to_le_bytes(vector)],
    )?;
    tx.execute(
        "UPDATE agent_routing_docs SET embedding_model = ?1 WHERE agent_id = ?2",
        params![model, id],
    )?;
    tx.commit()?;
    Ok(true)
}

pub(crate) async fn sync_embeddings(
    db: &Arc<Mutex<Database>>,
    router: &Router,
    local_only: bool,
) -> Result<usize, DbError> {
    let Some(target) = router.routing_index_target(local_only).await else {
        return Ok(0);
    };
    let model = target.model.to_string();
    let pending: Vec<(String, String, String)> = {
        let db = db.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = db.conn().prepare(
            "SELECT agent_id, content_hash, routing_text FROM agent_routing_docs
             WHERE eligible AND embedding_model IS NOT ?1 ORDER BY agent_id",
        )?;
        stmt.query_map([&model], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?
    };
    let mut count = 0;
    for (id, hash, text) in pending {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            router.embed_routing_text(&target, &text, local_only, true),
        )
        .await;
        let embedding = match result {
            Ok(Ok(embedding)) => embedding,
            Ok(Err(error)) => {
                tracing::debug!(error = %crate::redact::redact(&error.to_string()), "Agent embeddings unavailable");
                break;
            }
            Err(_) => break,
        };
        let db = db.lock().unwrap_or_else(|e| e.into_inner());
        count += usize::from(store_vector(&db, &id, &hash, &model, &embedding.vector)?);
    }
    Ok(count)
}

/// Returns every eligible agent in small catalogs, otherwise returns the fused Top-K.
pub(crate) async fn retrieve_candidate_agents(
    db: &Arc<Mutex<Database>>,
    agents: &[&Agent],
    router: &Router,
    query: &str,
    top_k: usize,
    allow_cloud_embeddings: bool,
    record_usage: bool,
) -> Result<Vec<RoutingCandidate>, DbError> {
    let space = vector_space(db.lock().unwrap_or_else(|e| e.into_inner()).conn())?;
    let local_only = !allow_cloud_embeddings;
    let mut embedding = None;
    if let Some((model, _)) = &space
        && let Some(target) = router.routing_query_target(model, local_only)
        && let Ok(Ok(output)) = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            router.embed_routing_text(
                &target,
                &crate::redact::redact(query),
                local_only,
                record_usage,
            ),
        )
        .await
        && valid_vector(&output.vector)
    {
        embedding = Some(output);
    }

    let db = db.lock().unwrap_or_else(|e| e.into_inner());
    let conn = db.conn();
    let mut scores = BTreeMap::new();
    let mut hashes = BTreeMap::new();
    let query = normalized(query);
    for agent in agents
        .iter()
        .filter(|a| a.is_enabled() && a.meta.auto_route_enabled)
    {
        let (doc, _, hash) = agent.routing_document();
        let (lexical, penalty) = lexical_score(&query, &doc);
        hashes.insert(agent.name.as_str(), hash);
        scores.insert(agent.name.clone(), (lexical, penalty, 0.0_f32));
    }
    let fresh = {
        let mut stmt =
            conn.prepare("SELECT agent_id, content_hash FROM agent_routing_docs WHERE eligible")?;
        stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|(id, hash)| hashes.get(id.as_str()) == Some(hash))
        .map(|(id, _)| id)
        .collect::<BTreeSet<_>>()
    };
    let mut lexical_ranks: Vec<_> = scores
        .iter()
        .filter(|(_, s)| s.0 > 0.0)
        .map(|(id, s)| (id.clone(), s.0))
        .collect();
    lexical_ranks.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut fts = Vec::new();
    if let Some(fts_query) = build_fts5_query(
        &query
            .split_whitespace()
            .take(64)
            .collect::<Vec<_>>()
            .join(" "),
    ) {
        let mut stmt = conn.prepare(
            "SELECT agent_id FROM agent_routing_fts WHERE agent_routing_fts MATCH ?1
             ORDER BY bm25(agent_routing_fts, 0, 2, 1, 3, 2, 2, 1), agent_id",
        )?;
        fts = stmt
            .query_map([fts_query], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|id| fresh.contains(id))
            .collect();
    }
    let mut vectors = Vec::new();
    if let Some(embedding) = embedding
        && vector_space(conn)? == Some((embedding.model, embedding.vector.len() as u32))
    {
        match cosine_ranks(conn, &fresh, &embedding.vector) {
            Ok(ranks) => vectors = ranks,
            Err(error) => {
                tracing::warn!(error = %crate::redact::redact(&error.to_string()), "Agent vector search unavailable")
            }
        }
    }
    for ranks in [
        lexical_ranks.into_iter().map(|(id, _)| id).collect(),
        fts,
        vectors.iter().map(|(id, _)| id.clone()).collect(),
    ] {
        for (rank, id) in ranks.into_iter().enumerate() {
            if let Some(score) = scores.get_mut(&id) {
                score.2 += 1.0 / (60.0 + rank as f32 + 1.0);
            }
        }
    }
    let vector_scores: BTreeMap<_, _> = vectors.into_iter().collect();
    let mut candidates: Vec<_> = scores
        .into_iter()
        .map(|(agent_id, (lexical, penalty, fused))| {
            let vector = vector_scores.get(&agent_id).copied().unwrap_or(0.0);
            let fused_rank = fused * (61.0 / 3.0);
            // Rank agreement can reinforce a strong signal, but rank alone is
            // not evidence that a request fits (especially in small catalogs).
            let confidence = lexical.max(vector * 0.85) * (0.85 + 0.15 * fused_rank);
            RoutingCandidate {
                confidence: (confidence - penalty).clamp(0.0, 1.0),
                retrieval_score: (fused_rank - penalty).max(0.0),
                agent_id,
            }
        })
        .collect();
    candidates.sort_by(|a, b| {
        b.retrieval_score
            .total_cmp(&a.retrieval_score)
            .then_with(|| b.confidence.total_cmp(&a.confidence))
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });
    candidates.truncate(top_k.clamp(1, 20));
    Ok(candidates)
}

fn cosine_ranks(
    conn: &rusqlite::Connection,
    fresh: &BTreeSet<String>,
    embedding: &[f32],
) -> Result<Vec<(String, f32)>, DbError> {
    // Read only fresh, eligible rows; opted-out documents cannot fill the Top-K.
    let mut stmt = conn.prepare(
        "SELECT vec_distance_cosine(embedding, ?2) FROM agent_routing_vec WHERE agent_id = ?1",
    )?;
    let bytes = embedding_to_le_bytes(embedding);
    let mut ranks = Vec::new();
    for id in fresh {
        if let Some(distance) = stmt
            .query_row(params![id, bytes], |row| row.get::<_, f32>(0))
            .optional()?
            && distance.is_finite()
            && distance < 1.0
        {
            ranks.push((id.clone(), 1.0 - distance));
        }
    }
    ranks.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ranks)
}

fn normalized(value: &str) -> String {
    let text: String = value
        .chars()
        .take(8000)
        .flat_map(char::to_lowercase)
        .map(|ch| {
            if ch.is_alphanumeric() || ('\u{0e00}'..='\u{0e7f}').contains(&ch) {
                ch
            } else {
                ' '
            }
        })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn phrase_match(query: &str, value: &str) -> bool {
    value.chars().count() >= 2
        && if value.contains(|ch| ('\u{0e00}'..='\u{0e7f}').contains(&ch)) {
            query.contains(value)
        } else {
            format!(" {query} ").contains(&format!(" {value} "))
        }
}

fn trigrams(word: &str) -> BTreeSet<[char; 3]> {
    let chars: Vec<_> = word.chars().take(512).collect();
    chars.windows(3).map(|w| [w[0], w[1], w[2]]).collect()
}

fn lexical_score(query: &str, doc: &RoutingDocument) -> (f32, f32) {
    let query_grams = trigrams(query);
    let query_tokens: BTreeSet<_> = query.split_whitespace().collect();
    let mut best = 0.0_f32;
    for (terms, weight) in [
        (doc.routing_tags.as_slice(), 0.90),
        (doc.capabilities.as_slice(), 0.84),
        (doc.routing_examples.as_slice(), 0.80),
        (std::slice::from_ref(&doc.name), 0.76),
        (std::slice::from_ref(&doc.category), 0.62),
        (std::slice::from_ref(&doc.description), 0.55),
        (std::slice::from_ref(&doc.output_type), 0.55),
    ] {
        for term in terms {
            let term = normalized(term);
            if term.is_empty() {
                continue;
            }
            let grams = trigrams(&term);
            let fuzzy = grams.intersection(&query_grams).count() as f32 / grams.len().max(1) as f32;
            let overlap = term
                .split_whitespace()
                .filter(|w| query_tokens.contains(w))
                .count() as f32
                / term.split_whitespace().count() as f32;
            let fit = if phrase_match(query, &term) {
                1.0
            } else {
                fuzzy.max(overlap) * 0.65
            };
            best = best.max(weight * fit);
        }
    }
    let penalty = if doc
        .anti_routing_examples
        .iter()
        .any(|s| phrase_match(query, &normalized(s)))
    {
        0.15
    } else {
        0.0
    };
    (best, penalty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::agent_store::parse_agent;

    #[test]
    fn routing_metadata_round_trips_and_incrementally_reconciles() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("illustrator.md");
        let mut agent = parse_agent(
            "---\nrouting_tags: [sprites, วาดภาพพิกเซล]\ncapabilities: [draw]\n\
             routing_examples: [draw a sprite]\nanti_routing_examples: [draw a diagram]\n\
             auto_route_enabled: false\n---\nPrivate system instructions",
            &source,
        )
        .unwrap();
        let db = Database::open_in_memory().unwrap();
        AgentRegistry::save_agent(dir.path(), &agent).unwrap();
        let (registry, errors) = AgentRegistry::load_dir(dir.path()).unwrap();
        assert!(errors.is_empty());
        assert_eq!(registry.get("illustrator").unwrap().meta, agent.meta);
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 1);
        db.conn()
            .execute("UPDATE agent_routing_docs SET updated_at = 42", [])
            .unwrap();
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 0);
        let (_, text, hash) = agent.routing_document();
        assert!(!text.contains("Private system instructions"));
        let row: (String, i64, bool) = db
            .conn()
            .query_row(
                "SELECT content_hash, updated_at, eligible FROM agent_routing_docs",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, (hash.clone(), 42, false));
        let count: i64 = db.conn().query_row(
            "SELECT count(*) FROM agent_routing_fts WHERE agent_routing_fts MATCH 'วาดภาพพิกเซล'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(count, 1);

        agent.meta.auto_route_enabled = true;
        AgentRegistry::save_agent(dir.path(), &agent).unwrap();
        let (registry, _) = AgentRegistry::load_dir(dir.path()).unwrap();
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 1);
        assert!(store_vector(&db, "illustrator", &hash, "ollama/test", &[0.0, 1.0]).unwrap());
        assert!(vector_ready(&db, &agent).unwrap());
        let ids = BTreeSet::from(["illustrator".into()]);
        assert_eq!(
            cosine_ranks(db.conn(), &ids, &[0.0, 1.0]).unwrap(),
            [("illustrator".into(), 1.0)]
        );
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 0);

        agent.meta.routing_tags.push("changed".into());
        AgentRegistry::save_agent(dir.path(), &agent).unwrap();
        let (registry, _) = AgentRegistry::load_dir(dir.path()).unwrap();
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 1);
        assert!(!vector_ready(&db, &agent).unwrap());
        assert!(!store_vector(&db, "illustrator", &hash, "ollama/test", &[0.0, 1.0]).unwrap());
        std::fs::remove_file(source).unwrap();
        let (registry, _) = AgentRegistry::load_dir(dir.path()).unwrap();
        assert_eq!(sync_catalog(&db, &registry).unwrap(), 1);
        let count: i64 = db
            .conn()
            .query_row("SELECT count(*) FROM agent_routing_fts", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
}
