use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use super::sqlite::now_unix;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearResult {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

fn dir_size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    if !path.is_dir() {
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

fn collect_zip_entries(
    base: &Path,
    current: &Path,
    zip: &mut zip::ZipWriter<File>,
    options: SimpleFileOptions,
    count: &mut usize,
) -> std::io::Result<()> {
    if current.is_file() {
        let Ok(rel) = current.strip_prefix(base) else {
            return Ok(());
        };
        let rel_str = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/");
        // Never include auth.json or private key material in backups.
        if rel_str == "auth.json" || rel_str.ends_with("/auth.json") {
            return Ok(());
        }
        zip.start_file(rel_str, options)
            .map_err(std::io::Error::other)?;
        let bytes = fs::read(current)?;
        zip.write_all(&bytes)?;
        *count += 1;
        return Ok(());
    }
    if current.is_dir() {
        for entry in fs::read_dir(current)? {
            let p = entry?.path();
            collect_zip_entries(base, &p, zip, options, count)?;
        }
    }
    Ok(())
}

/// Zips `config.jsonc`, `brain/`, `agents/`, and `nexus.db` into
/// `<root>/backups/nexus-backup-<ts>.zip`, explicitly excluding `auth.json`.
pub fn create_backup_zip(paths: &NexusPaths) -> std::io::Result<BackupResult> {
    let root = paths.root();
    let backups_dir = root.join("backups");
    fs::create_dir_all(&backups_dir)?;

    let archive_path = backups_dir.join(format!("nexus-backup-{}.zip", now_unix()));
    let file = File::create(&archive_path)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut files_included = 0usize;

    for target in [
        paths.config_file(),
        paths.brain_dir(),
        paths.agents_dir(),
        paths.database_file(),
    ] {
        if target.exists() {
            collect_zip_entries(root, &target, &mut zip, options, &mut files_included)?;
        }
    }

    zip.finish().map_err(std::io::Error::other)?;
    let bytes = fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0);

    Ok(BackupResult {
        archive_path: archive_path.display().to_string(),
        bytes,
        files_included,
        excluded_auth_json: true,
    })
}

/// Removes temporary files under `<root>/cache` and `<root>/logs` without deleting user data.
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
    let mut stack = vec![cache_dir.clone()];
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
        fs::write(paths.database_file(), vec![1u8; 512]).unwrap();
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
