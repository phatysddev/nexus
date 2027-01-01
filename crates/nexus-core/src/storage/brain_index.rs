//! Derived SQLite (`sqlite-vec` + `FTS5`) semantic & keyword index for Personal Brain.
//!
//! Markdown files under `<config>/brain/` remain the single source of truth;
//! all tables managed here (`brain_files`, `brain_chunks`, `brain_chunks_fts`,
//! `brain_chunks_vec`, `brain_index_meta`) can be dropped and rebuilt at any time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::NexusError;
use crate::config::{EmbeddingProvider, NexusConfig};
use crate::domain::brain::{
    BrainIndexStatus, BrainIndexSyncReport, BrainMatchMode, BrainScope, BrainSearchHit,
};
use crate::providers::Router;
use crate::redact::sanitize_brain_text;
use crate::storage::brain_store::Brain;
use crate::storage::sqlite::{Database, DbError, now_unix};

const RRF_K: f32 = 60.0;
// Short, ambiguous queries without lexical evidence need stronger similarity.
const MIN_VECTOR_COSINE_SIM: f32 = 0.28;
const MIN_SHORT_QUERY_COSINE_SIM: f32 = 0.40;
const EMBEDDING_RETRY_SECS: i64 = 60;
const MAX_UNSEGMENTED_TRIGRAMS: usize = 32;

static SEARCH_TOKEN: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    regex::Regex::new(r"[\p{L}\p{N}_][\p{L}\p{M}\p{N}_]*(?:-+[\p{L}\p{N}_][\p{L}\p{M}\p{N}_]*)*")
        .ok()
});

// Count letters and digits without combining marks so short queries in
// scripts such as Thai get the same early lexical check.
static SHORT_WORD: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"^(?:[\p{L}\p{N}]\p{M}*){1,4}$").ok());

fn search_tokens(text: &str) -> impl Iterator<Item = &str> {
    SEARCH_TOKEN.iter().flat_map(move |pattern| {
        pattern
            .find_iter(text)
            .map(|m| m.as_str())
            .filter(|token| token.chars().any(char::is_alphanumeric))
    })
}

fn is_identifier(token: &str) -> bool {
    token.contains(['-', '_']) || token.chars().any(|c| c.is_ascii_digit())
}

fn is_unsegmented_script_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0E00..=0x0E7F // Thai
        | 0x0E80..=0x0EFF // Lao
        | 0x1000..=0x109F // Myanmar
        | 0x1780..=0x17FF // Khmer
        | 0x3040..=0x30FF // Hiragana / Katakana
        | 0x3400..=0x4DBF // CJK Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0xAC00..=0xD7AF // Hangul Syllables
    )
}

fn has_unsegmented_script(text: &str) -> bool {
    text.chars().any(is_unsegmented_script_char)
}

fn extract_unsegmented_trigrams(token: &str) -> Vec<String> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() < 3 {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for window in chars.windows(3) {
        let tri: String = window.iter().collect();
        if seen.insert(tri.clone()) {
            out.push(tri);
        }
    }
    out
}

fn longest_common_substring_chars(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() || bc.is_empty() {
        return 0;
    }
    let mut prev = vec![0usize; bc.len() + 1];
    let mut curr = vec![0usize; bc.len() + 1];
    let mut best = 0usize;
    for &ca in &ac {
        for (j, &cb) in bc.iter().enumerate() {
            if ca == cb {
                let val = prev[j] + 1;
                curr[j + 1] = val;
                if val > best {
                    best = val;
                }
            } else {
                curr[j + 1] = 0;
            }
        }
        std::mem::swap(&mut prev, &mut curr);
        curr.fill(0);
    }
    best
}

fn build_trigram_fts5_query(tokens: &BTreeMap<String, bool>) -> (Option<String>, Vec<String>) {
    let mut seen = HashSet::new();
    let mut trigrams = Vec::new();
    let mut short_terms = Vec::new();
    for (token, exact) in tokens {
        if *exact || !has_unsegmented_script(token) {
            continue;
        }
        let token_trigrams = extract_unsegmented_trigrams(token);
        if token_trigrams.is_empty() {
            if token.chars().count() >= 2 && seen.insert(token.clone()) {
                short_terms.push(token.clone());
            }
            continue;
        }
        for tri in token_trigrams {
            if trigrams.len() >= MAX_UNSEGMENTED_TRIGRAMS {
                break;
            }
            if seen.insert(tri.clone()) {
                trigrams.push(format!("\"{}\"", tri.replace('"', "\"\"")));
            }
        }
    }
    let fts = (!trigrams.is_empty()).then(|| trigrams.join(" OR "));
    (fts, short_terms)
}

fn unsegmented_keyword_quality(query: &BTreeMap<String, bool>, row: &ChunkRow) -> Option<f32> {
    let heading = row.heading.to_lowercase();
    let body = row.content.to_lowercase();
    let exact_tokens: HashSet<_> = search_tokens(&heading)
        .chain(search_tokens(&body))
        .collect();
    if query
        .iter()
        .any(|(token, exact)| *exact && !exact_tokens.contains(token.as_str()))
    {
        return None;
    }

    let haystack = format!("{heading}\n{body}");
    let mut total = 0.0_f32;
    let mut count = 0usize;
    let mut any_unsegmented_match = false;
    for (token, exact) in query {
        if *exact {
            continue;
        }
        count += 1;
        if has_unsegmented_script(token) {
            if haystack.contains(token.as_str()) {
                total += 1.0;
                any_unsegmented_match = true;
            } else {
                let lcs_chars = longest_common_substring_chars(token, &haystack);
                let token_trigrams = extract_unsegmented_trigrams(token);
                let matched_trigrams = token_trigrams
                    .iter()
                    .filter(|tri| haystack.contains(tri.as_str()))
                    .count();
                if lcs_chars >= 4 && matched_trigrams >= 2 {
                    let token_chars = token.chars().count().max(1) as f32;
                    total += (0.45 + 0.45 * (lcs_chars as f32 / token_chars)).min(0.90);
                    any_unsegmented_match = true;
                }
            }
        } else if exact_tokens.contains(token.as_str()) {
            total += 1.0;
        }
    }

    if !any_unsegmented_match || count == 0 {
        return None;
    }
    let score = total / count as f32;
    (score >= 0.35).then_some(score)
}

