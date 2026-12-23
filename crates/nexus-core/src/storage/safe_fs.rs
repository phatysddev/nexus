//! One boundary for local data. Inspect each component before canonicalizing it.
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};
#[cfg(unix)]
mod unix;
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        unix::rename(from, to)
    }
    #[cfg(not(unix))]
    {
        fs::rename(from, to)
    }
}
fn unlink(p: &Path, dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        unix::unlink(p, dir)
    }
    #[cfg(not(unix))]
    {
        if dir {
            fs::remove_dir(p)
        } else {
            fs::remove_file(p)
        }
    }
}

pub(crate) fn denied(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("unsafe or aliased path rejected: {}", path.display()),
    )
}
pub(crate) fn link(m: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}
fn regular(m: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.nlink() != 1 {
            return false;
        }
    }
    m.is_file() && !link(m)
}
fn absolute(p: &Path) -> io::Result<PathBuf> {
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(denied(p));
    }
    std::path::absolute(p)
}

/// Check component-wise containment of paths already normalized by the caller.
pub(crate) fn relative_within<'a>(root: &Path, path: &'a Path) -> io::Result<&'a Path> {
    path.strip_prefix(root).map_err(|_| denied(path))
}

/// Canonicalize the nearest existing ancestor and append the missing suffix.
/// This follows aliases. Callers must validate containment and enforce their path policy.
pub(crate) fn canonicalize_allow_missing(path: &Path) -> io::Result<PathBuf> {
    let mut ancestor = path;
    let mut tail = Vec::new();
    while !ancestor.exists() {
        let (Some(name), Some(parent)) = (ancestor.file_name(), ancestor.parent()) else {
            break;
        };
        tail.push(name);
        ancestor = parent;
    }
    let mut resolved = ancestor.canonicalize()?;
    for name in tail.into_iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

fn inspect(p: &Path) -> io::Result<Option<Metadata>> {
    let path = absolute(p)?;
    let mut current = PathBuf::new();
    let mut last = None;
    for c in path.components() {
        current.push(c);
        if !matches!(c, Component::Normal(_)) {
            continue;
        }
        #[cfg(windows)]
        if c.as_os_str().to_string_lossy().contains(':') {
            return Err(denied(p));
        }
        let m = match fs::symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        #[cfg(target_os = "macos")]
        if current != path && matches!(current.to_str(), Some("/tmp" | "/var" | "/etc")) && link(&m)
        {
            continue;
        }
        if link(&m) || (!m.is_dir() && !regular(&m)) {
            return Err(denied(&current));
        }
        last = Some(m);
    }
    Ok(last)
}
pub(crate) fn check(root: &Path, p: &Path) -> io::Result<Option<Metadata>> {
    let base = absolute(root)?;
    let target = absolute(p)?;
    relative_within(&base, &target).map_err(|_| denied(p))?;
    let m = inspect(&target)?;
    let mut ancestor = target.as_path();
    while ancestor != base && fs::symlink_metadata(ancestor).is_err() {
        ancestor = ancestor.parent().ok_or_else(|| denied(p))?;
    }
    if ancestor != base {
        let resolved = ancestor.canonicalize()?;
        relative_within(&base.canonicalize()?, &resolved).map_err(|_| denied(p))?;
    }
    Ok(m)
}
pub(crate) fn mkdir(dir: &Path) -> io::Result<()> {
    match inspect(dir)? {
        Some(m) if m.is_dir() => return Ok(()),
        Some(_) => return Err(denied(dir)),
        None => {}
    }
    #[cfg(unix)]
    unix::mkdir(dir)?;
    #[cfg(not(unix))]
    fs::create_dir_all(dir)?;
    inspect(dir)?
        .filter(Metadata::is_dir)
        .ok_or_else(|| denied(dir))?;
    Ok(())
}
pub(crate) fn private_dir(parent: &Path) -> io::Result<TempDir> {
    mkdir(parent)?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.prefix(".nexus-private-").tempdir_in(parent)
}
pub(crate) fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    let (Some(left), Some(right)) = (inspect(a)?, inspect(b)?) else {
        return Ok(false);
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (left.dev(), left.ino()) == (right.dev(), right.ino()) {
            return Ok(true);
        }
    }
    #[cfg(not(unix))]
    let _ = (left, right);
    #[cfg(windows)]
    if same_file::is_same_file(a, b)? {
        return Ok(true);
    }
    Ok(a.canonicalize()? == b.canonicalize()?)
}
pub(crate) fn open(root: &Path, p: &Path) -> io::Result<File> {
    let before = check(root, p)?.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    if !regular(&before) {
        return Err(denied(p));
    }
    #[cfg(unix)]
    let file = unix::open(p, false)?;
    #[cfg(not(unix))]
    let file = {
        let mut opts = fs::OpenOptions::new();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(0x00200000);
        }
        opts.open(p)?
    };
    let after = file.metadata()?;
    if !regular(&after) {
        return Err(denied(p));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return Err(denied(p));
        }
    }
    check(root, p)?;
    Ok(file)
}
pub(crate) fn text(root: &Path, p: &Path) -> io::Result<String> {
    let mut s = String::new();
    open(root, p)?.read_to_string(&mut s)?;
    Ok(s)
}
/// Opens a regular file without following symlinks/reparse points, validates its
/// size metadata *before* allocating the read buffer, and caps bytes read at `max_bytes`.
pub(crate) fn read_bounded(root: &Path, p: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let file = open(root, p)?;
    let size = file.metadata()?.len();
    if size > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "file size ({size} bytes) exceeds maximum allowed ({max_bytes} bytes): {}",
                p.display()
            ),
        ));
    }
    let mut bytes = Vec::with_capacity(size.min(1024 * 1024) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "file exceeded maximum allowed size ({max_bytes} bytes) while reading: {}",
                p.display()
            ),
        ));
    }
    Ok(bytes)
}
/// Public safe containment check for host IPC boundaries (rejects `..`, symlinks,
/// reparse points, and paths escaping `root`).
pub fn is_contained_no_follow(root: &Path, target: &Path) -> bool {
    check(root, target).is_ok()
}
pub(crate) fn parent(p: &Path) -> io::Result<&Path> {
    p.parent()
        .map(|d| {
            if d.as_os_str().is_empty() {
                Path::new(".")
            } else {
                d
            }
        })
        .ok_or_else(|| denied(p))
}
pub(crate) fn temp(root: &Path, p: &Path) -> io::Result<NamedTempFile> {
    check(root, p)?;
    let dir = parent(p)?;
    mkdir(dir)?;
    check(root, p)?;
    // NamedTempFile uses exclusive creation (create_new) and 0600 on Unix.
    #[cfg(unix)]
    {
        tempfile::Builder::new().make_in(dir, |path| unix::open(path, true))
    }
    #[cfg(not(unix))]
    {
        NamedTempFile::new_in(dir)
    }
}
pub(crate) fn publish(root: &Path, p: &Path, file: NamedTempFile) -> io::Result<()> {
    publish_with_mode(root, p, file, false)
}
pub(crate) fn publish_new(root: &Path, p: &Path, file: NamedTempFile) -> io::Result<()> {
    publish_with_mode(root, p, file, true)
}
fn publish_with_mode(
    root: &Path,
    p: &Path,
    file: NamedTempFile,
    create_only: bool,
) -> io::Result<()> {
    file.as_file().sync_all()?;
    check(root, file.path())?;
    check(root, p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let current = fs::symlink_metadata(file.path())?;
        let written = file.as_file().metadata()?;
        if (current.dev(), current.ino()) != (written.dev(), written.ino()) {
            return Err(denied(p));
        }
        if create_only {
            unix::rename_new(file.path(), p)?;
        } else {
            rename(file.path(), p)?;
        }
        let mut file = file;
        file.disable_cleanup(true);
    }
    #[cfg(not(unix))]
    if create_only {
        file.persist_noclobber(p).map_err(|e| e.error)?;
    } else {
        file.persist(p).map_err(|e| e.error)?;
    }
    Ok(())
}
pub(crate) fn write(root: &Path, p: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    let mut f = temp(root, p)?;
    f.write_all(data.as_ref())?;
    publish(root, p, f)
}
pub(crate) fn write_new(root: &Path, p: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    let mut file = temp(root, p)?;
    file.write_all(data.as_ref())?;
    publish_new(root, p, file)
}

