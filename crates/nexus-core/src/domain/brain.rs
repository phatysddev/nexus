/// Scope of a Personal Brain Markdown document (`Personal`, `Agents`, or `Projects`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrainScope {
    Personal,
    Agents,
    Projects,
}

impl BrainScope {
    pub fn dir_name(self) -> &'static str {
        match self {
            BrainScope::Personal => "personal",
            BrainScope::Agents => "agents",
            BrainScope::Projects => "projects",
        }
    }

    pub fn from_path(rel: &str) -> Self {
        if rel.starts_with("agents/") {
            BrainScope::Agents
        } else if rel.starts_with("projects/") {
            BrainScope::Projects
        } else {
            BrainScope::Personal
        }
    }
}

/// Summary of a brain document.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BrainDoc {
    /// Relative path using `/` separators (stable across platforms).
    pub path: String,
    /// First Markdown heading, or the file stem.
    pub title: String,
    /// Logical scope derived from the relative path.
    pub scope: BrainScope,
}

pub const PROFILE_DOC: &str = "profile.md";
pub const GAME_ART_BIBLE_DOC: &str = "projects/game-art-bible.md";

/// How a Personal Brain search hit was matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrainMatchMode {
    Hybrid,
    Vector,
    Keyword,
}

/// Ranked Personal Brain chunk returned by hybrid semantic/keyword search.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainSearchHit {
    pub file_path: String,
    pub scope: BrainScope,
    pub heading: String,
    pub snippet: String,
    pub score: f32,
    pub match_mode: BrainMatchMode,
}

pub type BrainCitation = BrainSearchHit;

/// Current state of the Personal Brain SQLite + `sqlite-vec` + FTS5 index.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainIndexStatus {
    pub indexed_files: usize,
    pub indexed_chunks: usize,
    pub vector_chunks: usize,
    pub semantic_search_enabled: bool,
    pub active_source: String,
    pub embedding_provider: String,
    pub embedding_model: Option<String>,
    pub embedding_dim: Option<usize>,
    pub last_synced_at: Option<i64>,
    pub watcher_running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<String>,
}

/// Summary returned after an incremental sync or full re-index.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainIndexSyncReport {
    pub files_scanned: usize,
    pub files_updated: usize,
    pub files_skipped: usize,
    pub files_removed: usize,
    pub chunks_indexed: usize,
    pub vector_rebuilt: bool,
    pub status: BrainIndexStatus,
}
