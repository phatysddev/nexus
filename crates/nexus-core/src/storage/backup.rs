use super::safe_fs as safe;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
mod archive;
mod restore;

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
        paths.backups_dir()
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

fn write_dir_entries(
    base: &Path,
    current: &Path,
    zip: &mut zip::ZipWriter<&mut File>,
    options: SimpleFileOptions,
    manifest_files: &mut Vec<BackupManifestFile>,
    redact_text: bool,
) -> std::io::Result<()> {
    let Some(meta) = safe::check(base, current)? else {
        return Ok(());
    };
    let rel = current
        .strip_prefix(base)
        .map_err(|_| safe::denied(current))?;
    let name = rel
        .to_str()
        .ok_or_else(|| safe::denied(current))?
        .replace(std::path::MAIN_SEPARATOR, "/");
    if archive::excluded(&name) {
        return Ok(());
    }
    if meta.is_dir() {
        for path in safe::entries(base, current)? {
            write_dir_entries(base, &path, zip, options, manifest_files, redact_text)?
        }
        return Ok(());
    }
    for secret in ["auth.json", "bridge.json", "remote-token"] {
        if safe::same_file(current, &base.join(secret))? {
            return Err(safe::denied(current));
        }
    }
    let raw_bytes = bounded_file(base, current)?;
    let bytes = if redact_text {
        match std::str::from_utf8(&raw_bytes) {
            Ok(text) => redact(text).into_owned().into_bytes(),
            Err(_) => raw_bytes,
        }
    } else {
        raw_bytes
    };
    zip.start_file(&name, options)
        .map_err(std::io::Error::other)?;
    zip.write_all(&bytes)?;
    manifest_files.push(BackupManifestFile {
        path: name,
        size_bytes: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
    });
    Ok(())
}
fn bounded_file(root: &Path, path: &Path) -> std::io::Result<Vec<u8>> {
    let f = safe::open(root, path)?;
    if f.metadata()?.len() > archive::MAX_ENTRY {
        return Err(safe::denied(path));
    }
    let mut bytes = Vec::new();
    f.take(archive::MAX_ENTRY + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > archive::MAX_ENTRY {
        return Err(safe::denied(path));
    }
    Ok(bytes)
}
fn output(paths: &NexusPaths, target: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    let parent = safe::parent(target)?;
    // A snapshot must survive replacement of either tree and cannot include itself.
    safe::mkdir(parent)?;
    let destination = parent.canonicalize()?;
    for tree in [paths.brain_dir(), paths.agents_dir()] {
        if safe::check(paths.root(), &tree)?.is_some()
            && destination.starts_with(tree.canonicalize()?)
        {
            return Err(safe::denied(target));
        }
    }
    for name in [
        "auth.json",
        "bridge.json",
        "remote-token",
        "config.jsonc",
        "nexus.db",
        "nexus.db-wal",
        "nexus.db-shm",
        "nexus.db-journal",
        "schema.json",
        ".nexus-root",
    ] {
        let sensitive = paths.root().join(name);
        if std::path::absolute(target)? == std::path::absolute(&sensitive)?
            || safe::same_file(target, &sensitive)?
        {
            return Err(safe::denied(target));
        }
    }
    safe::temp(parent, target)
}

fn build_backup_archive(
    paths: &NexusPaths,
    db: &Database,
    archive_path: &Path,
) -> std::io::Result<BackupResult> {
    let mut file = output(paths, archive_path)?;
    let mut zip = zip::ZipWriter::new(file.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut manifest_files: Vec<BackupManifestFile> = Vec::new();

    // 1. config.jsonc, brain/, agents/
    // Full recovery backups preserve raw user-authored Markdown files and config.jsonc for
    // exact lossless restore, while excluding auth.json, bridge.json, remote-token,
    // worktrees/, cache/, and scrubbing internal approval execution_args_json from nexus.db.
    for target in [paths.config_file(), paths.brain_dir(), paths.agents_dir()] {
        write_dir_entries(
            paths.root(),
            &target,
            &mut zip,
            options,
            &mut manifest_files,
            false,
        )?;
    }

    // 2. Consistent SQLite online backup snapshot (captures WAL cleanly)
    let private = safe::private_dir(paths.root())?;
    let tmp_db = private.path().join("nexus.db");
    db.backup_to_path(&tmp_db).map_err(std::io::Error::other)?;
    let db_bytes = bounded_file(private.path(), &tmp_db)?;
    zip.start_file("nexus.db", options)
        .map_err(std::io::Error::other)?;
    zip.write_all(&db_bytes)?;
    manifest_files.push(BackupManifestFile {
        path: "nexus.db".into(),
        size_bytes: db_bytes.len() as u64,
        sha256: sha256_hex(&db_bytes),
    });

    drop(db_bytes);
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

    archive::verify(file.path(), None)?;
    safe::publish(safe::parent(archive_path)?, archive_path, file)?;
    let bytes = fs::metadata(archive_path).map(|m| m.len()).unwrap_or(0);

    Ok(BackupResult {
        archive_path: archive_path.display().to_string(),
        bytes,
        files_included,
        excluded_auth_json: true,
    })
}

/// Creates a verified local recovery backup archive including `manifest.json` SHA-256 checksums.
///
/// Full recovery backups retain raw user-authored Markdown files (`brain/`, `agents/`) and
/// `config.jsonc` for exact lossless disaster recovery, while explicitly excluding `auth.json`,
/// `bridge.json`, `remote-token`, `worktrees/`, `cache/`, and scrubbing internal executable
/// approval arguments (`execution_args_json`) from the SQLite snapshot.
///
/// For shareable/redacted exports that mask accidental secrets in notes and config, use
/// [`export_personal_data`].
pub fn create_verified_backup(
    paths: &NexusPaths,
    db: &Database,
    dest_override: Option<&Path>,
    backup_cfg: &BackupConfig,
) -> std::io::Result<BackupResult> {
    let backups_dir = resolve_backups_dir(paths, backup_cfg);
    safe::mkdir(&backups_dir)?;

    let archive_path = match dest_override {
        Some(p) => p.to_path_buf(),
        None => {
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            let unix = now_unix();
            let mut candidate = backups_dir.join(format!("nexus-backup-{stamp}-{unix}.zip"));
            let mut idx = 1usize;
            while safe::check(&backups_dir, &candidate)?.is_some() {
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
    if safe::check(backups_dir, backups_dir)?.is_none() {
        return Ok(0);
    }
    let keep = retention_count.clamp(1, 30) as usize;
    let mut archives: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(backups_dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if safe::check(backups_dir, &path)?.is_some_and(|m| m.is_file())
            && name.starts_with("nexus-backup-")
            && name.ends_with(".zip")
        {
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
        safe::remove(backups_dir, &path)?;
        removed += 1;
    }
    Ok(removed)
}

/// Lists available `.zip` backup archives inside the configured backups directory.
pub fn list_backups(
    paths: &NexusPaths,
    backup_cfg: &BackupConfig,
) -> std::io::Result<Vec<BackupInfo>> {
    let backups_dir = resolve_backups_dir(paths, backup_cfg);
    if safe::check(&backups_dir, &backups_dir)?.is_none() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&backups_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !safe::check(&backups_dir, &path)?.is_some_and(|m| m.is_file()) {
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

        if let Ok(info) = inspect_backup(&path) {
            created_at = info.created_at;
            nexus_version = Some(info.nexus_version);
            files_included = info.files.len();
        }
        if created_at.is_empty() {
            let secs = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or_else(now_unix);
            created_at = super::unix_seconds_rfc3339(secs);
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
    items.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.filename.cmp(&a.filename))
    });
    Ok(items)
}

/// Validates archive safety (no Zip Slip, no symlinks, no `auth.json`) and verifies
/// `manifest.json` SHA-256 checksums for every file before restoring.
pub fn inspect_backup(archive_path: &Path) -> Result<BackupInspection, String> {
    archive::verify(archive_path, None).map_err(|e| e.to_string())
}

pub use restore::{RestoreError, Rollback, restore_backup};

/// Exports portable, human-readable user data (redacted `config.jsonc`, redacted Markdown Brain
/// and Agents, Projects, Tasks, Sprints, and redacted Audit Log) with zero credentials.
///
/// Unlike full recovery backups ([`create_verified_backup`]), portable exports apply secret
/// redaction across exported `config.jsonc`, Markdown files, and JSON tables, while explicitly
/// excluding `auth.json`, `bridge.json`, `remote-token`, and internal executable approval args.
pub fn export_personal_data(
    paths: &NexusPaths,
    db: &Database,
    dest_path: &Path,
) -> Result<ExportPersonalDataResult, String> {
    let mut file = output(paths, dest_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut dummy_manifest = Vec::new();
    let mut files_included = 0usize;

    let readme = format!(
        "NEXUS v{} Personal Data Export (Redacted Portable Archive)\nCreated: {}\n\nContains redacted config.jsonc, redacted Markdown Personal Brain and Agent definitions, Projects, Tasks, Sprints, and redacted Audit Log.\nCredentials (auth.json, bridge.json, remote-token) and internal executable approval arguments are explicitly excluded.\nNote: Full disaster-recovery backups (`nexus backup create`) retain raw user-authored Markdown files for lossless restore while still excluding credential files and internal approval execution args.\n",
        crate::VERSION,
        Utc::now().to_rfc3339()
    );
    zip.start_file("README.txt", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(readme.as_bytes())
        .map_err(|e| e.to_string())?;
    files_included += 1;

    for target in [paths.config_file(), paths.brain_dir(), paths.agents_dir()] {
        write_dir_entries(
            paths.root(),
            &target,
            &mut zip,
            options,
            &mut dummy_manifest,
            true,
        )
        .map_err(|e| e.to_string())?;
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
    let audit_json = export_audit_log(
        db,
        &AuditLogQuery {
            limit: Some(10_000),
            ..Default::default()
        },
        "json",
    )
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
    safe::publish(
        safe::parent(dest_path).map_err(|e| e.to_string())?,
        dest_path,
        file,
    )
    .map_err(|e| e.to_string())?;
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
    use crate::domain::task::{
        AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus,
    };
    use tempfile::TempDir;

    pub(super) fn seed_fixture(paths: &NexusPaths) -> Database {
        fs::create_dir_all(paths.brain_dir()).unwrap();
        fs::create_dir_all(paths.agents_dir()).unwrap();
        fs::create_dir_all(paths.root().join("cache")).unwrap();
        fs::create_dir_all(paths.root().join("worktrees/wt-1")).unwrap();
        fs::write(paths.config_file(), r#"{"preferences":{"theme":"dark"}}"#).unwrap();
        fs::write(paths.auth_file(), r#"{"openai":{"key":"sk-live-keep-me"}}"#).unwrap();
        fs::write(paths.root().join("bridge.json"), "bridge-private").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(paths.auth_file(), fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::write(paths.brain_dir().join("profile.md"), "# Original Profile").unwrap();
        fs::write(
            paths.agents_dir().join("helper.md"),
            "---\nname: helper\n---\nPrompt",
        )
        .unwrap();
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
        assert!(
            !file_paths
                .iter()
                .any(|p| p.contains("auth.json") || p.contains("bridge.json"))
        );
        assert!(!file_paths.iter().any(|p| p.starts_with("cache/")));
        assert!(!file_paths.iter().any(|p| p.starts_with("worktrees/")));

        // Mutate live data + update auth.json (must stay untouched after restore).
        fs::write(paths.brain_dir().join("profile.md"), "# Mutated Profile").unwrap();
        fs::write(paths.agents_dir().join("helper.md"), "mutated").unwrap();
        fs::write(
            paths.auth_file(),
            r#"{"openai":{"key":"sk-newer-key-stay"}}"#,
        )
        .unwrap();
        db.move_task_status("task-backup-1", TaskStatus::Done, None)
            .unwrap();

        let restored = restore_backup(&paths, &mut db, &cfg, Path::new(&res.archive_path)).unwrap();
        assert!(restored.preserved_auth_json);
        assert_eq!(
            fs::read_to_string(paths.root().join("bridge.json")).unwrap(),
            "bridge-private"
        );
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
            let mode = fs::metadata(paths.auth_file())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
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
        assert!(!names.contains(&"bridge.json"));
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

            let err = restore_backup(&paths, &mut db, &cfg, &bad_zip)
                .unwrap_err()
                .to_string();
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
            let p = dir.path().join(format!(
                "nexus-backup-2026120{idx}-00000{idx}-1000{idx}.zip"
            ));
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

    #[test]
    fn portable_export_redacts_embedded_secrets_in_markdown_and_config() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("nexus"));
        let db = seed_fixture(&paths);

        fs::write(
            paths.config_file(),
            r#"{"providers":{"openai":{"apiKey":"sk-proj-secretInConfig123456"}},"preferences":{"theme":"dark"}}"#,
        )
        .unwrap();
        fs::write(
            paths.brain_dir().join("notes.md"),
            "# Secret Note\nMY_API_SECRET=superSecretNoteVal\nKey: AIzaSyEmbeddedNoteKey123456789\n",
        )
        .unwrap();
        fs::write(
            paths.agents_dir().join("helper.md"),
            "---\nname: helper\n---\nNever leak Bearer tok.agent.secret999\n",
        )
        .unwrap();

        let export_path = dir.path().join("portable-export.zip");
        export_personal_data(&paths, &db, &export_path).unwrap();

        let mut zip = ZipArchive::new(File::open(&export_path).unwrap()).unwrap();
        let mut read_entry = |name: &str| -> String {
            let mut s = String::new();
            zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
            s
        };

        let cfg_text = read_entry("config.jsonc");
        assert!(
            !cfg_text.contains("sk-proj-secretInConfig123456"),
            "{cfg_text}"
        );
        assert!(cfg_text.contains("[REDACTED]"), "{cfg_text}");

        let note_text = read_entry("brain/notes.md");
        assert!(!note_text.contains("superSecretNoteVal"), "{note_text}");
        assert!(
            !note_text.contains("AIzaSyEmbeddedNoteKey123456789"),
            "{note_text}"
        );
        assert!(
            note_text.contains("MY_API_SECRET=[REDACTED]"),
            "{note_text}"
        );

        let agent_text = read_entry("agents/helper.md");
        assert!(!agent_text.contains("tok.agent.secret999"), "{agent_text}");
        assert!(agent_text.contains("Bearer [REDACTED]"), "{agent_text}");

        assert!(zip.by_name("auth.json").is_err());
        assert!(zip.by_name("bridge.json").is_err());
    }
}
