use std::fs;

use serde::{Deserialize, Serialize};

use super::sqlite::Database;
use crate::config::{Config, NexusPaths};
use crate::storage::agent_store::AgentRegistry;
use crate::storage::brain_store::Brain;

pub const DELETE_ALL_CONFIRM_PHRASE: &str = "DELETE NEXUS DATA";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearResult {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLocalDataResult {
    pub removed_entries: usize,
    pub config_dir: String,
    pub reset_complete: bool,
}

/// Removes temporary files under `<root>/cache` without touching user data.
pub fn clear_temporary_cache(paths: &NexusPaths) -> std::io::Result<CacheClearResult> {
    let cache_dir = paths.root().join("cache");
    if !cache_dir.is_dir() {
        return Ok(CacheClearResult {
            removed_files: 0,
            freed_bytes: 0,
        });
    }
    let mut removed_files = 0usize;
    let mut freed_bytes = 0u64;
    let mut stack = vec![cache_dir];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let p = entry?.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                fs::remove_file(&p)?;
                removed_files += 1;
                freed_bytes = freed_bytes.saturating_add(size);
            }
        }
    }
    Ok(CacheClearResult {
        removed_files,
        freed_bytes,
    })
}

/// Deletes ONLY files inside the NEXUS XDG config directory after verifying
/// the exact confirmation phrase (`"DELETE NEXUS DATA"`), then re-seeds clean defaults.
pub fn delete_all_local_data(
    paths: &NexusPaths,
    db: &mut Database,
    confirm_phrase: &str,
) -> Result<DeleteLocalDataResult, String> {
    if confirm_phrase != DELETE_ALL_CONFIRM_PHRASE {
        return Err(format!(
            "confirmation phrase mismatch; type `{DELETE_ALL_CONFIRM_PHRASE}` exactly to proceed"
        ));
    }

    let root = paths.root();
    if !root.exists() {
        return Ok(DeleteLocalDataResult {
            removed_entries: 0,
            config_dir: root.display().to_string(),
            reset_complete: true,
        });
    }
    let canon_root = root
        .canonicalize()
        .map_err(|e| format!("failed resolving NEXUS config directory: {e}"))?;

    db.close_for_swap()
        .map_err(|e| format!("failed releasing SQLite handle: {e}"))?;

    let mut removed_entries = 0usize;
    let entries = fs::read_dir(&canon_root)
        .map_err(|e| format!("failed reading NEXUS config directory: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed reading directory entry: {e}"))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("failed reading metadata for `{}`: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            // Remove only the symlink itself — never follow into external project repos!
            fs::remove_file(&path)
                .map_err(|e| format!("failed removing symlink `{}`: {e}", path.display()))?;
            removed_entries += 1;
            continue;
        }
        let canon_child = path
            .canonicalize()
            .map_err(|e| format!("failed resolving `{}`: {e}", path.display()))?;
        if !canon_child.starts_with(&canon_root) || canon_child == canon_root {
            return Err(format!(
                "refusing to delete path outside NEXUS config directory: `{}`",
                path.display()
            ));
        }
        if meta.is_dir() {
            fs::remove_dir_all(&canon_child)
                .map_err(|e| format!("failed removing `{}`: {e}", canon_child.display()))?;
        } else {
            fs::remove_file(&canon_child)
                .map_err(|e| format!("failed removing `{}`: {e}", canon_child.display()))?;
        }
        removed_entries += 1;
    }

    // Re-initialize clean default state.
    let _ = Config::load(paths.clone());
    let _ = Brain::new(paths.brain_dir()).ensure_defaults();
    let _ = AgentRegistry::seed_defaults(&paths.agents_dir());
    db.reopen_at(&paths.database_file())
        .map_err(|e| format!("failed re-initializing database: {e}"))?;

    Ok(DeleteLocalDataResult {
        removed_entries,
        config_dir: canon_root.display().to_string(),
        reset_complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn delete_all_local_data_requires_exact_phrase_and_preserves_external_repos() {
        let dir = TempDir::new().unwrap();
        let xdg = dir.path().join("nexus-xdg");
        let external_repo = dir.path().join("external-repo");
        fs::create_dir_all(&xdg).unwrap();
        fs::create_dir_all(&external_repo).unwrap();
        fs::write(external_repo.join("keep.rs"), "fn main() {}").unwrap();

        let paths = NexusPaths::from_root(&xdg);
        let mut db = Database::open(&paths.database_file()).unwrap();
        fs::write(paths.config_file(), "{}").unwrap();
        fs::write(paths.auth_file(), r#"{"openai":{"key":"sk-wipe-test"}}"#).unwrap();

        #[cfg(unix)]
        {
            let link = xdg.join("linked-repo");
            let _ = std::os::unix::fs::symlink(&external_repo, link);
        }

        let err = delete_all_local_data(&paths, &mut db, "delete nexus data").unwrap_err();
        assert!(err.contains(DELETE_ALL_CONFIRM_PHRASE));
        assert!(paths.auth_file().exists());

        let res = delete_all_local_data(&paths, &mut db, DELETE_ALL_CONFIRM_PHRASE).unwrap();
        assert!(res.reset_complete);
        assert!(res.removed_entries >= 2);
        assert!(!paths.auth_file().exists());
        assert!(external_repo.join("keep.rs").is_file(), "external repo must never be deleted");
    }
}
