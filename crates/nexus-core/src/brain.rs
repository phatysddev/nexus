//! Personal Brain: human-readable Markdown memory under `<config>/brain/`.
//!
//! Documents are addressed by a relative, `/`-separated path such as
//! `profile.md` or `projects/game-art-bible.md`. Paths escaping the brain
//! directory are rejected.

use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum BrainError {
    #[error("invalid brain path `{0}`: must be a relative `.md` path inside the brain directory")]
    InvalidPath(String),
    #[error("brain document not found: {0}")]
    NotFound(String),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, BrainError>;

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> BrainError + '_ {
    move |source| BrainError::Io {
        path: path.to_path_buf(),
        source,
    }
}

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

const DEFAULT_PROFILE: &str = "# Profile\n\n\
- Name:\n- Role:\n- Preferences:\n- Current goals:\n";

const DEFAULT_ART_BIBLE: &str = "# Game Art Bible\n\n\
## Visual Style\n- Pixel art, 32x32 base sprites, limited 16-colour palette.\n- Clean 1px outlines, top-left light source, no anti-aliasing.\n\n\
## Palette\n- Primary: deep indigo, warm gold, moss green.\n\n\
## Characters\n<!-- NEXUS appends new character specs below. -->\n";

#[derive(Debug, Clone)]
pub struct Brain {
    root: PathBuf,
}