fn keyword_quality(query: &BTreeMap<String, bool>, row: &ChunkRow, bm25: f32) -> Option<f32> {
    if !bm25.is_finite() || bm25 >= 0.0 {
        return None;
    }
    let heading = row.heading.to_lowercase();
    let body = row.content.to_lowercase();
    let tokens: HashSet<_> = search_tokens(&heading)
        .chain(search_tokens(&body))
        .collect();
    let matched = query
        .keys()
        .filter(|token| tokens.contains(token.as_str()))
        .count();
    let coverage = matched as f32 / query.len() as f32;
    if query
        .iter()
        .any(|(token, exact)| *exact && !tokens.contains(token.as_str()))
        || coverage < 0.5
    {
        return None;
    }
    let strength = -bm25 / query.len() as f32;
    // FTS5 floors IDF near zero for common terms and in small indexes.
    // Multiple meaningful terms can establish coverage there, but a lone
    // partial term must also carry useful BM25 evidence.
    if matched == 1 && query.len() > 1 && strength < 0.1 {
        return None;
    }
    Some(coverage * (0.43 + 0.57 * strength / (1.0 + strength)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownChunk {
    pub heading: String,
    pub content: String,
    pub token_estimate: usize,
}

#[derive(Debug, Clone)]
pub struct BrainSearchHitWithContent {
    pub hit: BrainSearchHit,
    pub content: String,
    pub token_estimate: usize,
}

pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    if chars == 0 {
        0
    } else {
        chars.div_ceil(4).max(1)
    }
}

pub fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn embedding_to_le_bytes(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(std::mem::size_of_val(vec));
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

fn scope_to_str(scope: BrainScope) -> &'static str {
    scope.dir_name()
}

fn parse_scope_str(raw: &str) -> BrainScope {
    match raw.trim().to_ascii_lowercase().as_str() {
        "agents" => BrainScope::Agents,
        "projects" => BrainScope::Projects,
        _ => BrainScope::Personal,
    }
}

fn parse_atx_heading(line: &str) -> Option<(usize, String)> {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim();
    if title.is_empty() {
        None
    } else {
        Some((hashes, title.to_string()))
    }
}

fn fence_marker(line: &str) -> Option<&'static str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

fn split_with_overlap(text: &str, max_chars: usize, overlap_chars: usize) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let max_chars = max_chars.max(64);
    let overlap_chars = overlap_chars.min(max_chars / 2);

    let char_offsets: Vec<(usize, char)> = trimmed.char_indices().collect();
    let total_chars = char_offsets.len();
    if total_chars <= max_chars {
        return vec![trimmed.to_string()];
    }

    let mut chunks = Vec::new();
    let mut start_char = 0usize;

    while start_char < total_chars {
        let end_limit = (start_char + max_chars).min(total_chars);
        let mut end_char = end_limit;

        if end_limit < total_chars {
            let start_byte = char_offsets[start_char].0;
            let limit_byte = char_offsets[end_limit].0;
            let window = &trimmed[start_byte..limit_byte];
            let min_split_bytes = window.len() / 3;

            let split_rel = window
                .rfind("\n\n")
                .filter(|&i| i >= min_split_bytes)
                .or_else(|| window.rfind('\n').filter(|&i| i >= min_split_bytes))
                .or_else(|| {
                    window
                        .rfind(char::is_whitespace)
                        .filter(|&i| i >= min_split_bytes)
                });

            if let Some(rel) = split_rel {
                let target_byte = start_byte + rel;
                if let Some(pos) = char_offsets[start_char..end_limit]
                    .iter()
                    .position(|(b, _)| *b >= target_byte)
                {
                    let candidate = start_char + pos;
                    if candidate > start_char {
                        end_char = candidate;
                    }
                }
            }
        }

        let slice_start = char_offsets[start_char].0;
        let slice_end = if end_char >= total_chars {
            trimmed.len()
        } else {
            char_offsets[end_char].0
        };
        let piece = trimmed[slice_start..slice_end].trim();
        if !piece.is_empty() {
            chunks.push(piece.to_string());
        }

        if end_char >= total_chars {
            break;
        }
        let next_start = end_char.saturating_sub(overlap_chars);
        start_char = if next_start <= start_char {
            end_char
        } else {
            next_start
        };
    }

    chunks
}

/// Heading-aware Markdown chunker respecting `chunk_size_chars` and `chunk_overlap_chars`.
pub fn chunk_markdown(
    content: &str,
    chunk_size_chars: usize,
    chunk_overlap_chars: usize,
) -> Vec<MarkdownChunk> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut heading_stack: Vec<(usize, String)> = Vec::new();
    let mut active_heading = String::new();
    let mut current_lines: Vec<&str> = Vec::new();
    let mut active_fence: Option<&'static str> = None;

    let flush_section = |heading: &str, lines: &mut Vec<&str>, out: &mut Vec<(String, String)>| {
        let body = lines.join("\n");
        let trimmed = body.trim();
        if !trimmed.is_empty() {
            out.push((heading.to_string(), trimmed.to_string()));
        }
        lines.clear();
    };

    for line in content.lines() {
        if let Some(marker) = fence_marker(line) {
            match active_fence {
                Some(open) if open == marker => active_fence = None,
                None => active_fence = Some(marker),
                _ => {}
            }
            current_lines.push(line);
            continue;
        }

        if active_fence.is_none()
            && let Some((level, title)) = parse_atx_heading(line)
        {
            flush_section(&active_heading, &mut current_lines, &mut sections);
            while heading_stack.last().is_some_and(|(lvl, _)| *lvl >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, title));
            active_heading = heading_stack
                .iter()
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(" > ");
            current_lines.push(line);
            continue;
        }

        current_lines.push(line);
    }
    flush_section(&active_heading, &mut current_lines, &mut sections);

    let mut chunks = Vec::new();
    for (heading, body) in sections {
        for piece in split_with_overlap(&body, chunk_size_chars, chunk_overlap_chars) {
            let token_estimate = estimate_tokens(&piece);
            chunks.push(MarkdownChunk {
                heading: heading.clone(),
                content: piece,
                token_estimate,
            });
        }
    }

    if chunks.is_empty() && !content.trim().is_empty() {
        for piece in split_with_overlap(content, chunk_size_chars, chunk_overlap_chars) {
            let token_estimate = estimate_tokens(&piece);
            chunks.push(MarkdownChunk {
                heading: String::new(),
                content: piece,
                token_estimate,
            });
        }
    }

    chunks
}

/// Converts a user search query into a safe SQLite FTS5 `OR` query string.
pub fn build_fts5_query(raw: &str) -> Option<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    if tokens.is_empty() {
        return None;
    }
    let quoted: Vec<String> = tokens
        .into_iter()
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    Some(quoted.join(" OR "))
}

/// Converts a user search query into safe SQLite FTS5 terms. Identifier
/// phrases are required and are checked literally against the candidate text.
fn brain_fts_query(tokens: &BTreeMap<String, bool>) -> Option<String> {
    let mut required = Vec::new();
    let mut optional = Vec::new();
    for (token, exact) in tokens {
        let phrase = format!("\"{token}\"");
        if *exact {
            required.push(phrase);
        } else {
            optional.push(phrase);
        }
    }
    if !required.is_empty() {
        Some(required.join(" AND "))
    } else if !optional.is_empty() {
        Some(optional.join(" OR "))
    } else {
        None
    }
}

fn make_snippet(content: &str, query: &str, max_chars: usize) -> String {
    let compact = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let total = compact.chars().count();
    if total <= max_chars {
        return compact;
    }

    let lower = compact.to_lowercase();
    let first_match_byte = search_tokens(query)
        .filter(|tok| tok.chars().count() >= 2)
        .filter_map(|tok| {
            let tok_lower = tok.to_lowercase();
            lower.find(&tok_lower).or_else(|| {
                if has_unsegmented_script(&tok_lower) {
                    extract_unsegmented_trigrams(&tok_lower)
                        .into_iter()
                        .filter_map(|tri| lower.find(&tri))
                        .min()
                } else {
                    None
                }
            })
        })
        .min();

    let char_indices: Vec<(usize, char)> = compact.char_indices().collect();
    let match_char_idx = first_match_byte
        .and_then(|b| char_indices.iter().position(|(idx, _)| *idx >= b))
        .unwrap_or(0);

    let start_char = match_char_idx.saturating_sub(max_chars / 3);
    let end_char = (start_char + max_chars).min(total);
    let start_byte = char_indices[start_char].0;
    let end_byte = if end_char >= total {
        compact.len()
    } else {
        char_indices[end_char].0
    };

    let mut out = String::new();
    if start_char > 0 {
        out.push('…');
    }
    out.push_str(compact[start_byte..end_byte].trim());
    if end_char < total {
        out.push('…');
    }
    out
}