pub(crate) fn remove(root: &Path, p: &Path) -> io::Result<()> {
    check(root, p)?;
    unlink(p, false)
}
pub(crate) fn entries(root: &Path, dir: &Path) -> io::Result<Vec<PathBuf>> {
    if check(root, dir)?.is_none() {
        return Ok(vec![]);
    }
    let mut result = Vec::new();
    for item in fs::read_dir(dir)? {
        let p = item?.path();
        check(root, &p)?;
        result.push(p);
    }
    result.sort();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_and_contained() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("nested/file");
        write(d.path(), &p, "ok").unwrap();
        assert_eq!(text(d.path(), &p).unwrap(), "ok");
        assert!(write(d.path(), &d.path().join("../bad"), "no").is_err());
        #[cfg(unix)]
        {
            fs::hard_link(&p, d.path().join("alias")).unwrap();
            assert!(open(d.path(), &p).is_err());
        }
    }
}

/// Post-order unlink. A link is a leaf, including Windows directory junctions.
pub(crate) fn clear(root: &Path, keep: Option<&str>) -> io::Result<(usize, usize, u64)> {
    if check(root, root)?.is_none() {
        return Ok((0, 0, 0));
    }
    let mut stack = vec![(root.to_owned(), false)];
    let (mut top, mut count, mut bytes) = (0, 0, 0u64);
    while let Some((path, visited)) = stack.pop() {
        if path != root {
            check(root, parent(&path)?)?;
            let m = fs::symlink_metadata(&path)?;
            if link(&m) {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x10 != 0 {
                        fs::remove_dir(&path)?;
                        continue;
                    }
                }
                unlink(&path, false)?;
                count += 1;
                continue;
            }
            check(root, &path)?;
            if m.is_file() {
                remove(root, &path)?;
                count += 1;
                bytes = bytes.saturating_add(m.len());
                continue;
            }
            if visited {
                unlink(&path, true)?;
                continue;
            }
            stack.push((path.clone(), true));
        }
        check(root, &path)?;
        for e in fs::read_dir(&path)? {
            let entry = e?;
            if path == root {
                if keep.is_some_and(|name| entry.file_name() == name) {
                    continue;
                }
                top += 1;
            }
            stack.push((entry.path(), false));
        }
    }
    Ok((top, count, bytes))
}

