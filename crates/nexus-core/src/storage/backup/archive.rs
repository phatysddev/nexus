//! Strict, bounded ZIP32 reader for NEXUS snapshots.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Seek, SeekFrom};

pub(super) const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
pub(super) const MAX_ENTRY: u64 = 256 * 1024 * 1024;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const MAX_COUNT: usize = 8192;
const MAX_RATIO: u64 = 200;
const MAX_MANIFEST: u64 = 4 * 1024 * 1024;

pub(super) fn excluded(name: &str) -> bool {
    name.split('/').any(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "auth.json"
                | "bridge.json"
                | "remote-token"
                | ".nexus-root"
                | "worktrees"
                | "cache"
                | "logs"
                | "backups"
        ) || s.starts_with(".nexus-private-")
    })
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsafe or unsupported archive rejected",
    )
}
fn validate(name: &str) -> io::Result<()> {
    if name.len() > 1024
        || name.contains(['\\', ':'])
        || name.chars().any(char::is_control)
        || excluded(name)
        || !(matches!(name, MANIFEST_NAME | "nexus.db" | "config.jsonc")
            || name.starts_with("brain/")
            || name.starts_with("agents/"))
    {
        return Err(invalid());
    }
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part.len() > 255
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4)
        {
            return Err(invalid());
        }
    }
    Ok(())
}
fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn dword(b: &[u8], i: usize) -> u64 {
    u64::from(word(b, i)) | (u64::from(word(b, i + 2)) << 16)
}

/// Check counts before zip allocates its index. NEXUS emits single-disk,
/// comment-free ZIP32. A name-keyed ZIP index can hide exact duplicates.
fn preflight(file: &mut File) -> io::Result<Vec<String>> {
    let len = file.metadata()?.len();
    if !(22..=MAX_ARCHIVE).contains(&len) {
        return Err(invalid());
    }
    file.seek(SeekFrom::End(-22))?;
    let mut end = [0; 22];
    file.read_exact(&mut end)?;
    let count = usize::from(word(&end, 10));
    let start = dword(&end, 16);
    if &end[..4] != b"PK\x05\x06"
        || dword(&end, 4) != 0
        || word(&end, 8) != word(&end, 10)
        || word(&end, 20) != 0
        || count > MAX_COUNT
        || start + dword(&end, 12) != len - 22
    {
        return Err(invalid());
    }
    let mut cursor = start;
    let mut total = 0;
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        file.seek(SeekFrom::Start(cursor))?;
        let mut h = [0; 46];
        file.read_exact(&mut h)?;
        let size = dword(&h, 24);
        let compressed = dword(&h, 20);
        total += size;
        let n = usize::from(word(&h, 28));
        let mode = word(&h, 40) & 0o170000;
        if &h[..4] != b"PK\x01\x02"
            || n > 1024
            || word(&h, 8) & 1 != 0
            || !matches!(word(&h, 10), 0 | 8)
            || word(&h, 38) & 0x410 != 0
            || !matches!(mode, 0 | 0o100000)
            || size > MAX_ENTRY
            || size > compressed * MAX_RATIO
            || total > MAX_TOTAL
        {
            return Err(invalid());
        }
        let mut raw = vec![0; n];
        file.read_exact(&mut raw)?;
        let name = String::from_utf8(raw).map_err(|_| invalid())?;
        validate(&name)?;
        if !seen.insert(name.to_lowercase()) || name == MANIFEST_NAME && size > MAX_MANIFEST {
            return Err(invalid());
        }
        let offset = dword(&h, 42);
        file.seek(SeekFrom::Start(offset))?;
        let mut local = [0; 30];
        file.read_exact(&mut local)?;
        if &local[..4] != b"PK\x03\x04"
            || word(&local, 6) != word(&h, 8)
            || dword(&local, 14) != dword(&h, 16)
            || dword(&local, 18) != compressed
            || dword(&local, 22) != size
            || word(&local, 26) != word(&h, 28)
            || word(&local, 8) != word(&h, 10)
            || offset + 30 + n as u64 + u64::from(word(&local, 28)) + compressed > start
        {
            return Err(invalid());
        }
        let mut local_name = vec![0; n];
        file.read_exact(&mut local_name)?;
        if local_name != name.as_bytes() {
            return Err(invalid());
        }
        names.push(name);
        cursor += 46 + n as u64 + u64::from(word(&h, 30)) + u64::from(word(&h, 32));
    }
    if cursor != len - 22 {
        return Err(invalid());
    }
    file.rewind()?;
    Ok(names)
}

