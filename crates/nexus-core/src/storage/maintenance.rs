use std::fs;
#[cfg(test)]
use std::fs::File;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::NexusPaths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageBreakdown {
    pub config_dir: String,
    pub database_bytes: u64,
    pub knowledge_bytes: u64,
    pub artifacts_bytes: u64,
    pub logs_bytes: u64,
    pub cache_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResult {
    pub archive_path: String,
    pub bytes: u64,
    pub files_included: usize,
    pub excluded_auth_json: bool,
}

pub use super::cleanup::{CacheClearResult, clear_temporary_cache};

fn dir_size(path: &Path) -> u64 {
    let Ok(Some(m)) = super::safe_fs::check(path, path) else {
        return 0;
    };
    if m.is_file() {
        return m.len();
    }
    if !m.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in entries.flatten() {
        sum = sum.saturating_add(dir_size(&entry.path()));
    }
    sum
}

pub fn compute_storage_breakdown(paths: &NexusPaths) -> StorageBreakdown {
    let root = paths.root();
    let mut database_bytes = dir_size(&paths.database_file());
    for suffix in ["-wal", "-shm"] {
        let sidecar = root.join(format!("nexus.db{suffix}"));
        database_bytes = database_bytes.saturating_add(dir_size(&sidecar));
    }
    let knowledge_bytes = dir_size(&paths.brain_dir())
        .saturating_add(dir_size(&paths.agents_dir()))
        .saturating_add(dir_size(&paths.config_file()));
    let artifacts_bytes = dir_size(&paths.artifacts_dir());
    let logs_bytes = dir_size(&root.join("logs"));
    let cache_bytes = dir_size(&root.join("cache"));
    let total_bytes = database_bytes
        .saturating_add(knowledge_bytes)
        .saturating_add(artifacts_bytes)
        .saturating_add(logs_bytes)
        .saturating_add(cache_bytes);

    StorageBreakdown {
        config_dir: root.display().to_string(),
        database_bytes,
        knowledge_bytes,
        artifacts_bytes,
        logs_bytes,
        cache_bytes,
        total_bytes,
    }
}

/// Legacy entry point shares the verified WAL-aware implementation.
pub fn create_backup_zip(paths: &NexusPaths) -> std::io::Result<BackupResult> {
    let db =
        super::sqlite::Database::open(&paths.database_file()).map_err(std::io::Error::other)?;
    super::backup::create_verified_backup(paths, &db, None, &Default::default())
}

// `clear_temporary_cache` is re-exported from `super::cleanup`.

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use zip::ZipArchive;

    #[test]
    fn breakdown_backup_excludes_auth_json_and_clears_cache() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        fs::create_dir_all(paths.brain_dir()).unwrap();
        fs::create_dir_all(paths.agents_dir()).unwrap();
        fs::create_dir_all(paths.artifacts_dir()).unwrap();
        fs::create_dir_all(paths.root().join("cache")).unwrap();

        fs::write(paths.config_file(), "{}").unwrap();
        fs::write(paths.auth_file(), r#"{"openai":{"key":"sk-secret123456"}}"#).unwrap();
        fs::write(paths.brain_dir().join("profile.md"), "# Profile").unwrap();
        fs::write(paths.agents_dir().join("codex.md"), "---\n---\nPrompt").unwrap();
        crate::storage::sqlite::Database::open(&paths.database_file()).unwrap();
        fs::write(paths.root().join("cache/tmp.bin"), vec![2u8; 256]).unwrap();

        let breakdown = compute_storage_breakdown(&paths);
        assert!(breakdown.database_bytes >= 512);
        assert!(breakdown.knowledge_bytes > 0);
        assert_eq!(breakdown.cache_bytes, 256);

        let backup = create_backup_zip(&paths).unwrap();
        assert!(backup.excluded_auth_json);
        assert!(backup.files_included >= 4);

        let archive = ZipArchive::new(File::open(&backup.archive_path).unwrap()).unwrap();
        let names: Vec<_> = archive.file_names().collect();
        assert!(names.contains(&"config.jsonc"));
        assert!(names.contains(&"brain/profile.md"));
        assert!(!names.contains(&"auth.json"), "auth.json must be excluded");

        let cleared = clear_temporary_cache(&paths).unwrap();
        assert_eq!(cleared.removed_files, 1);
        assert_eq!(cleared.freed_bytes, 256);
        assert_eq!(compute_storage_breakdown(&paths).cache_bytes, 0);
    }
}