fn table_exists(conn: &rusqlite::Connection, name: &str) -> Result<bool, DbError> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table', 'view') AND name = ?1",
        [name],
        |r| r.get(0),
    )?;
    Ok(exists > 0)
}

fn read_meta(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>, DbError> {
    conn.query_row(
        "SELECT value FROM brain_index_meta WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .optional()
    .map_err(Into::into)
}

fn write_meta(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), DbError> {
    conn.execute(
        "INSERT INTO brain_index_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn delete_meta(conn: &rusqlite::Connection, key: &str) -> Result<(), DbError> {
    conn.execute("DELETE FROM brain_index_meta WHERE key = ?1", [key])?;
    Ok(())
}

fn drop_vec_table(conn: &rusqlite::Connection) -> Result<(), DbError> {
    conn.execute("DROP TABLE IF EXISTS brain_chunks_vec", [])?;
    Ok(())
}

fn create_vec_table(conn: &rusqlite::Connection, dim: usize) -> Result<(), DbError> {
    if dim == 0 {
        return Ok(());
    }
    let sql = format!(
        "CREATE VIRTUAL TABLE IF NOT EXISTS brain_chunks_vec USING vec0(
            chunk_id INTEGER PRIMARY KEY,
            embedding float[{dim}] distance_metric=cosine
        )"
    );
    conn.execute(&sql, [])?;
    Ok(())
}

pub fn has_brain_index_entries(db: &Database) -> Result<bool, DbError> {
    let count: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM brain_files", [], |r| r.get(0))?;
    Ok(count > 0)
}

pub fn get_brain_index_status(
    db: &Database,
    config: &NexusConfig,
    watcher_running: bool,
) -> Result<BrainIndexStatus, DbError> {
    let conn = db.conn();
    let indexed_files: i64 =
        conn.query_row("SELECT COUNT(*) FROM brain_files", [], |r| r.get(0))?;
    let indexed_chunks: i64 =
        conn.query_row("SELECT COUNT(*) FROM brain_chunks", [], |r| r.get(0))?;
    let vec_exists = table_exists(conn, "brain_chunks_vec")?;
    let vector_chunks: i64 = if vec_exists {
        conn.query_row("SELECT COUNT(*) FROM brain_chunks_vec", [], |r| r.get(0))?
    } else {
        0
    };
    let embedding_model = read_meta(conn, "embedding_model")?.filter(|s| !s.is_empty());
    let embedding_dim = read_meta(conn, "embedding_dim")?.and_then(|v| v.parse::<usize>().ok());
    let last_synced_at = read_meta(conn, "last_synced_at")?.and_then(|v| v.parse::<i64>().ok());
    let stored_source = read_meta(conn, "active_source")?.filter(|s| !s.is_empty());
    let stored_reason = read_meta(conn, "fallback_reason")?.filter(|s| !s.is_empty());

    let provider_label = || {
        embedding_model
            .as_deref()
            .and_then(|m| m.split_once('/').map(|(p, _)| p))
            .map(|p| match p {
                "ollama" => "Ollama",
                "openai" => "OpenAI",
                "gemini" => "Gemini",
                _ => p,
            })
            .unwrap_or("Vector + FTS5")
            .to_string()
    };

    let (active_source, fallback_reason) = if !config.memory.semantic_search_enabled
        || config.memory.embedding_provider == EmbeddingProvider::Disabled
    {
        ("Disabled (FTS5)".to_string(), None)
    } else if vector_chunks == 0 {
        (
            "FTS5 fallback".to_string(),
            stored_reason.or_else(|| {
                (indexed_chunks > 0).then(|| "No embedding vectors generated".to_string())
            }),
        )
    } else if indexed_chunks > 0 && vector_chunks < indexed_chunks {
        let suffix = stored_reason
            .as_deref()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        (
            stored_source
                .filter(|s| s != "FTS5 fallback" && s != "Disabled (FTS5)")
                .unwrap_or_else(|| "Partial vector + FTS5".to_string()),
            Some(format!(
                "{vector_chunks}/{indexed_chunks} chunks embedded{suffix}"
            )),
        )
    } else {
        (
            stored_source
                .filter(|s| s != "FTS5 fallback" && s != "Disabled (FTS5)")
                .unwrap_or_else(provider_label),
            None,
        )
    };

    Ok(BrainIndexStatus {
        indexed_files: indexed_files.max(0) as usize,
        indexed_chunks: indexed_chunks.max(0) as usize,
        vector_chunks: vector_chunks.max(0) as usize,
        semantic_search_enabled: config.memory.semantic_search_enabled,
        active_source,
        embedding_provider: config.memory.embedding_provider.as_str().to_string(),
        embedding_model,
        embedding_dim,
        last_synced_at,
        watcher_running,
        fallback_reason,
    })
}

#[derive(Debug, Clone)]
struct DiskBrainFile {
    file_path: String,
    scope: BrainScope,
    sha256: String,
    mtime: i64,
    content: String,
}

#[derive(Debug, Clone)]
struct ExistingBrainFile {
    sha256: String,
}

fn collect_disk_brain_files(brain: &Brain) -> Result<Vec<DiskBrainFile>, NexusError> {
    let docs = brain.list()?;
    let mut out = Vec::with_capacity(docs.len());
    for doc in docs {
        let content = sanitize_brain_text(&brain.read(&doc.path)?);
        let full = brain.resolve(&doc.path)?;
        let mtime = super::safe_fs::open(brain.root(), &full)?
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(DiskBrainFile {
            file_path: doc.path,
            scope: doc.scope,
            sha256: sha256_hex(&content),
            mtime,
            content,
        });
    }
    Ok(out)
}

fn active_source_label(provider: &str) -> &'static str {
    match provider {
        "ollama" => "Ollama",
        "openai" => "OpenAI",
        "gemini" => "Gemini",
        _ => "Vector + FTS5",
    }
}

struct SyncDbSnapshot {
    existing: HashMap<String, ExistingBrainFile>,
    meta_model: Option<String>,
    meta_dim: Option<usize>,
    meta_source: Option<String>,
    vec_exists: bool,
    vec_count: usize,
    chunk_count: usize,
    embedding_policy: Option<String>,
    last_synced_at: Option<i64>,
}

fn load_sync_snapshot(db: &Arc<Mutex<Database>>) -> Result<SyncDbSnapshot, DbError> {
    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let conn = guard.conn();
    let mut existing = HashMap::new();
    let mut stmt = conn.prepare("SELECT file_path, sha256 FROM brain_files")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (path, sha256) = row?;
        existing.insert(path, ExistingBrainFile { sha256 });
    }
    let meta_model = read_meta(conn, "embedding_model")?.filter(|s| !s.is_empty());
    let meta_dim = read_meta(conn, "embedding_dim")?.and_then(|v| v.parse::<usize>().ok());
    let meta_source = read_meta(conn, "active_source")?.filter(|s| !s.is_empty());
    let vec_exists = table_exists(conn, "brain_chunks_vec")?;
    let vec_count = if vec_exists {
        conn.query_row("SELECT COUNT(*) FROM brain_chunks_vec", [], |r| {
            r.get::<_, i64>(0)
        })?
        .max(0) as usize
    } else {
        0
    };
    let chunk_count = conn.query_row("SELECT COUNT(*) FROM brain_chunks", [], |r| {
        r.get::<_, i64>(0)
    })?;
    let embedding_policy = read_meta(conn, "embedding_policy")?;
    let last_synced_at = read_meta(conn, "last_synced_at")?.and_then(|v| v.parse().ok());
    Ok(SyncDbSnapshot {
        existing,
        meta_model,
        meta_dim,
        meta_source,
        vec_exists,
        vec_count,
        chunk_count: chunk_count.max(0) as usize,
        embedding_policy,
        last_synced_at,
    })
}