pub(super) fn verify(path: &Path, staging: Option<&Path>) -> io::Result<BackupInspection> {
    let mut file = safe::open(path, path)?;
    let names = preflight(&mut file)?;
    let mut zip = ZipArchive::new(file).map_err(io::Error::other)?;
    if zip.len() != names.len() {
        return Err(invalid());
    }
    let mut actual = BTreeMap::new();
    let mut total = 0;
    let mut manifest = None;
    for (i, name) in names.into_iter().enumerate() {
        let entry = zip.by_index(i).map_err(io::Error::other)?;
        let size = entry.size();
        if entry.name() != name
            || entry.is_dir()
            || entry.is_symlink()
            || size > MAX_ENTRY
            || (name == MANIFEST_NAME && size > MAX_MANIFEST)
            || size > entry.compressed_size().saturating_mul(MAX_RATIO)
            || total + size > MAX_TOTAL
        {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        entry.take(size + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size {
            return Err(invalid());
        }
        if name == MANIFEST_NAME {
            manifest =
                Some(serde_json::from_slice::<BackupManifest>(&bytes).map_err(io::Error::other)?);
            continue;
        }
        total += size;
        if let Some(dir) = staging {
            let dst = dir.join(&name);
            if safe::check(dir, &dst)?.is_some() {
                return Err(invalid());
            }
            safe::write(dir, &dst, &bytes)?;
        }
        actual.insert(name, (size, sha256_hex(&bytes)));
    }
    let manifest = manifest.ok_or_else(invalid)?;
    if !actual.contains_key("nexus.db") || manifest.files.len() != actual.len() {
        return Err(invalid());
    }
    for item in &manifest.files {
        validate(&item.path)?;
        let (size, hash) = actual.remove(&item.path).ok_or_else(invalid)?;
        if size != item.size_bytes || !hash.eq_ignore_ascii_case(&item.sha256) {
            return Err(io::Error::other("SHA-256 checksum mismatch"));
        }
    }
    if !actual.is_empty() {
        return Err(invalid());
    }
    if let Some(dir) = staging {
        super::super::sqlite::verify_snapshot(&dir.join("nexus.db")).map_err(io::Error::other)?;
    }
    Ok(BackupInspection {
        archive_path: path.display().to_string(),
        nexus_version: manifest.nexus_version,
        created_at: manifest.created_at,
        total_bytes: total,
        files: manifest.files,
        valid_checksums: true,
        excludes_auth_json: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(p: &Path, files: &[(&str, &[u8])], listed: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(p).unwrap());
        let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for &(name, data) in files {
            zip.start_file(name, opt).unwrap();
            zip.write_all(data).unwrap();
        }
        let manifest = BackupManifest {
            created_at: "fixture".into(),
            nexus_version: "fixture".into(),
            files: listed
                .iter()
                .map(|&(name, data)| BackupManifestFile {
                    path: name.into(),
                    size_bytes: data.len() as u64,
                    sha256: sha256_hex(data),
                })
                .collect(),
        };
        zip.start_file(MANIFEST_NAME, opt).unwrap();
        serde_json::to_writer(&mut zip, &manifest).unwrap();
        zip.finish().unwrap();
    }
    #[test]
    fn strict_mapping_quotas_and_staged_integrity_precede_live_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(tmp.path().join("data"));
        let mut db = super::super::tests::seed_fixture(&paths);
        let cfg = BackupConfig::default();
        let snapshot = tmp.path().join("db");
        db.backup_to_path(&snapshot).unwrap();
        let data = fs::read(snapshot).unwrap();
        let sql = ("nexus.db", data.as_slice());
        let doc = ("brain/a.md", b"content".as_slice());
        let secret = ("auth.json", b"forbidden".as_slice());
        let dup = ("brain/A.md", doc.1);
        let corrupt = ("nexus.db", b"not a database".as_slice());
        let p = tmp.path().join("test.zip");
        for (files, listed) in [
            (vec![sql, doc], vec![sql]),
            (vec![sql], vec![sql, doc]),
            (vec![sql, doc, dup], vec![sql, doc, dup]),
            (vec![sql, secret], vec![sql, secret]),
            (vec![sql, doc], vec![sql, sql]),
            (vec![sql, doc], vec![sql, (doc.0, b"wrong".as_slice())]),
        ] {
            fixture(&p, &files, &listed);
            assert!(inspect_backup(&p).is_err());
            assert!(restore_backup(&paths, &mut db, &cfg, &p).is_err());
        }
        fixture(&p, &[sql, doc], &[sql, doc]);
        assert!(inspect_backup(&p).is_ok());
        let good = fs::read(&p).unwrap();
        let start = good.len() - 22;
        let header = dword(&good, start + 16) as usize;
        for (at, value) in [
            (24, MAX_ENTRY as u32 + 1),
            (20, 1),
            (38, 0o120777_u32 << 16),
            (38, 0x400),
        ] {
            let mut bad = good.clone();
            bad[header + at..header + at + 4].copy_from_slice(&value.to_le_bytes());
            fs::write(&p, bad).unwrap();
            assert!(inspect_backup(&p).is_err());
            assert!(restore_backup(&paths, &mut db, &cfg, &p).is_err());
        }
        fixture(&p, &[corrupt, doc], &[corrupt, doc]);
        assert!(inspect_backup(&p).is_ok());
        assert!(restore_backup(&paths, &mut db, &cfg, &p).is_err());
        assert_eq!(
            fs::read_to_string(paths.brain_dir().join("profile.md")).unwrap(),
            "# Original Profile"
        );
        assert!(db.get_task("task-backup-1").unwrap().is_some());
        assert!(!paths.root().join("backups").exists());
    }
    #[cfg(unix)]
    #[test]
    fn links_and_special_files_never_enter_archives() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(tmp.path().join("root"));
        let db = super::super::tests::seed_fixture(&paths);
        let link = paths.brain_dir().join("notes.md");
        let outside = tmp.path().join("external");
        fs::write(&outside, "private").unwrap();
        let reject = || {
            assert!(create_verified_backup(&paths, &db, None, &BackupConfig::default()).is_err());
            assert!(export_personal_data(&paths, &db, &tmp.path().join("export.zip")).is_err());
        };
        for target in [outside, paths.auth_file(), tmp.path().to_owned()] {
            std::os::unix::fs::symlink(target, &link).unwrap();
            reject();
            fs::remove_file(&link).unwrap();
        }
        fs::hard_link(paths.auth_file(), &link).unwrap();
        reject();
        fs::remove_file(&link).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(&link).unwrap();
        reject();
    }
}
