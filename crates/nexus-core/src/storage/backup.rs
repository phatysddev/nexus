use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

use super::audit_repo::export_audit_log;
use super::maintenance::BackupResult;
use super::sqlite::{Database, now_unix};
use crate::config::{BackupConfig, NexusPaths};
use crate::domain::approval::AuditLogQuery;
use crate::redact::redact;

const MANIFEST_NAME: &str = "manifest.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifestFile {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub nexus_version: String,
    pub created_at: String,
    pub files: Vec<BackupManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub archive_path: String,
    pub filename: String,
    pub created_at: String,
    pub nexus_version: Option<String>,
    pub bytes: u64,
    pub files_included: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInspection {
    pub archive_path: String,
    pub nexus_version: String,
    pub created_at: String,
    pub total_bytes: u64,
    pub files: Vec<BackupManifestFile>,
    pub valid_checksums: bool,
    pub excludes_auth_json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub archive_path: String,
    pub files_restored: usize,
    pub safety_snapshot_path: String,
    pub preserved_auth_json: bool,
    pub reindexed_chunks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPersonalDataResult {
    pub archive_path: String,
    pub bytes: u64,
    pub files_included: usize,
}

pub fn resolve_backups_dir(paths: &NexusPaths, backup_cfg: &BackupConfig) -> PathBuf {
    if let Some(raw) = backup_cfg
        .directory
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        PathBuf::from(raw)
    } else {
        paths.root().join("backups")
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn is_excluded_rel_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower == "auth.json"
        || lower.ends_with("/auth.json")
        || lower.starts_with("worktrees/")
        || lower == "worktrees"
        || lower.starts_with("cache/")
        || lower == "cache"
        || lower.starts_with("logs/")
        || lower == "logs"
        || lower.starts_with("backups/")
        || lower == "backups"
}

fn validate_archive_entry_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err("archive contains an empty or NUL path".into());
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains('\\') {
        return Err(format!("unsafe path in archive rejected: `{raw}`"));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(format!("absolute path in archive rejected: `{raw}`"));
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("path traversal in archive rejected: `{raw}`"));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!("invalid path in archive: `{raw}`"));
    }
    Ok(clean)
}

fn is_zip_symlink(unix_mode: Option<u32>) -> bool {
    unix_mode.is_some_and(|m| (m & 0o170000) == 0o120000)
}

fn write_dir_entries(
    base: &Path,
    current: &Path,
    zip: &mut zip::ZipWriter<File>,
    options: SimpleFileOptions,
    manifest_files: &mut Vec<BackupManifestFile>,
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
        if rel_str.is_empty() || is_excluded_rel_path(&rel_str) {
            return Ok(());
        }
        let bytes = fs::read(current)?;
        zip.start_file(rel_str.clone(), options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&bytes)?;
        manifest_files.push(BackupManifestFile {
            path: rel_str,
            size_bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
        return Ok(());
    }
    if current.is_dir() {
        let mut entries = fs::read_dir(current)?
            .collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            write_dir_entries(base, &entry.path(), zip, options, manifest_files)?;
        }
    }
    Ok(())
}