#[derive(Debug, Clone)]
struct PreparedChunk {
    heading: String,
    content: String,
    token_estimate: usize,
    embedding: Option<Vec<f32>>,
}

#[derive(Debug, Clone)]
struct PreparedFileUpdate {
    file: DiskBrainFile,
    chunks: Vec<PreparedChunk>,
    embedding_model: Option<String>,
    embedding_dim: Option<usize>,
}

/// Incrementally syncs Markdown files in `brain` into SQLite (`brain_files`,
/// `brain_chunks`, `brain_chunks_fts`, `brain_chunks_vec`).
pub async fn sync_brain_index(
    brain: &Brain,
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    watcher_running: bool,
) -> Result<BrainIndexSyncReport, NexusError> {
    sync_brain_index_with_privacy(brain, db, router, config, watcher_running, false).await
}

pub(crate) async fn sync_brain_index_with_privacy(
    brain: &Brain,
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    watcher_running: bool,
    local_only: bool,
) -> Result<BrainIndexSyncReport, NexusError> {
    sync_brain_index_inner(
        brain,
        db,
        router,
        config,
        watcher_running,
        false,
        local_only,
    )
    .await
}

/// Drops derived vector state and performs a full clean re-index of all brain files.
pub async fn reindex_all_brain(
    brain: &Brain,
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    watcher_running: bool,
) -> Result<BrainIndexSyncReport, NexusError> {
    sync_brain_index_inner(brain, db, router, config, watcher_running, true, false).await
}