impl Brain {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Validates a relative doc path and maps it into the brain directory.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let invalid = || BrainError::InvalidPath(rel.to_string());
        let p = Path::new(rel);
        if rel.is_empty() || p.extension().and_then(|e| e.to_str()) != Some("md") {
            return Err(invalid());
        }
        let mut out = self.root.clone();
        for c in p.components() {
            match c {
                Component::Normal(seg) => out.push(seg),
                _ => return Err(invalid()), // `..`, `/`, `C:\`, `.`
            }
        }
        Ok(out)
    }

    /// Creates the brain dir, scope directories (`personal/`, `agents/`, `projects/`),
    /// and default `profile.md` and game art bible (never overwrites).
    pub fn ensure_defaults(&self) -> Result<()> {
        fs::create_dir_all(&self.root).map_err(io_err(&self.root))?;
        for scope in [BrainScope::Personal, BrainScope::Agents, BrainScope::Projects] {
            let dir = self.root.join(scope.dir_name());
            fs::create_dir_all(&dir).map_err(io_err(&dir))?;
        }
        for (rel, body) in [
            (PROFILE_DOC, DEFAULT_PROFILE),
            (GAME_ART_BIBLE_DOC, DEFAULT_ART_BIBLE),
        ] {
            let path = self.resolve(rel)?;
            if !path.exists() {
                self.write(rel, body)?;
            }
        }
        Ok(())
    }

    /// Builds a scope-prefixed relative path (e.g. `agents/helper.md`).
    pub fn scoped_path(scope: BrainScope, name: &str) -> String {
        let prefix = format!("{}/", scope.dir_name());
        if name.starts_with(&prefix) {
            name.to_string()
        } else {
            format!("{prefix}{name}")
        }
    }

    pub fn write_scoped(&self, scope: BrainScope, name: &str, content: &str) -> Result<String> {
        let rel = Self::scoped_path(scope, name);
        self.write(&rel, content)?;
        Ok(rel)
    }

    pub fn read_scoped(&self, scope: BrainScope, name: &str) -> Result<String> {
        let rel = Self::scoped_path(scope, name);
        self.read(&rel)
    }

    pub fn list_by_scope(&self, scope: BrainScope) -> Result<Vec<BrainDoc>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|d| d.scope == scope)
            .collect())
    }

    pub fn delete(&self, rel: &str) -> Result<()> {
        let path = self.resolve(rel)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(BrainError::NotFound(rel.into()))
            }
            Err(e) => Err(io_err(&path)(e)),
        }
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.resolve(rel).map(|p| p.is_file()).unwrap_or(false)
    }

    pub fn read(&self, rel: &str) -> Result<String> {
        let path = self.resolve(rel)?;
        match fs::read_to_string(&path) {
            Ok(s) => Ok(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(BrainError::NotFound(rel.into()))
            }
            Err(e) => Err(io_err(&path)(e)),
        }
    }

    pub fn write(&self, rel: &str, content: &str) -> Result<()> {
        let path = self.resolve(rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_err(parent))?;
        }
        fs::write(&path, content).map_err(io_err(&path))
    }

    /// Appends a block (separated by a blank line), creating the doc if needed.
    pub fn append(&self, rel: &str, block: &str) -> Result<()> {
        let path = self.resolve(rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io_err(parent))?;
        }
        let needs_sep = fs::read_to_string(&path)
            .map(|s| !s.is_empty() && !s.ends_with("\n\n"))
            .unwrap_or(false);
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(io_err(&path))?;
        let mut text = String::new();
        if needs_sep {
            text.push('\n');
        }
        text.push_str(block.trim_end());
        text.push('\n');
        f.write_all(text.as_bytes()).map_err(io_err(&path))
    }

    /// Lists all Markdown docs recursively, sorted by path.
    pub fn list(&self) -> Result<Vec<BrainDoc>> {
        let mut docs = Vec::new();
        if self.root.is_dir() {
            self.walk(&self.root, &mut docs)?;
        }
        docs.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(docs)
    }

    fn walk(&self, dir: &Path, out: &mut Vec<BrainDoc>) -> Result<()> {
        for entry in fs::read_dir(dir).map_err(io_err(dir))? {
            let path = entry.map_err(io_err(dir))?.path();
            if path.is_dir() {
                self.walk(&path, out)?;
            } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
                let Ok(rel) = path.strip_prefix(&self.root) else {
                    continue;
                };
                let rel = rel
                    .components()
                    .filter_map(|c| c.as_os_str().to_str())
                    .collect::<Vec<_>>()
                    .join("/");
                let content = fs::read_to_string(&path).map_err(io_err(&path))?;
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string();
                let scope = BrainScope::from_path(&rel);
                out.push(BrainDoc {
                    path: rel,
                    title: extract_title(&content).unwrap_or(stem),
                    scope,
                });
            }
        }
        Ok(())
    }

    /// Concatenates the given docs into a context block for LLM prompts.
    /// Missing docs are skipped (logged), invalid paths are errors.
    pub fn context_for(&self, docs: &[String]) -> Result<String> {
        let mut out = String::new();
        for rel in docs {
            match self.read(rel) {
                Ok(body) => {
                    out.push_str(&format!(
                        "<brain path=\"{rel}\">\n{}\n</brain>\n",
                        body.trim()
                    ));
                }
                Err(BrainError::NotFound(_)) => {
                    tracing::warn!(doc = %rel, "brain doc referenced but missing")
                }
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }
}

fn extract_title(md: &str) -> Option<String> {
    md.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn brain() -> (TempDir, Brain) {
        let d = TempDir::new().unwrap();
        let b = Brain::new(d.path().join("brain"));
        (d, b)
    }

    #[test]
    fn defaults_are_seeded_and_not_overwritten() {
        let (_d, b) = brain();
        b.ensure_defaults().unwrap();
        assert!(b.read(GAME_ART_BIBLE_DOC).unwrap().contains("Pixel art"));
        b.write(PROFILE_DOC, "# Me\n").unwrap();
        b.ensure_defaults().unwrap();
        assert_eq!(b.read(PROFILE_DOC).unwrap(), "# Me\n");
    }

    #[test]
    fn list_returns_nested_docs_with_titles() {
        let (_d, b) = brain();
        b.ensure_defaults().unwrap();
        b.write("notes/untitled.md", "no heading").unwrap();
        let docs = b.list().unwrap();
        let paths: Vec<_> = docs.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "notes/untitled.md",
                "profile.md",
                "projects/game-art-bible.md"
            ]
        );
        assert_eq!(docs[0].title, "untitled");
        assert_eq!(docs[2].title, "Game Art Bible");
    }

    #[test]
    fn rejects_path_traversal_and_non_markdown() {
        let (_d, b) = brain();
        for bad in [
            "../secret.md",
            "/etc/passwd.md",
            "a/../../x.md",
            "notes.txt",
            "",
            "./x.md",
        ] {
            assert!(
                matches!(b.resolve(bad), Err(BrainError::InvalidPath(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn append_adds_separated_blocks() {
        let (_d, b) = brain();
        b.write("log.md", "# Log\nfirst").unwrap();
        b.append("log.md", "second\n\n").unwrap();
        assert_eq!(b.read("log.md").unwrap(), "# Log\nfirst\nsecond\n");
        b.append("new/doc.md", "hello").unwrap();
        assert_eq!(b.read("new/doc.md").unwrap(), "hello\n");
    }

    #[test]
    fn missing_doc_is_not_found() {
        let (_d, b) = brain();
        assert!(matches!(b.read("nope.md"), Err(BrainError::NotFound(_))));
    }

    #[test]
    fn context_skips_missing_docs() {
        let (_d, b) = brain();
        b.ensure_defaults().unwrap();
        let ctx = b
            .context_for(&[GAME_ART_BIBLE_DOC.into(), "missing.md".into()])
            .unwrap();
        assert!(ctx.starts_with("<brain path=\"projects/game-art-bible.md\">"));
        assert!(!ctx.contains("missing.md"));
        assert!(b.context_for(&["../x.md".into()]).is_err());
    }

    #[test]
    fn ensure_defaults_creates_scope_directories() {
        let (_d, b) = brain();
        b.ensure_defaults().unwrap();
        for scope in [BrainScope::Personal, BrainScope::Agents, BrainScope::Projects] {
            assert!(
                b.root().join(scope.dir_name()).is_dir(),
                "missing scope dir {}",
                scope.dir_name()
            );
        }
    }

    #[test]
    fn scoped_write_read_list_and_delete() {
        let (_d, b) = brain();
        b.ensure_defaults().unwrap();

        let p_rel = b
            .write_scoped(BrainScope::Personal, "prefs.md", "# Prefs\nDark mode")
            .unwrap();
        let a_rel = b
            .write_scoped(BrainScope::Agents, "pixel.md", "# Pixel\n16-bit")
            .unwrap();
        let j_rel = b
            .write_scoped(BrainScope::Projects, "projects/nexus.md", "# Nexus\nOS")
            .unwrap();

        assert_eq!(p_rel, "personal/prefs.md");
        assert_eq!(a_rel, "agents/pixel.md");
        assert_eq!(j_rel, "projects/nexus.md");

        assert_eq!(
            b.read_scoped(BrainScope::Personal, "prefs.md").unwrap(),
            "# Prefs\nDark mode"
        );
        assert_eq!(
            b.read_scoped(BrainScope::Agents, "pixel.md").unwrap(),
            "# Pixel\n16-bit"
        );

        let personal = b.list_by_scope(BrainScope::Personal).unwrap();
        assert_eq!(
            personal.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
            ["personal/prefs.md", "profile.md"]
        );

        let agents = b.list_by_scope(BrainScope::Agents).unwrap();
        assert_eq!(
            agents.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
            ["agents/pixel.md"]
        );

        let projects = b.list_by_scope(BrainScope::Projects).unwrap();
        assert_eq!(
            projects.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
            ["projects/game-art-bible.md", "projects/nexus.md"]
        );

        assert!(matches!(
            b.write_scoped(BrainScope::Personal, "../escape.md", "bad"),
            Err(BrainError::InvalidPath(_))
        ));

        b.delete(&a_rel).unwrap();
        assert!(!b.exists(&a_rel));
        assert!(matches!(b.delete(&a_rel), Err(BrainError::NotFound(_))));
    }
}