#[cfg(all(test, unix))]
mod link_tests {
    use super::*;
    use crate::storage::{
        agent_store::{AgentRegistry, parse_agent},
        brain_store::Brain,
    };
    #[test]
    fn stores_refuse_linked_leaves_and_ancestors() {
        let d = tempfile::tempdir().unwrap();
        let external = d.path().join("out");
        mkdir(&external).unwrap();
        let file = external.join("helper.md");
        fs::write(&file, "private").unwrap();
        let brain = Brain::new(d.path().join("brain"));
        brain.ensure_defaults().unwrap();
        let agents = d.path().join("agents");
        mkdir(&agents).unwrap();
        let agent = parse_agent("---\nname: helper\n---\nHello", &file).unwrap();
        for dir in [brain.root(), agents.as_path()] {
            std::os::unix::fs::symlink(&external, dir.join("sub")).unwrap();
            std::os::unix::fs::symlink(&file, dir.join("helper.md")).unwrap();
        }
        for path in ["helper.md", "sub/helper.md", "sub/new.md"] {
            assert!(brain.read(path).is_err());
            assert!(brain.write(path, "no").is_err());
            assert!(brain.append(path, "no").is_err());
            assert!(brain.delete(path).is_err());
        }
        assert!(brain.list().is_err());
        for dir in [&agents, &agents.join("sub")] {
            assert!(AgentRegistry::load_dir(dir).is_err());
            assert!(AgentRegistry::save_agent(dir, &agent).is_err());
            assert!(remove(dir, &dir.join("helper.md")).is_err());
        }
        assert_eq!(fs::read_to_string(file).unwrap(), "private");
        assert!(!external.join("new.md").exists());
    }
}