async fn sync_brain_index_inner(
    brain: &Brain,
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    watcher_running: bool,
    force_rebuild: bool,
    local_only: bool,
) -> Result<BrainIndexSyncReport, NexusError> {
    // An older watcher scan must not commit after a sync triggered by a write.
    let _sync = brain.index_sync.lock().await;
    let local_only = local_only || config.privacy.is_local_only_enforced();
    let disk_files = collect_disk_brain_files(brain)?;
    let files_scanned = disk_files.len();
    let disk_paths: HashSet<String> = disk_files.iter().map(|f| f.file_path.clone()).collect();

    let snapshot = load_sync_snapshot(db)?;
    let removed_paths: Vec<String> = if force_rebuild {
        snapshot.existing.keys().cloned().collect()
    } else {
        snapshot
            .existing
            .keys()
            .filter(|p| !disk_paths.contains(*p))
            .cloned()
            .collect()
    };
    let files_removed = if force_rebuild {
        snapshot
            .existing
            .keys()
            .filter(|p| !disk_paths.contains(*p))
            .count()
    } else {
        removed_paths.len()
    };

    let embeddings_enabled = config.memory.semantic_search_enabled
        && config.memory.embedding_provider != EmbeddingProvider::Disabled;

    let embedding_policy = format!(
        "{}:{}:{}:{}",
        embeddings_enabled,
        config.memory.embedding_provider.as_str(),
        config
            .memory
            .embedding_model
            .as_deref()
            .unwrap_or_default()
            .trim(),
        config.privacy.is_local_only_enforced(),
    );
    // Adopt the current settings on legacy indexes and retry notes that were
    // indexed while the embedding model was unavailable.
    let policy_changed = snapshot.embedding_policy.as_deref() != Some(&embedding_policy);
    let retry_missing = embeddings_enabled
        && snapshot.vec_count < snapshot.chunk_count
        && snapshot
            .last_synced_at
            .is_none_or(|last| now_unix().saturating_sub(last) >= EMBEDDING_RETRY_SECS)
        && router.resolve_embedding_target(local_only).is_some();
    let rebuild_files = force_rebuild || policy_changed || retry_missing;

    let needs_any_update = rebuild_files
        || !removed_paths.is_empty()
        || disk_files.iter().any(|f| {
            snapshot
                .existing
                .get(&f.file_path)
                .map(|ex| ex.sha256 != f.sha256)
                .unwrap_or(true)
        });

    if !needs_any_update && !disk_files.is_empty() {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let status = get_brain_index_status(&guard, config, watcher_running)?;
        return Ok(BrainIndexSyncReport {
            files_scanned,
            files_updated: 0,
            files_skipped: files_scanned,
            files_removed: 0,
            chunks_indexed: status.indexed_chunks,
            vector_rebuilt: false,
            status,
        });
    }

    let mut files_to_update: Vec<DiskBrainFile> = Vec::new();
    let mut files_skipped = 0usize;
    for file in &disk_files {
        let unchanged = !rebuild_files
            && snapshot
                .existing
                .get(&file.file_path)
                .map(|ex| ex.sha256 == file.sha256)
                .unwrap_or(false);
        if unchanged {
            files_skipped += 1;
        } else {
            files_to_update.push(file.clone());
        }
    }

    let chunk_size = config.memory.chunk_size_chars;
    let chunk_overlap = config.memory.chunk_overlap_chars;

    // First pass: chunk and embed files scheduled for update.
    let mut active_provider_label = if embeddings_enabled {
        "FTS5 fallback".to_string()
    } else {
        "Disabled (FTS5)".to_string()
    };
    let preferred_model = (!force_rebuild && !policy_changed)
        .then_some(snapshot.meta_model.as_deref())
        .flatten();
    let mut observed_model: Option<String> = None;
    let mut observed_dim: Option<usize> = None;
    let mut last_embed_reason: Option<String> = None;
    let mut total_chunks_prepared = 0usize;
    let mut total_chunks_embedded = 0usize;

    let mut prepared_updates: Vec<PreparedFileUpdate> = Vec::with_capacity(files_to_update.len());
    for file in files_to_update {
        let raw_chunks = chunk_markdown(&file.content, chunk_size, chunk_overlap);
        let mut prepared_chunks = Vec::with_capacity(raw_chunks.len());
        let mut file_model = None;
        let mut file_dim = None;

        for chunk in raw_chunks {
            total_chunks_prepared += 1;
            let embedding = if embeddings_enabled {
                let (out_opt, reason_opt) = router
                    .embed_text_with_reason(
                        &chunk.content,
                        observed_model.as_deref().or(preferred_model),
                        local_only,
                    )
                    .await;
                match out_opt {
                    Some(out)
                        if observed_model
                            .as_ref()
                            .is_none_or(|model| *model == out.model)
                            && observed_dim.is_none_or(|dim| dim == out.vector.len()) =>
                    {
                        active_provider_label = active_source_label(&out.provider).to_string();
                        observed_model = Some(out.model.clone());
                        observed_dim = Some(out.vector.len());
                        file_model = Some(out.model);
                        file_dim = Some(out.vector.len());
                        total_chunks_embedded += 1;
                        Some(out.vector)
                    }
                    Some(_) => {
                        last_embed_reason =
                            Some("Embedding model or dimensions changed during sync".into());
                        None
                    }
                    None => {
                        if let Some(reason) = reason_opt {
                            last_embed_reason = Some(reason);
                        }
                        None
                    }
                }
            } else {
                None
            };

            prepared_chunks.push(PreparedChunk {
                heading: chunk.heading,
                content: chunk.content,
                token_estimate: chunk.token_estimate,
                embedding,
            });
        }

        prepared_updates.push(PreparedFileUpdate {
            file,
            chunks: prepared_chunks,
            embedding_model: file_model,
            embedding_dim: file_dim,
        });
    }

    // Preserve previous active_source on deletion-only syncs when vectors remain.
    if prepared_updates.is_empty()
        && embeddings_enabled
        && snapshot.vec_count > 0
        && let Some(prev_src) = snapshot
            .meta_source
            .as_deref()
            .filter(|s| *s != "FTS5 fallback" && *s != "Disabled (FTS5)")
    {
        active_provider_label = prev_src.to_string();
    }

    // Detect vector dimension or embedding model changes across existing files.
    let dim_mismatch = match (snapshot.meta_dim, observed_dim) {
        (Some(prev), Some(next)) if prev != next => true,
        (None, Some(_)) if snapshot.vec_count == 0 && files_skipped > 0 => true,
        _ => false,
    };
    let model_mismatch = matches!(
        (snapshot.meta_model.as_deref(), observed_model.as_deref()),
        (Some(prev), Some(next)) if prev != next
    );

    let mut vector_rebuilt = force_rebuild
        || (policy_changed && snapshot.vec_exists)
        || dim_mismatch
        || model_mismatch
        || (!embeddings_enabled && snapshot.vec_exists);

    // If vector space changed while some files were skipped, re-embed skipped files so the
    // vector table stays consistent with every chunk on disk.
    if vector_rebuilt && embeddings_enabled && files_skipped > 0 {
        let already_updated: HashSet<String> = prepared_updates
            .iter()
            .map(|u| u.file.file_path.clone())
            .collect();
        for file in &disk_files {
            if already_updated.contains(&file.file_path) {
                continue;
            }
            let raw_chunks = chunk_markdown(&file.content, chunk_size, chunk_overlap);
            let mut prepared_chunks = Vec::with_capacity(raw_chunks.len());
            let mut file_model = None;
            let mut file_dim = None;
            for chunk in raw_chunks {
                total_chunks_prepared += 1;
                let (out_opt, reason_opt) = router
                    .embed_text_with_reason(&chunk.content, observed_model.as_deref(), local_only)
                    .await;
                let embedding = match out_opt {
                    Some(out)
                        if observed_model
                            .as_ref()
                            .is_none_or(|model| *model == out.model)
                            && observed_dim.is_none_or(|dim| dim == out.vector.len()) =>
                    {
                        active_provider_label = active_source_label(&out.provider).to_string();
                        observed_model = Some(out.model.clone());
                        observed_dim = Some(out.vector.len());
                        file_model = Some(out.model);
                        file_dim = Some(out.vector.len());
                        total_chunks_embedded += 1;
                        Some(out.vector)
                    }
                    Some(_) => {
                        last_embed_reason =
                            Some("Embedding model or dimensions changed during sync".into());
                        None
                    }
                    None => {
                        if let Some(reason) = reason_opt {
                            last_embed_reason = Some(reason);
                        }
                        None
                    }
                };
                prepared_chunks.push(PreparedChunk {
                    heading: chunk.heading,
                    content: chunk.content,
                    token_estimate: chunk.token_estimate,
                    embedding,
                });
            }
            prepared_updates.push(PreparedFileUpdate {
                file: file.clone(),
                chunks: prepared_chunks,
                embedding_model: file_model,
                embedding_dim: file_dim,
            });
        }
        files_skipped = 0;
    }

    // Apply all SQLite updates inside a single transaction.
    let files_updated = prepared_updates.len();
    let mut chunks_indexed = 0usize;
    let now = now_unix();

    let status = (|| -> Result<BrainIndexStatus, DbError> {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let conn = guard.conn();
        let tx = conn.unchecked_transaction()?;

        if force_rebuild || policy_changed || dim_mismatch || model_mismatch || !embeddings_enabled
        {
            drop_vec_table(&tx)?;
            if force_rebuild {
                tx.execute("DELETE FROM brain_chunks", [])?;
                tx.execute("DELETE FROM brain_files", [])?;
            }
        }

        if let Some(dim) = observed_dim
            && !table_exists(&tx, "brain_chunks_vec")?
        {
            create_vec_table(&tx, dim)?;
            vector_rebuilt = true;
        }

        let vec_active = observed_dim.is_some() && table_exists(&tx, "brain_chunks_vec")?;

        let remove_file_rows = |tx: &rusqlite::Transaction<'_>,
                                path: &str|
         -> Result<(), DbError> {
            if table_exists(tx, "brain_chunks_vec")? {
                let mut id_stmt = tx.prepare("SELECT id FROM brain_chunks WHERE file_path = ?1")?;
                let ids: Vec<i64> = id_stmt
                    .query_map([path], |r| r.get(0))?
                    .collect::<std::result::Result<_, _>>()?;
                for cid in ids {
                    tx.execute("DELETE FROM brain_chunks_vec WHERE chunk_id = ?1", [cid])?;
                }
            }
            // Explicit chunk deletion ensures FTS5 AFTER DELETE trigger fires.
            tx.execute("DELETE FROM brain_chunks WHERE file_path = ?1", [path])?;
            tx.execute("DELETE FROM brain_files WHERE file_path = ?1", [path])?;
            Ok(())
        };

        if !force_rebuild {
            for path in &removed_paths {
                remove_file_rows(&tx, path)?;
            }
        }

        for update in &prepared_updates {
            if !force_rebuild {
                remove_file_rows(&tx, &update.file.file_path)?;
            }
            tx.execute(
                "INSERT INTO brain_files (file_path, scope, sha256, mtime, embedding_model, embedding_dim, indexed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    update.file.file_path,
                    scope_to_str(update.file.scope),
                    update.file.sha256,
                    update.file.mtime,
                    update.embedding_model,
                    update.embedding_dim.map(|d| d as i64),
                    now,
                ],
            )?;

            for chunk in &update.chunks {
                tx.execute(
                    "INSERT INTO brain_chunks (file_path, scope, heading, content, token_estimate)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        update.file.file_path,
                        scope_to_str(update.file.scope),
                        chunk.heading,
                        chunk.content,
                        chunk.token_estimate as i64,
                    ],
                )?;
                let chunk_id = tx.last_insert_rowid();
                chunks_indexed += 1;

                if vec_active
                    && let Some(vec) = &chunk.embedding
                    && Some(vec.len()) == observed_dim
                {
                    let blob = embedding_to_le_bytes(vec);
                    tx.execute(
                        "INSERT INTO brain_chunks_vec (chunk_id, embedding) VALUES (?1, ?2)",
                        params![chunk_id, blob],
                    )?;
                }
            }
        }

        write_meta(&tx, "last_synced_at", &now.to_string())?;
        write_meta(&tx, "embedding_policy", &embedding_policy)?;
        if let Some(dim) = observed_dim {
            write_meta(&tx, "embedding_dim", &dim.to_string())?;
        } else if !embeddings_enabled || force_rebuild || policy_changed {
            delete_meta(&tx, "embedding_dim")?;
        }
        if let Some(ref model) = observed_model {
            write_meta(&tx, "embedding_model", model)?;
        } else if !embeddings_enabled || force_rebuild || policy_changed {
            delete_meta(&tx, "embedding_model")?;
        }
        write_meta(&tx, "active_source", &active_provider_label)?;
        if !embeddings_enabled
            || (total_chunks_prepared > 0 && total_chunks_embedded == total_chunks_prepared)
        {
            delete_meta(&tx, "fallback_reason")?;
        } else if let Some(ref reason) = last_embed_reason {
            write_meta(&tx, "fallback_reason", reason)?;
        }

        tx.commit()?;
        get_brain_index_status(&guard, config, watcher_running)
    })()?;

    Ok(BrainIndexSyncReport {
        files_scanned,
        files_updated,
        files_skipped,
        files_removed,
        chunks_indexed,
        vector_rebuilt,
        status,
    })
}

