use crate::storage::safe_fs as safe;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Component, Path},
};

pub(crate) const MARKER: &str = ".nexus-root";
pub(crate) fn validate(root: &Path, home: Option<&Path>) -> io::Result<()> {
    if !root.is_absolute()
        || root
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
            < 2
    {
        return Err(safe::denied(root));
    }
    let meta = safe::check(root, root)?;
    if meta.is_some_and(|m| !m.is_dir()) {
        return Err(safe::denied(root));
    }
    let dirs = directories::BaseDirs::new();
    for protected in [
        home,
        dirs.as_ref().map(|d| d.home_dir()),
        dirs.as_ref().map(|d| d.config_dir()),
        dirs.as_ref().map(|d| d.data_dir()),
    ]
    .into_iter()
    .flatten()
    {
        if protected.starts_with(root)
            || (root
                .canonicalize()
                .ok()
                .zip(protected.canonicalize().ok())
                .is_some_and(|(r, p)| p.starts_with(r)))
        {
            return Err(safe::denied(root));
        }
    }
    let canonical = match root.canonicalize() {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => root.into(),
        Err(e) => return Err(e),
    };
    #[cfg(unix)]
    if matches!(
        canonical.to_str(),
        Some(
            "/private/tmp"
                | "/private/var"
                | "/private/etc"
                | "/usr/local"
                | "/var/tmp"
                | "/var/lib"
                | "/var/log"
                | "/Users/Shared"
        )
    ) || [
        "/proc",
        "/sys",
        "/dev",
        "/System",
        "/bin",
        "/sbin",
        "/etc",
        "/private/etc",
    ]
    .iter()
    .any(|d| canonical.starts_with(d))
    {
        return Err(safe::denied(root));
    }
    #[cfg(windows)]
    {
        let lower = canonical.to_string_lossy().to_ascii_lowercase();
        if [
            "\\windows\\",
            "\\program files\\",
            "\\program files (x86)\\",
            "\\programdata\\",
        ]
        .iter()
        .any(|s| lower.contains(s))
        {
            return Err(safe::denied(root));
        }
    }
    Ok(())
}
fn identity(root: &Path) -> io::Result<String> {
    let p = root.canonicalize()?;
    let mut hash = Sha256::new();
    hash.update(p.as_os_str().as_encoded_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = fs::symlink_metadata(&p)?;
        // macOS assigns st_dev dynamically across reboots/remounts (APFS synthetic
        // and Data volumes), so bind to inode + creation timestamp instead.
        #[cfg(target_os = "macos")]
        {
            hash.update(m.ino().to_le_bytes());
            if let Ok(created) = m.created()
                && let Ok(dur) = created.duration_since(std::time::UNIX_EPOCH)
            {
                hash.update(b"btime:");
                hash.update(dur.as_secs().to_le_bytes());
                hash.update(dur.subsec_nanos().to_le_bytes());
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            hash.update(m.dev().to_le_bytes());
            hash.update(m.ino().to_le_bytes());
        }
    }
    #[cfg(target_os = "macos")]
    let version = "v2";
    #[cfg(not(target_os = "macos"))]
    let version = "v1";
    Ok(format!(
        "NEXUS {version} {}\n",
        base64::engine::general_purpose::STANDARD.encode(hash.finalize())
    ))
}

#[cfg(target_os = "macos")]
fn is_legacy_v1_marker(root: &Path, path: &Path) -> bool {
    let Ok(meta) = safe::open(root, path).and_then(|f| f.metadata()) else {
        return false;
    };
    // "NEXUS v1 " (9) + base64(32 bytes) (44) + "\n" (1) = 54 bytes
    if meta.len() != 54 {
        return false;
    }
    let Ok(content) = safe::text(root, path) else {
        return false;
    };
    let Some(encoded) = content
        .strip_prefix("NEXUS v1 ")
        .and_then(|s| s.strip_suffix('\n'))
    else {
        return false;
    };
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .is_ok_and(|bytes| bytes.len() == 32)
}

fn is_dedicated_legacy_tree(root: &Path, allow_marker: bool) -> io::Result<bool> {
    let mut empty = true;
    let mut config = false;
    let mut database = false;
    for e in fs::read_dir(root)? {
        let item = e?;
        empty = false;
        match item.file_name().to_str() {
            Some("config.jsonc") => config = true,
            Some("nexus.db") => database = true,
            Some(MARKER) if allow_marker => {}
            Some(
                "auth.json" | "bridge.json" | "schema.json" | "brain" | "agents" | "assets"
                | "artifacts" | "logs" | "cache" | "backups" | "worktrees" | "nexus.db-wal"
                | "nexus.db-shm" | ".DS_Store",
            ) => {}
            _ => return Ok(false),
        }
    }
    if empty {
        return Ok(true);
    }
    if !config || !database {
        return Ok(false);
    }
    for dir in ["agents", "brain"] {
        if !safe::check(root, &root.join(dir))?.is_some_and(|m| m.is_dir()) {
            return Ok(false);
        }
    }
    let db = root.join("nexus.db");
    safe::check(root, &db)?;
    Ok(crate::storage::sqlite::verify_snapshot(&db).is_ok())
}

pub(crate) fn verify(root: &Path) -> io::Result<()> {
    validate(root, None)?;
    let path = root.join(MARKER);
    let expected = identity(root)?;
    if safe::open(root, &path)?.metadata()?.len() != expected.len() as u64
        || safe::text(root, &path)? != expected
    {
        return Err(safe::denied(&path));
    }
    Ok(())
}
/// Decide eligibility before initialization creates any NEXUS files.
pub(crate) fn eligible(root: &Path) -> io::Result<bool> {
    validate(root, None)?;
    if safe::check(root, root)?.is_none() {
        return Ok(true);
    }
    let marker = root.join(MARKER);
    if safe::check(root, &marker)?.is_some() {
        match verify(root) {
            Ok(()) => return Ok(false),
            #[cfg(target_os = "macos")]
            Err(err) if is_legacy_v1_marker(root, &marker) => {
                if is_dedicated_legacy_tree(root, true)? {
                    return Ok(true);
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
    is_dedicated_legacy_tree(root, false)
}
pub(crate) fn mark(root: &Path) -> io::Result<()> {
    let path = root.join(MARKER);
    let needs_write = match safe::check(root, &path)? {
        None => true,
        #[cfg(target_os = "macos")]
        Some(_) => is_legacy_v1_marker(root, &path),
        #[cfg(not(target_os = "macos"))]
        Some(_) => false,
    };
    if needs_write {
        safe::write(root, &path, identity(root)?)?;
    }
    verify(root)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_is_bound_to_directory() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        mark(a.path()).unwrap();
        fs::copy(a.path().join(MARKER), b.path().join(MARKER)).unwrap();
        assert!(verify(b.path()).is_err());
        assert!(validate(a.path(), Some(a.path())).is_err());
    }

    #[test]
    fn initialized_legacy_tree_only_migrates_on_initialization() {
        use crate::{
            config::{Config, NexusPaths},
            storage::sqlite::Database,
        };
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        Config::init(paths.clone()).unwrap();
        drop(Database::open(&paths.database_file()).unwrap());
        fs::remove_file(dir.path().join(MARKER)).unwrap();
        assert!(verify(dir.path()).is_err());
        Config::init(paths).unwrap();
        verify(dir.path()).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_legacy_v1_marker_migrates_only_for_dedicated_tree() {
        use crate::{
            config::{Config, NexusPaths},
            storage::sqlite::Database,
        };
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        Config::init(paths.clone()).unwrap();
        drop(Database::open(&paths.database_file()).unwrap());

        let stale_v1 = format!(
            "NEXUS v1 {}\n",
            base64::engine::general_purpose::STANDARD.encode([0x42u8; 32])
        );
        let marker = dir.path().join(MARKER);
        fs::write(&marker, &stale_v1).unwrap();
        assert!(verify(dir.path()).is_err());
        assert!(eligible(dir.path()).unwrap());

        Config::init(paths.clone()).unwrap();
        verify(dir.path()).unwrap();
        let migrated = fs::read_to_string(&marker).unwrap();
        assert!(migrated.starts_with("NEXUS v2 "));

        // Reject tampered non-v1 marker even inside a dedicated NEXUS tree.
        fs::write(&marker, "NEXUS v2 invalid\n").unwrap();
        assert!(eligible(dir.path()).is_err());

        // Reject stale v1 marker if unrelated files are present.
        fs::write(&marker, &stale_v1).unwrap();
        fs::write(dir.path().join("unrelated.txt"), "keep").unwrap();
        assert!(eligible(dir.path()).is_err());
    }
}
