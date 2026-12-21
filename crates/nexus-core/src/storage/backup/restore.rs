use super::*;
use std::io;

#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    #[error("Restore preparation failed: {0}")]
    Preparation(#[from] io::Error),
    #[error("Restore failed: {cause}. Safety snapshot: {snapshot}. Rollback: {rollback}")]
    Swap {
        cause: String,
        snapshot: String,
        rollback: Rollback,
    },
}
#[derive(Debug)]
pub enum Rollback {
    Complete,
    Incomplete {
        recovery: PathBuf,
        failures: Vec<String>,
    },
}
impl std::fmt::Display for Rollback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Complete => f.write_str("succeeded"),
            Self::Incomplete { recovery, failures } => write!(
                f,
                "manual recovery required from {}: {}",
                recovery.display(),
                failures.join("; ")
            ),
        }
    }
}

pub fn restore_backup(
    paths: &NexusPaths,
    db: &mut Database,
    backup_cfg: &BackupConfig,
    archive_path: &Path,
) -> Result<RestoreResult, RestoreError> {
    restore(paths, db, backup_cfg, archive_path, |_| Ok(()))
}

fn move_inside(root: &Path, from: &Path, to: &Path) -> io::Result<()> {
    if safe::check(root, from)?.is_none() || safe::check(root, to)?.is_some() {
        return Err(safe::denied(to));
    }
    safe::rename(from, to)
}

fn restore(
    paths: &NexusPaths,
    db: &mut Database,
    backup_cfg: &BackupConfig,
    archive_path: &Path,
    after_move: impl Fn(&str) -> io::Result<()>,
) -> Result<RestoreResult, RestoreError> {
    let root = paths.root();
    let stage = safe::private_dir(root)?;
    let inspection = archive::verify(archive_path, Some(stage.path()))?;
    let preserved_auth_json = safe::check(root, &paths.auth_file())?.is_some();
    #[cfg(unix)]
    if preserved_auth_json {
        use std::os::unix::fs::PermissionsExt;
        safe::open(root, &paths.auth_file())?.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    let old = safe::private_dir(root)?;
    let safety_path = resolve_backups_dir(paths, backup_cfg).join(format!(
        "nexus-pre-restore-{}-{:016x}.zip",
        now_unix(),
        rand::random::<u64>()
    ));
    let safety = build_backup_archive(paths, db, &safety_path)?;
    let mut moved = Vec::new();
    let mut database_installed = false;
    db.close_for_swap().map_err(io::Error::other)?;
    let apply = (|| -> io::Result<()> {
        for name in [
            "config.jsonc",
            "brain",
            "agents",
            "nexus.db-wal",
            "nexus.db-shm",
            "nexus.db-journal",
            "nexus.db",
        ] {
            let source = stage.path().join(name);
            let live = root.join(name);
            let install =
                !name.starts_with("nexus.db-") && safe::check(stage.path(), &source)?.is_some();
            if !install && !name.starts_with("nexus.db-") {
                continue;
            }
            if safe::check(root, &live)?.is_some() {
                let original = old.path().join(name);
                move_inside(root, &live, &original)?;
                moved.push((original, live.clone()));
            }
            if install {
                move_inside(root, &source, &live)?;
                moved.push((live, source));
                database_installed |= name == "nexus.db";
                after_move(name)?;
            }
        }
        db.reopen_at(&paths.database_file())
            .map_err(io::Error::other)
    })();
    if let Err(err) = apply {
        let mut failures = Vec::new();
        // Failed migrations can create fresh journals. Never reconnect the
        // original SQLite file to sidecars produced by the replacement.
        if database_installed {
            for suffix in ["-wal", "-shm", "-journal"] {
                let live = root.join(format!("nexus.db{suffix}"));
                let quarantine = stage.path().join(format!("failed{suffix}"));
                let result = safe::check(root, &live).and_then(|m| {
                    if m.is_some() {
                        move_inside(root, &live, &quarantine)
                    } else {
                        Ok(())
                    }
                });
                if let Err(e) = result {
                    failures.push(format!("{}: {e}", live.display()));
                }
            }
        }
        for (from, to) in moved.into_iter().rev() {
            if let Err(e) = move_inside(root, &from, &to) {
                failures.push(format!("{} -> {}: {e}", from.display(), to.display()))
            }
        }
        if failures.is_empty() {
            if let Err(e) = db.reopen_at(&paths.database_file()) {
                failures.push(format!("{}: {e}", paths.database_file().display()))
            }
        } else {
            failures.push("SQLite remains offline pending recovery".into())
        }
        let rollback = if failures.is_empty() {
            Rollback::Complete
        } else {
            Rollback::Incomplete {
                recovery: old.keep(),
                failures,
            }
        };
        return Err(RestoreError::Swap {
            cause: err.to_string(),
            snapshot: safety.archive_path,
            rollback,
        });
    }
    Ok(RestoreResult {
        archive_path: inspection.archive_path,
        files_restored: inspection.files.len(),
        safety_snapshot_path: safety.archive_path,
        preserved_auth_json,
        reindexed_chunks: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollback_reports_snapshot_and_preserves_originals() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(tmp.path());
        let mut db = super::super::tests::seed_fixture(&paths);
        let cfg = BackupConfig::default();
        let backup = create_verified_backup(&paths, &db, None, &cfg).unwrap();
        fs::write(paths.brain_dir().join("profile.md"), "live").unwrap();
        let error = restore(
            &paths,
            &mut db,
            &cfg,
            Path::new(&backup.archive_path),
            |name| {
                if name == "nexus.db" {
                    Err(io::Error::other("injected failure"))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(
            matches!(error,RestoreError::Swap{rollback:Rollback::Complete,ref snapshot,..} if Path::new(snapshot).is_file()),
            "{error}"
        );
        assert_eq!(
            fs::read_to_string(paths.brain_dir().join("profile.md")).unwrap(),
            "live"
        );
        assert!(db.get_task("task-backup-1").unwrap().is_some());
    }

    #[test]
    fn interrupted_rollback_lists_paths_and_retains_recovery_files() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(tmp.path());
        let mut db = super::super::tests::seed_fixture(&paths);
        let cfg = BackupConfig::default();
        let archive = create_verified_backup(&paths, &db, None, &cfg).unwrap();
        let err = restore(
            &paths,
            &mut db,
            &cfg,
            Path::new(&archive.archive_path),
            |name| {
                if name == "brain" {
                    fs::rename(paths.brain_dir(), paths.root().join("interrupted"))?;
                    return Err(io::Error::other("simulated interruption"));
                }
                Ok(())
            },
        )
        .unwrap_err();
        assert!(
            matches!(&err,RestoreError::Swap{snapshot,rollback:Rollback::Incomplete{recovery,failures},..}
            if Path::new(snapshot).is_file() && recovery.is_dir() && failures.iter().any(|e|e.contains("brain"))),
            "{err}"
        );
    }
}