#[derive(Debug, Clone)]
struct ChunkRow {
    file_path: String,
    scope: BrainScope,
    heading: String,
    content: String,
    token_estimate: usize,
}

fn fetch_chunk_rows(
    conn: &rusqlite::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, ChunkRow>, DbError> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT id, file_path, scope, heading, content, token_estimate FROM brain_chunks WHERE id = ?1",
    )?;
    for &id in ids {
        if let Some(row) = stmt
            .query_row([id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    ChunkRow {
                        file_path: r.get(1)?,
                        scope: parse_scope_str(&r.get::<_, String>(2)?),
                        heading: r.get(3)?,
                        content: r.get(4)?,
                        token_estimate: r.get::<_, i64>(5)?.max(0) as usize,
                    },
                ))
            })
            .optional()?
        {
            map.insert(row.0, row.1);
        }
    }
    Ok(map)
}

/// Searches indexed Personal Brain chunks using `sqlite-vec` + `FTS5` RRF fusion.
pub async fn search_brain(
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    query: &str,
    scopes: Option<&[BrainScope]>,
    top_k_override: Option<usize>,
    local_only_override: bool,
) -> Result<Vec<BrainSearchHit>, NexusError> {
    let results = search_brain_with_contents(
        db,
        router,
        config,
        query,
        scopes,
        top_k_override,
        local_only_override,
    )
    .await?;
    Ok(results.into_iter().map(|r| r.hit).collect())
}