fn build_backup_archive(
    paths: &NexusPaths,
    db: &Database,
    archive_path: &Path,
) -> std::io::Result<BackupResult> {
    if let Some(parent) = archive_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_archive = archive_path.with_extension("zip.tmp");
    let tmp_db = archive_path.with_extension("db.snapshot.tmp");

    let file = File::create(&tmp_archive)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut manifest_files: Vec<BackupManifestFile> = Vec::new();

    // 1. config.jsonc, brain/, agents/
    for target in [paths.config_file(), paths.brain_dir(), paths.agents_dir()] {
        if target.exists() {
            write_dir_entries(paths.root(), &target, &mut zip, options, &mut manifest_files)?;
        }
    }

    // 2. Consistent SQLite online backup snapshot (captures WAL cleanly)
    let snap_ok = db.backup_to_path(&tmp_db).is_ok();
    if snap_ok && tmp_db.is_file() {
        let db_bytes = fs::read(&tmp_db)?;
        let _ = fs::remove_file(&tmp_db);
        zip.start_file("nexus.db", options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&db_bytes)?;
        manifest_files.push(BackupManifestFile {
            path: "nexus.db".into(),
            size_bytes: db_bytes.len() as u64,
            sha256: sha256_hex(&db_bytes),
        });
    } else if paths.database_file().is_file() {
        let _ = fs::remove_file(&tmp_db);
        let db_bytes = fs::read(paths.database_file())?;
        zip.start_file("nexus.db", options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&db_bytes)?;
        manifest_files.push(BackupManifestFile {
            path: "nexus.db".into(),
            size_bytes: db_bytes.len() as u64,
            sha256: sha256_hex(&db_bytes),
        });
    }

    // 3. Manifest with SHA-256 checksums
    let manifest = BackupManifest {
        nexus_version: crate::VERSION.to_string(),
        created_at: Utc::now().to_rfc3339(),
        files: manifest_files,
    };
    let files_included = manifest.files.len();
    let manifest_json = serde_json::to_vec_pretty(&manifest).map_err(std::io::Error::other)?;
    zip.start_file(MANIFEST_NAME, options)
        .map_err(std::io::Error::other)?;
    zip.write_all(&manifest_json)?;
    zip.finish().map_err(std::io::Error::other)?;

    fs::rename(&tmp_archive, archive_path)?;
    let bytes = fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0);

    Ok(BackupResult {
        archive_path: archive_path.display().to_string(),
        bytes,
        files_included,
        excluded_auth_json: true,
    })
}

/// Creates a verified local backup archive including `manifest.json` SHA-256 checksums
/// and explicitly excluding `auth.json`, `worktrees/`, and `cache/`.
pub fn create_verified_backup(
    paths: &NexusPaths,
    db: &Database,
    dest_override: Option<&Path>,
    backup_cfg: &BackupConfig,
) -> std::io::Result<BackupResult> {
    let backups_dir = resolve_backups_dir(paths, backup_cfg);
    fs::create_dir_all(&backups_dir)?;

    let archive_path = match dest_override {
        Some(p) => p.to_path_buf(),
        None => {
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            let unix = now_unix();
            let mut candidate = backups_dir.join(format!("nexus-backup-{stamp}-{unix}.zip"));
            let mut idx = 1usize;
            while candidate.exists() {
                candidate = backups_dir.join(format!("nexus-backup-{stamp}-{unix}-{idx}.zip"));
                idx += 1;
            }
            candidate
        }
    };

    build_backup_archive(paths, db, &archive_path)
}

/// Removes oldest `nexus-backup-*.zip` archives beyond `retention_count`.
pub fn prune_old_backups(backups_dir: &Path, retention_count: u8) -> std::io::Result<usize> {
    if !backups_dir.is_dir() {
        return Ok(0);
    }
    let keep = retention_count.clamp(1, 30) as usize;
    let mut archives: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(backups_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_file() && name.starts_with("nexus-backup-") && name.ends_with(".zip") {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            archives.push((mtime, name, path));
        }
    }
    archives.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    let mut removed = 0usize;
    for (_, _, path) in archives.into_iter().skip(keep) {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Lists available `.zip` backup archives inside the configured backups directory.
pub fn list_backups(paths: &NexusPaths, backup_cfg: &BackupConfig) -> std::io::Result<Vec<BackupInfo>> {
    let backups_dir = resolve_backups_dir(paths, backup_cfg);
    if !backups_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&backups_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().into_owned();
        if !filename.ends_with(".zip") {
            continue;
        }
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let mut created_at = String::new();
        let mut nexus_version = None;
        let mut files_included = 0usize;

        if let Ok(file) = File::open(&path)
            && let Ok(mut zip) = ZipArchive::new(file)
        {
            if let Ok(mut mf) = zip.by_name(MANIFEST_NAME) {
                let mut raw = String::new();
                if mf.read_to_string(&mut raw).is_ok()
                    && let Ok(manifest) = serde_json::from_str::<BackupManifest>(&raw)
                {
                    created_at = manifest.created_at;
                    nexus_version = Some(manifest.nexus_version);
                    files_included = manifest.files.len();
                }
            } else {
                files_included = zip.len();
            }
        }
        if created_at.is_empty() {
            let secs = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or_else(now_unix);
            created_at = chrono::DateTime::<Utc>::from_timestamp(secs, 0)
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| Utc::now().to_rfc3339());
        }
        items.push(BackupInfo {
            archive_path: path.display().to_string(),
            filename,
            created_at,
            nexus_version,
            bytes,
            files_included,
        });
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.filename.cmp(&a.filename)));
    Ok(items)
}

