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