/// Hybrid search returning full chunk contents + token estimates for prompt injection.
pub async fn search_brain_with_contents(
    db: &Arc<Mutex<Database>>,
    router: &Router,
    config: &NexusConfig,
    query: &str,
    scopes: Option<&[BrainScope]>,
    top_k_override: Option<usize>,
    local_only_override: bool,
) -> Result<Vec<BrainSearchHitWithContent>, NexusError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let mut query_tokens: BTreeMap<_, _> = search_tokens(trimmed)
        .map(|token| (token.to_lowercase(), is_identifier(token)))
        .collect();
    // In natural-language questions, short glue words should not dilute
    // coverage of the longer terms. Keep them in short queries such as
    // "C compiler", and always keep literal identifiers.
    if query_tokens
        .keys()
        .filter(|word| word.chars().count() >= 4)
        .take(2)
        .count()
        == 2
    {
        query_tokens.retain(|word, exact| {
            *exact || has_unsegmented_script(word) || word.chars().count() >= 4
        });
    }
    let Some(fts_query) = brain_fts_query(&query_tokens) else {
        return Ok(Vec::new());
    };
    let exact_query = query_tokens.values().any(|&exact| exact);
    let short_query = query_tokens.len() == 1
        && query_tokens
            .first_key_value()
            .is_some_and(|(word, _)| SHORT_WORD.as_ref().is_some_and(|re| re.is_match(word)));
    let top_k = top_k_override.unwrap_or(config.memory.top_k).max(1);
    let candidate_limit = top_k.saturating_mul(6).clamp(30, i64::MAX as usize);
    let scope_filter: Option<HashSet<BrainScope>> = scopes
        .filter(|s| !s.is_empty())
        .map(|s| s.iter().copied().collect());

    let (expected_dim, stored_model) = {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let conn = guard.conn();
        let has_vec = table_exists(conn, "brain_chunks_vec")?
            && conn
                .query_row("SELECT EXISTS(SELECT 1 FROM brain_chunks_vec)", [], |r| {
                    r.get(0)
                })
                .map_err(DbError::from)?;
        let dim = read_meta(conn, "embedding_dim")?.and_then(|d| d.parse::<usize>().ok());
        let model = read_meta(conn, "embedding_model")?.filter(|s| !s.is_empty());
        if has_vec { (dim, model) } else { (None, None) }
    };

    let in_scope = |row: &ChunkRow| scope_filter.as_ref().is_none_or(|s| s.contains(&row.scope));

    let (mut fts_hits, mut rows_by_id) = (|| -> Result<_, DbError> {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let conn = guard.conn();
        let mut stmt = conn.prepare(
            "SELECT rowid, bm25(brain_chunks_fts) AS rank
             FROM brain_chunks_fts
             WHERE brain_chunks_fts MATCH ?1
             ORDER BY rank ASC, rowid ASC
             LIMIT ?2",
        )?;
        let candidates = stmt
            .query_map(params![fts_query, candidate_limit as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, f32>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(DbError::from)?;
        let ids: Vec<_> = candidates.iter().map(|(id, _)| *id).collect();
        let mut rows = fetch_chunk_rows(conn, &ids)?;
        let mut hit_scores: BTreeMap<i64, f32> = BTreeMap::new();
        for (id, bm25) in candidates {
            if let Some(row) = rows.get(&id).filter(|row| in_scope(row))
                && let Some(score) = keyword_quality(&query_tokens, row, bm25)
                && score >= config.memory.min_score
            {
                hit_scores
                    .entry(id)
                    .and_modify(|s| *s = s.max(score))
                    .or_insert(score);
            }
        }

        if has_unsegmented_script(trimmed) {
            let (trigram_query, short_terms) = build_trigram_fts5_query(&query_tokens);
            let mut trigram_ids = Vec::new();
            if let Some(tq) = trigram_query
                && table_exists(conn, "brain_chunks_fts_trigram")?
            {
                let mut tstmt = conn.prepare(
                    "SELECT rowid, bm25(brain_chunks_fts_trigram) AS rank
                     FROM brain_chunks_fts_trigram
                     WHERE brain_chunks_fts_trigram MATCH ?1
                     ORDER BY rank ASC, rowid ASC
                     LIMIT ?2",
                )?;
                let found = tstmt
                    .query_map(params![tq, candidate_limit as i64], |r| r.get::<_, i64>(0))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(DbError::from)?;
                trigram_ids.extend(found);
            }
            if !short_terms.is_empty() {
                let mut lstmt = conn.prepare(
                    "SELECT id FROM brain_chunks
                     WHERE lower(content) LIKE ?1 OR lower(heading) LIKE ?1
                     LIMIT ?2",
                )?;
                for term in short_terms {
                    let pattern = format!("%{term}%");
                    let found = lstmt
                        .query_map(params![pattern, candidate_limit as i64], |r| {
                            r.get::<_, i64>(0)
                        })?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(DbError::from)?;
                    trigram_ids.extend(found);
                }
            }
            let missing_ids: Vec<_> = trigram_ids
                .iter()
                .copied()
                .filter(|id| !rows.contains_key(id))
                .collect();
            if !missing_ids.is_empty() {
                rows.extend(fetch_chunk_rows(conn, &missing_ids)?);
            }
            for id in trigram_ids {
                if let Some(row) = rows.get(&id).filter(|row| in_scope(row))
                    && let Some(score) = unsegmented_keyword_quality(&query_tokens, row)
                    && score >= config.memory.min_score
                {
                    hit_scores
                        .entry(id)
                        .and_modify(|s| *s = s.max(score))
                        .or_insert(score);
                }
            }
        }

        let hits: Vec<_> = hit_scores.into_iter().collect();
        Ok((hits, rows))
    })()?;
    let local_only =
        router.is_local_only(local_only_override || config.privacy.is_local_only_enforced());
    let semantic_model = stored_model.as_deref().filter(|model| {
        config.memory.semantic_search_enabled
            && config.memory.embedding_provider != EmbeddingProvider::Disabled
            && expected_dim.is_some()
            && (!local_only || model.starts_with("ollama/"))
    });
    let query_embedding = if let Some(model) = semantic_model {
        router
            .embed_brain_query(trimmed, model, local_only)
            .await
            .filter(|vec| Some(vec.len()) == expected_dim)
    } else {
        None
    };

    let mut vec_hits = Vec::new();
    if let Some(qvec) = query_embedding {
        let min_cosine = config
            .memory
            .min_score
            .max(if short_query && fts_hits.is_empty() {
                MIN_SHORT_QUERY_COSINE_SIM
            } else {
                MIN_VECTOR_COSINE_SIM
            });
        (|| -> Result<(), DbError> {
            let guard = db.lock().unwrap_or_else(|e| e.into_inner());
            let conn = guard.conn();
            // The watcher may replace the index while the request is in flight.
            if !table_exists(conn, "brain_chunks_vec")?
                || read_meta(conn, "embedding_model")? != stored_model
                || read_meta(conn, "embedding_dim")?.and_then(|dim| dim.parse().ok())
                    != expected_dim
            {
                return Ok(());
            }
            let blob = embedding_to_le_bytes(&qvec);
            let mut stmt = conn.prepare(
                "SELECT chunk_id, distance
                 FROM brain_chunks_vec
                 WHERE embedding MATCH ?1 AND k = ?2",
            )?;
            let rows = stmt.query_map(params![blob, candidate_limit as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, f32>(1)?))
            })?;
            for row in rows {
                let (id, distance) = row?;
                let cosine = 1.0 - distance;
                if cosine.is_finite() && cosine >= min_cosine {
                    vec_hits.push((id, cosine.min(1.0)));
                }
            }
            let ids: Vec<_> = vec_hits.iter().map(|(id, _)| *id).collect();
            rows_by_id.extend(fetch_chunk_rows(conn, &ids)?);
            Ok(())
        })()?;
        vec_hits.retain(|(id, _)| {
            rows_by_id
                .get(id)
                .filter(|row| in_scope(row))
                .is_some_and(|row| {
                    if !exact_query {
                        return true;
                    }
                    let heading = row.heading.to_lowercase();
                    let content = row.content.to_lowercase();
                    let tokens: HashSet<_> = search_tokens(&heading)
                        .chain(search_tokens(&content))
                        .collect();
                    query_tokens
                        .iter()
                        .all(|(token, exact)| !exact || tokens.contains(token.as_str()))
                })
        });
    }

    // Weight reciprocal ranks by their underlying evidence. Rank affects
    // ordering only. Report cosine / lexical quality or their mean separately.
    let quality_order =
        |a: &(i64, f32), b: &(i64, f32)| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0));
    vec_hits.sort_by(quality_order);
    fts_hits.sort_by(quality_order);
    let mut candidates = BTreeMap::new();
    for (rank, (id, score)) in vec_hits.into_iter().enumerate() {
        let (vector, _, order) = candidates.entry(id).or_insert((None, None, 0.0));
        *vector = Some(score);
        *order += score / (RRF_K + rank as f32 + 1.0);
    }
    for (rank, (id, score)) in fts_hits.into_iter().enumerate() {
        let (_, keyword, order) = candidates.entry(id).or_insert((None, None, 0.0));
        *keyword = Some(score);
        *order += score / (RRF_K + rank as f32 + 1.0);
    }
    let mut ranked = Vec::new();
    for (id, (vector, keyword, order)) in candidates {
        let Some(row) = rows_by_id.get(&id) else {
            continue;
        };
        let (score, match_mode) = match (vector, keyword) {
            (Some(cosine), Some(lexical)) => ((cosine + lexical) / 2.0, BrainMatchMode::Hybrid),
            (Some(cosine), None) => (cosine, BrainMatchMode::Vector),
            (None, Some(lexical)) => (lexical, BrainMatchMode::Keyword),
            (None, None) => continue,
        };
        let content = sanitize_brain_text(&row.content);
        ranked.push((
            order,
            BrainSearchHitWithContent {
                hit: BrainSearchHit {
                    file_path: sanitize_brain_text(&row.file_path),
                    scope: row.scope,
                    heading: sanitize_brain_text(&row.heading),
                    snippet: make_snippet(&content, trimmed, 240),
                    score,
                    match_mode,
                },
                content,
                token_estimate: row.token_estimate.max(1),
            },
        ));
    }

    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

    let max_tokens = config.memory.max_context_tokens.max(1);
    let mut used_tokens = 0usize;
    let mut selected = Vec::new();
    for (_, item) in ranked {
        if selected.len() >= top_k {
            break;
        }
        if !selected.is_empty() && used_tokens + item.token_estimate > max_tokens {
            continue;
        }
        used_tokens += item.token_estimate;
        selected.push(item);
    }

    Ok(selected)
}