/// Validates archive safety (no Zip Slip, no symlinks, no `auth.json`) and verifies
/// `manifest.json` SHA-256 checksums for every file before restoring.
pub fn inspect_backup(archive_path: &Path) -> Result<BackupInspection, String> {
    let file = File::open(archive_path)
        .map_err(|e| format!("failed opening backup `{}`: {e}", archive_path.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("invalid backup zip: {e}"))?;

    let mut manifest: Option<BackupManifest> = None;
    let mut total_bytes = 0u64;
    let mut seen_hashes = std::collections::BTreeMap::<String, (u64, String)>::new();

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("failed reading archive entry {i}: {e}"))?;
        if is_zip_symlink(entry.unix_mode()) {
            return Err(format!("symlink entry rejected in archive: `{}`", entry.name()));
        }
        let raw_name = entry.name().to_string();
        if entry.is_dir() {
            let _ = validate_archive_entry_path(&raw_name)?;
            continue;
        }
        let clean = validate_archive_entry_path(&raw_name)?;
        let clean_str = clean
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/");
        if clean_str == "auth.json" || clean_str.ends_with("/auth.json") {
            return Err("backup archive unexpectedly contains auth.json — rejected for security".into());
        }

        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed reading `{clean_str}` from archive: {e}"))?;

        if clean_str == MANIFEST_NAME {
            let parsed: BackupManifest = serde_json::from_slice(&buf)
                .map_err(|e| format!("invalid manifest.json in backup: {e}"))?;
            manifest = Some(parsed);
        } else {
            total_bytes = total_bytes.saturating_add(buf.len() as u64);
            seen_hashes.insert(clean_str, (buf.len() as u64, sha256_hex(&buf)));
        }
    }

    let manifest = manifest.ok_or_else(|| "backup archive is missing manifest.json".to_string())?;
    for f in &manifest.files {
        let clean = validate_archive_entry_path(&f.path)?;
        let key = clean
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/");
        let Some((actual_size, actual_hash)) = seen_hashes.get(&key) else {
            return Err(format!("manifest file missing from archive: `{}`", f.path));
        };
        if *actual_size != f.size_bytes || !actual_hash.eq_ignore_ascii_case(&f.sha256) {
            return Err(format!("SHA-256 checksum mismatch for `{}`", f.path));
        }
    }

    Ok(BackupInspection {
        archive_path: archive_path.display().to_string(),
        nexus_version: manifest.nexus_version,
        created_at: manifest.created_at,
        total_bytes,
        files: manifest.files,
        valid_checksums: true,
        excludes_auth_json: true,
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

fn apply_staged_restore(staging: &Path, root: &Path) -> Result<usize, String> {
    let mut restored = 0usize;
    let staged_cfg = staging.join("config.jsonc");
    if staged_cfg.is_file() {
        fs::copy(&staged_cfg, root.join("config.jsonc"))
            .map_err(|e| format!("failed restoring config.jsonc: {e}"))?;
        restored += 1;
    }

    for dir_name in ["brain", "agents"] {
        let staged_dir = staging.join(dir_name);
        if staged_dir.is_dir() {
            let live_dir = root.join(dir_name);
            if live_dir.exists() {
                fs::remove_dir_all(&live_dir)
                    .map_err(|e| format!("failed replacing {dir_name}/: {e}"))?;
            }
            copy_dir_recursive(&staged_dir, &live_dir)
                .map_err(|e| format!("failed restoring {dir_name}/: {e}"))?;
            restored += 1;
        }
    }

    let staged_db = staging.join("nexus.db");
    if staged_db.is_file() {
        for suffix in ["-wal", "-shm"] {
            let sidecar = root.join(format!("nexus.db{suffix}"));
            if sidecar.exists() {
                let _ = fs::remove_file(sidecar);
            }
        }
        fs::copy(&staged_db, root.join("nexus.db"))
            .map_err(|e| format!("failed restoring nexus.db: {e}"))?;
        restored += 1;
    }

    Ok(restored)
}

fn extract_verified_to_staging(archive_path: &Path, staging: &Path) -> Result<usize, String> {
    fs::create_dir_all(staging)
        .map_err(|e| format!("failed creating restore staging dir: {e}"))?;
    let canon_staging = staging
        .canonicalize()
        .map_err(|e| format!("failed resolving staging dir: {e}"))?;
    let file = File::open(archive_path)
        .map_err(|e| format!("failed opening archive: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("invalid archive: {e}"))?;

    let mut count = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("failed reading entry {i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        if is_zip_symlink(entry.unix_mode()) {
            return Err(format!("symlink entry rejected: `{}`", entry.name()));
        }
        let rel = validate_archive_entry_path(entry.name())?;
        let rel_str = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/");
        if rel_str == MANIFEST_NAME || rel_str == "auth.json" || rel_str.ends_with("/auth.json") {
            continue;
        }
        let out_path = canon_staging.join(&rel);
        if !out_path.starts_with(&canon_staging) {
            return Err(format!("path escape rejected: `{}`", entry.name()));
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("failed creating dir: {e}"))?;
        }
        let mut out_file = File::create(&out_path)
            .map_err(|e| format!("failed writing staged file: {e}"))?;
        std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| format!("failed extracting `{rel_str}`: {e}"))?;
        count += 1;
    }
    Ok(count)
}

#[cfg(unix)]
fn enforce_0600_if_exists(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if path.is_file() {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
}

#[cfg(not(unix))]
fn enforce_0600_if_exists(_path: &Path) {}

/// Safely restores a verified backup archive while keeping existing `auth.json` untouched
/// and saving a pre-restore safety snapshot for rollback on failure.
pub fn restore_backup(
    paths: &NexusPaths,
    db: &mut Database,
    backup_cfg: &BackupConfig,
    archive_path: &Path,
) -> Result<RestoreResult, String> {
    let _inspection = inspect_backup(archive_path)?;

    let backups_dir = resolve_backups_dir(paths, backup_cfg);
    fs::create_dir_all(&backups_dir)
        .map_err(|e| format!("failed creating backups directory: {e}"))?;
    let safety_path = backups_dir.join(format!("nexus-pre-restore-{}.zip", now_unix()));
    let safety = build_backup_archive(paths, db, &safety_path)
        .map_err(|e| format!("failed creating pre-restore safety snapshot: {e}"))?;

    let staging = paths.root().join(format!(".restore-staging-{}", now_unix()));
    let files_restored = match extract_verified_to_staging(archive_path, &staging) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    let preserved_auth_json = paths.auth_file().is_file();
    let _ = db.close_for_swap();

    if let Err(err) = apply_staged_restore(&staging, paths.root()) {
        // Attempt rollback from safety snapshot.
        let rollback_staging = paths.root().join(format!(".restore-rollback-{}", now_unix()));
        if extract_verified_to_staging(Path::new(&safety.archive_path), &rollback_staging).is_ok() {
            let _ = apply_staged_restore(&rollback_staging, paths.root());
        }
        let _ = fs::remove_dir_all(&rollback_staging);
        let _ = fs::remove_dir_all(&staging);
        let _ = db.reopen_at(&paths.database_file());
        return Err(format!("restore failed and rolled back from safety snapshot: {err}"));
    }

    let _ = fs::remove_dir_all(&staging);
    enforce_0600_if_exists(&paths.auth_file());
    db.reopen_at(&paths.database_file())
        .map_err(|e| format!("failed reopening restored database: {e}"))?;

    Ok(RestoreResult {
        archive_path: archive_path.display().to_string(),
        files_restored,
        safety_snapshot_path: safety.archive_path,
        preserved_auth_json,
        reindexed_chunks: 0,
    })
}

/// Exports portable, human-readable user data (Markdown Brain, Agents, Projects,
/// Tasks, Sprints, and redacted Audit Log) with zero credentials.
pub fn export_personal_data(
    paths: &NexusPaths,
    db: &Database,
    dest_path: &Path,
) -> Result<ExportPersonalDataResult, String> {
    if let Some(parent) = dest_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("failed creating export directory: {e}"))?;
    }
    let tmp_path = dest_path.with_extension("zip.tmp");
    let file = File::create(&tmp_path).map_err(|e| format!("failed creating export archive: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut dummy_manifest = Vec::new();
    let mut files_included = 0usize;

    let readme = format!(
        "NEXUS v{} Personal Data Export\nCreated: {}\n\nContains Markdown Personal Brain, Agent definitions, Projects, Tasks, Sprints, and redacted Audit Log.\nCredentials (auth.json) are explicitly excluded.\n",
        crate::VERSION,
        Utc::now().to_rfc3339()
    );
    zip.start_file("README.txt", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(readme.as_bytes()).map_err(|e| e.to_string())?;
    files_included += 1;

    for target in [paths.brain_dir(), paths.agents_dir()] {
        if target.exists() {
            write_dir_entries(paths.root(), &target, &mut zip, options, &mut dummy_manifest)
                .map_err(|e| e.to_string())?;
        }
    }
    files_included += dummy_manifest.len();

    let projects_json = redact(
        &serde_json::to_string_pretty(&db.list_projects().map_err(|e| e.to_string())?)
            .unwrap_or_else(|_| "[]".into()),
    )
    .into_owned();
    let tasks_json = redact(
        &serde_json::to_string_pretty(&db.list_tasks().map_err(|e| e.to_string())?)
            .unwrap_or_else(|_| "[]".into()),
    )
    .into_owned();
    let sprints_json = redact(
        &serde_json::to_string_pretty(&db.list_sprints(None).map_err(|e| e.to_string())?)
            .unwrap_or_else(|_| "[]".into()),
    )
    .into_owned();
    let audit_json = export_audit_log(db, &AuditLogQuery { limit: Some(10_000), ..Default::default() }, "json")
        .map_err(|e| e.to_string())?;

    for (name, body) in [
        ("projects.json", projects_json),
        ("tasks.json", tasks_json),
        ("sprints.json", sprints_json),
        ("audit_log.json", audit_json),
    ] {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        files_included += 1;
    }

    zip.finish().map_err(|e| e.to_string())?;
    fs::rename(&tmp_path, dest_path).map_err(|e| e.to_string())?;
    let bytes = fs::metadata(dest_path).map(|m| m.len()).unwrap_or(0);

    Ok(ExportPersonalDataResult {
        archive_path: dest_path.display().to_string(),
        bytes,
        files_included,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::task::{AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus};
    use tempfile::TempDir;

    fn seed_fixture(paths: &NexusPaths) -> Database {
        fs::create_dir_all(paths.brain_dir()).unwrap();
        fs::create_dir_all(paths.agents_dir()).unwrap();
        fs::create_dir_all(paths.root().join("cache")).unwrap();
        fs::create_dir_all(paths.root().join("worktrees/wt-1")).unwrap();
        fs::write(paths.config_file(), r#"{"preferences":{"theme":"dark"}}"#).unwrap();
        fs::write(paths.auth_file(), r#"{"openai":{"key":"sk-live-keep-me"}}"#).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(paths.auth_file(), fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::write(paths.brain_dir().join("profile.md"), "# Original Profile").unwrap();
        fs::write(paths.agents_dir().join("helper.md"), "---\nname: helper\n---\nPrompt").unwrap();
        fs::write(paths.root().join("cache/tmp.bin"), vec![0u8; 64]).unwrap();
        fs::write(paths.root().join("worktrees/wt-1/scratch.txt"), "skip").unwrap();

        let db = Database::open(&paths.database_file()).unwrap();
        db.upsert_task(&TaskRecord {
            id: "task-backup-1".into(),
            title: "Original Task".into(),
            project_id: None,
            goal_prompt: "Persist across restore".into(),
            assigned_agent_id: None,
            participating_agents: vec![],
            status: TaskStatus::Todo,
            priority: TaskPriority::Normal,
            scheduled_at: None,
            started_at: None,
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now_unix(),
            updated_at: now_unix(),
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Owner,
            assignee_id: None,
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
        })
        .unwrap();
        db
    }

    #[test]
    fn backup_excludes_auth_verifies_manifest_and_restores_roundtrip() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("nexus"));
        let mut db = seed_fixture(&paths);
        let cfg = BackupConfig::default();

        let res = create_verified_backup(&paths, &db, None, &cfg).unwrap();
        let inspection = inspect_backup(Path::new(&res.archive_path)).unwrap();
        assert!(inspection.valid_checksums);
        assert!(inspection.excludes_auth_json);
        let file_paths: Vec<_> = inspection.files.iter().map(|f| f.path.as_str()).collect();
        assert!(file_paths.contains(&"config.jsonc"));
        assert!(file_paths.contains(&"brain/profile.md"));
        assert!(file_paths.contains(&"agents/helper.md"));
        assert!(file_paths.contains(&"nexus.db"));
        assert!(!file_paths.iter().any(|p| p.contains("auth.json")));
        assert!(!file_paths.iter().any(|p| p.starts_with("cache/")));
        assert!(!file_paths.iter().any(|p| p.starts_with("worktrees/")));

        // Mutate live data + update auth.json (must stay untouched after restore).
        fs::write(paths.brain_dir().join("profile.md"), "# Mutated Profile").unwrap();
        fs::write(paths.agents_dir().join("helper.md"), "mutated").unwrap();
        fs::write(paths.auth_file(), r#"{"openai":{"key":"sk-newer-key-stay"}}"#).unwrap();
        db.move_task_status("task-backup-1", TaskStatus::Done, None).unwrap();

        let restored = restore_backup(&paths, &mut db, &cfg, Path::new(&res.archive_path)).unwrap();
        assert!(restored.preserved_auth_json);
        assert!(Path::new(&restored.safety_snapshot_path).is_file());
        assert_eq!(
            fs::read_to_string(paths.brain_dir().join("profile.md")).unwrap(),
            "# Original Profile"
        );
        assert_eq!(
            db.get_task("task-backup-1").unwrap().unwrap().status,
            TaskStatus::Todo
        );
        assert_eq!(
            fs::read_to_string(paths.auth_file()).unwrap(),
            r#"{"openai":{"key":"sk-newer-key-stay"}}"#
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(paths.auth_file()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Export portable personal data
        let export_path = dir.path().join("export.zip");
        let exp = export_personal_data(&paths, &db, &export_path).unwrap();
        assert!(exp.files_included >= 6);
        let zip = ZipArchive::new(File::open(&export_path).unwrap()).unwrap();
        let names: Vec<_> = zip.file_names().collect();
        assert!(names.contains(&"projects.json"));
        assert!(names.contains(&"tasks.json"));
        assert!(names.contains(&"audit_log.json"));
        assert!(!names.contains(&"auth.json"));
    }

    #[test]
    fn zip_slip_and_absolute_paths_are_rejected_on_restore() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("nexus"));
        let mut db = seed_fixture(&paths);
        let cfg = BackupConfig::default();

        for bad_name in ["../evil.txt", "/tmp/evil.txt"] {
            let bad_zip = dir.path().join("bad.zip");
            let file = File::create(&bad_zip).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zip.start_file(bad_name, opts).unwrap();
            zip.write_all(b"pwn").unwrap();
            zip.finish().unwrap();

            let err = restore_backup(&paths, &mut db, &cfg, &bad_zip).unwrap_err();
            assert!(
                err.contains("rejected") || err.contains("traversal") || err.contains("absolute"),
                "unexpected error for {bad_name}: {err}"
            );
        }
        assert!(!dir.path().join("evil.txt").exists());
    }

    #[test]
    fn prune_old_backups_keeps_only_retention_count() {
        let dir = TempDir::new().unwrap();
        for idx in 1..=7 {
            let p = dir.path().join(format!("nexus-backup-2026120{idx}-00000{idx}-1000{idx}.zip"));
            fs::write(p, b"zip").unwrap();
        }
        let removed = prune_old_backups(dir.path(), 3).unwrap();
        assert_eq!(removed, 4);
        let remaining: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining.len(), 3);
        assert!(remaining.iter().any(|n| n.contains("20261207")));
    }
}
