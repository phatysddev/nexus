#[cfg(test)]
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
    crate::config::ownership::validate(paths.root(), None)?;
    let cache_dir = paths.root().join("cache");
    let (_, removed_files, freed_bytes) = super::safe_fs::clear(&cache_dir, None)?;
    Ok(CacheClearResult {
        removed_files,
        freed_bytes,
    })
}

/// Deletes ONLY files inside the NEXUS XDG config directory after verifying
/// the exact confirmation phrase (`"DELETE NEXUS DATA"`), then recreates empty directories.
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
    crate::config::ownership::verify(root)
        .map_err(|e| format!("NEXUS ownership check failed: {e}"))?;
    let canon_root = root.canonicalize().map_err(|e| e.to_string())?;
    db.close_for_swap()
        .map_err(|e| format!("failed releasing SQLite handle: {e}"))?;

    let cleared = super::safe_fs::clear(&canon_root, Some(crate::config::ownership::MARKER));
    let (removed_entries, _, _) = match cleared {
        Ok(v) => v,
        Err(e) => {
            db.reopen_at(&paths.database_file())
                .map_err(|reopen| format!("Cleanup failed: {e}. Reopen failed: {reopen}"))?;
            return Err(e.to_string());
        }
    };
    Config::load(paths.clone()).map_err(|e| e.to_string())?;
    Brain::new(paths.brain_dir())
        .ensure_defaults()
        .map_err(|e| e.to_string())?;
    AgentRegistry::ensure_dir(&paths.agents_dir()).map_err(|e| e.to_string())?;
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
        Config::init(paths.clone()).unwrap();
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
        assert!(
            AgentRegistry::load_dir(&paths.agents_dir())
                .unwrap()
                .0
                .is_empty(),
            "reset must leave 0 agents"
        );
        assert!(
            Brain::new(paths.brain_dir()).list().unwrap().is_empty(),
            "reset must leave 0 brain docs"
        );
        assert!(
            external_repo.join("keep.rs").is_file(),
            "external repo must never be deleted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cache_never_follows_links() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("root"));
        let cache = paths.root().join("cache");
        fs::create_dir_all(&cache).unwrap();
        let out = dir.path().join("external");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("keep"), "ok").unwrap();
        std::os::unix::fs::symlink(&out, cache.join("link")).unwrap();
        clear_temporary_cache(&paths).unwrap();
        assert!(!cache.join("link").exists());
        assert_eq!(fs::read_to_string(out.join("keep")).unwrap(), "ok");
    }
    #[test]
    fn wipe_requires_real_owned_root() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let mut db = Database::open_in_memory().unwrap();
        let keep = dir.path().join("keep");
        fs::write(&keep, "safe").unwrap();
        let home = directories::BaseDirs::new().unwrap().home_dir().to_owned();
        for root in [
            dir.path(),
            home.as_path(),
            dir.path().ancestors().last().unwrap(),
        ] {
            assert!(
                delete_all_local_data(
                    &NexusPaths::from_root(root),
                    &mut db,
                    DELETE_ALL_CONFIRM_PHRASE
                )
                .is_err()
            );
        }
        Config::init(paths.clone()).unwrap();
        assert!(!paths.root().join(".nexus-root").exists());
        assert!(delete_all_local_data(&paths, &mut db, DELETE_ALL_CONFIRM_PHRASE).is_err());
        assert_eq!(fs::read_to_string(keep).unwrap(), "safe");
    }
}