pub fn brain_root_has_markdown(root: &Path) -> bool {
    fn walk(root: &Path, dir: &Path) -> bool {
        super::safe_fs::entries(root, dir).is_ok_and(|entries| {
            entries.into_iter().any(|p| {
                super::safe_fs::check(root, &p).is_ok_and(|m| {
                    m.is_some_and(|m| {
                        if m.is_dir() {
                            walk(root, &p)
                        } else {
                            p.extension().is_some_and(|ext| ext == "md")
                        }
                    })
                })
            })
        })
    }
    walk(root, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{NexusConfig, ProviderConfig};
    use crate::providers::embeddings::clear_embedding_cache;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn openai_embed_config(base_url: &str) -> NexusConfig {
        let mut cfg = NexusConfig::default();
        cfg.memory.semantic_search_enabled = true;
        cfg.memory.embedding_provider = EmbeddingProvider::Openai;
        cfg.memory.embedding_model = Some("openai/text-embedding-3-small".into());
        cfg.memory.min_score = 0.25;
        cfg.providers.insert(
            "openai".into(),
            ProviderConfig {
                base_url: Some(base_url.to_string()),
                monthly_budget_usd: Some(20.0),
                ..Default::default()
            },
        );
        cfg
    }

    #[tokio::test]
    async fn spaceless_thai_and_cjk_search_without_embeddings() {
        let dir = tempfile::tempdir().unwrap();
        let brain = Brain::new(dir.path().join("brain"));
        brain
            .write(
                "personal/coffee.md",
                "# Preferences\nNEXUS-BRAIN-2026: ชอบกาแฟคั่วกลางไม่ใส่น้ำตาล",
            )
            .unwrap();
        brain
            .write("personal/tea.md", "# Tea\n我喜欢无糖绿茶。")
            .unwrap();
        let mut cfg = NexusConfig::default();
        cfg.memory.embedding_provider = EmbeddingProvider::Disabled;
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router =
            Router::with_http_client(test_http(), cfg.clone(), BTreeMap::new(), db.clone());
        let indexed = reindex_all_brain(&brain, &db, &router, &cfg, false)
            .await
            .unwrap();
        assert_eq!(indexed.status.vector_chunks, 0);

        for (query, path) in [
            ("กาแฟ", "personal/coffee.md"),
            ("ฉันชอบกาแฟแบบไหน", "personal/coffee.md"),
            ("绿茶", "personal/tea.md"),
        ] {
            let hits = search_brain(&db, &router, &cfg, query, None, None, false)
                .await
                .unwrap();
            assert_eq!(hits.len(), 1, "{query}: {hits:?}");
            assert_eq!(hits[0].file_path, path);
            assert_eq!(hits[0].match_mode, BrainMatchMode::Keyword);
        }
        for query in ["เครื่องดื่มที่ชอบ", "สวัสดี"] {
            let hits = search_brain(&db, &router, &cfg, query, None, None, false)
                .await
                .unwrap();
            assert!(hits.is_empty(), "{query}: {hits:?}");
        }
    }

    #[tokio::test]
    async fn brain_search_rejects_weak_cosine_with_and_without_cached_query() {
        clear_embedding_cache();
        let dir = tempfile::tempdir().unwrap();
        let brain = Brain::new(dir.path().join("brain"));
        brain.ensure_defaults().unwrap();
        brain
            .write(
                "projects/game-art-bible.md",
                "# Game Art Bible\n\n## Pixel Art Palette\nUse a crisp 16-colour pixel art palette with top-left lighting.\n",
            )
            .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .respond_with(|req: &wiremock::Request| {
                let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
                let input = body["input"].as_str().unwrap_or("").to_lowercase();
                // Even if an embedding endpoint returns a weakly correlated vector (~0.34 cosine),
                // the similarity cutoff must drop unrelated chunks.
                let vec = if input.contains("pixel") || input.contains("game art bible") {
                    vec![0.98, 0.20, 0.0]
                } else {
                    vec![0.15, 0.988, 0.0]
                };
                ResponseTemplate::new(200).set_body_json(json!({
                    "data": [{ "embedding": vec }],
                    "usage": { "prompt_tokens": 5 }
                }))
            })
            .mount(&server)
            .await;

        let cfg = openai_embed_config(&server.uri());
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let keys = std::collections::BTreeMap::from([("openai".into(), "test-key".into())]);
        let router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());

        reindex_all_brain(&brain, &db, &router, &cfg, false)
            .await
            .unwrap();

        let calls_before = server.received_requests().await.unwrap().len();
        let greeting_hits = search_brain(&db, &router, &cfg, "สวัสดี", None, Some(5), false)
            .await
            .unwrap();
        assert!(greeting_hits.is_empty(), "{greeting_hits:?}");
        assert_eq!(
            server.received_requests().await.unwrap().len(),
            calls_before + 1
        );

        // Low cosine is rejected even with a warm query-embedding cache.
        let cached_greeting = search_brain(&db, &router, &cfg, "สวัสดี", None, Some(5), false)
            .await
            .unwrap();
        assert!(cached_greeting.is_empty(), "{cached_greeting:?}");

        let art_hits = search_brain(
            &db,
            &router,
            &cfg,
            "pixel art palette",
            None,
            Some(5),
            false,
        )
        .await
        .unwrap();
        assert!(
            !art_hits.is_empty(),
            "expected matching game-art-bible.md chunks"
        );
        assert!(
            art_hits
                .iter()
                .all(|h| h.file_path == "projects/game-art-bible.md")
        );
    }

    #[tokio::test]
    async fn identifier_search_requires_literal_match_even_with_strong_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let brain = Brain::new(dir.path().join("brain"));
        brain.ensure_defaults().unwrap();
        brain
            .write(
                "personal/identifier.md",
                "# Reference\nCircuit-Panel-607 and unit_code_21\n",
            )
            .unwrap();
        brain
            .write(
                "projects/adjacent.md",
                "# Circuit Panel\nCircuit Panel 607 and unit code 21\n",
            )
            .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "embedding": [1.0, 0.0, 0.0] }],
                "usage": { "prompt_tokens": 5 }
            })))
            .mount(&server)
            .await;
        let cfg = openai_embed_config(&server.uri());
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let keys = BTreeMap::from([("openai".into(), "test-key".into())]);
        let router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());
        reindex_all_brain(&brain, &db, &router, &cfg, false)
            .await
            .unwrap();

        for query in ["circuit-panel-607", "UNIT_CODE_21"] {
            let hits = search_brain(&db, &router, &cfg, query, None, Some(5), false)
                .await
                .unwrap();
            assert_eq!(hits.len(), 1, "{hits:?}");
            assert_eq!(hits[0].file_path, "personal/identifier.md");
            assert_eq!(hits[0].match_mode, BrainMatchMode::Hybrid);
            assert!(hits[0].score < 0.8, "{hits:?}");
        }
        let hits = search_brain(
            &db,
            &router,
            &cfg,
            "circuit-panel-606",
            None,
            Some(5),
            false,
        )
        .await
        .unwrap();
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[tokio::test]
    async fn incremental_sync_backfills_unchanged_notes_after_embedding_failure() {
        let dir = tempfile::tempdir().unwrap();
        let brain = Brain::new(dir.path().join("brain"));
        brain.write("personal/coffee.md", "ชอบกาแฟคั่วกลาง").unwrap();
        let server = MockServer::start().await;
        let cfg = openai_embed_config(&server.uri());
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let keys = BTreeMap::from([("openai".into(), "test-key".into())]);
        let router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());

        let first = sync_brain_index(&brain, &db, &router, &cfg, true)
            .await
            .unwrap();
        assert_eq!(first.status.indexed_chunks, 1);
        assert_eq!(first.status.vector_chunks, 0);
        assert_eq!(first.status.active_source, "FTS5 fallback");

        // Age the retry timestamp without sleeping.
        {
            let guard = db.lock().unwrap();
            let retry_at = (now_unix() - EMBEDDING_RETRY_SECS).to_string();
            write_meta(guard.conn(), "last_synced_at", &retry_at).unwrap();
        }
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "embedding": [1.0, 0.0, 0.0] }],
                "usage": { "prompt_tokens": 5 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let recovered = sync_brain_index(&brain, &db, &router, &cfg, true)
            .await
            .unwrap();
        assert_eq!(recovered.files_updated, 1);
        assert_eq!(recovered.status.vector_chunks, 1);
        assert_eq!(recovered.status.active_source, "OpenAI");
        assert!(recovered.status.fallback_reason.is_none());
    }

    #[tokio::test]
    async fn embedding_lru_cache_avoids_duplicate_http_calls() {
        clear_embedding_cache();
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "embedding": [0.1, 0.9, 0.0] }],
                "usage": { "prompt_tokens": 4 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let cfg = openai_embed_config(&server.uri());
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let keys = std::collections::BTreeMap::from([("openai".into(), "test-key".into())]);
        let router = Router::with_http_client(test_http(), cfg, keys, db);

        let model = "openai/text-embedding-3-small";
        let first = router
            .embed_brain_query("cached pixel palette query", model, false)
            .await
            .unwrap();
        let second = router
            .embed_brain_query("  cached   pixel palette query ", model, false)
            .await
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}
