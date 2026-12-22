//! Resolve parent directories with no-follow descriptors. All leaf operations
//! stay relative to the pinned parent even if another process swaps a name.
use super::{absolute, denied, parent};
use rustix::fs::{self, AtFlags, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::fd::OwnedFd,
    path::{Component, Path},
};

fn directory(dir: &Path, create: bool) -> io::Result<OwnedFd> {
    let path = absolute(dir)?;
    // Only these fixed macOS system aliases are permitted above a data root.
    #[cfg(target_os = "macos")]
    let path = if path.starts_with("/var") || path.starts_with("/tmp") || path.starts_with("/etc") {
        Path::new("/private").join(path.strip_prefix("/").map_err(|_| denied(dir))?)
    } else {
        path
    };
    let flags = OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    #[cfg(target_os = "linux")]
    let flags = flags | OFlags::PATH;
    let mut fd = fs::open("/", flags, Mode::empty())?;
    for c in path.components() {
        if let Component::Normal(name) = c {
            fd = match fs::openat(&fd, name, flags, Mode::empty()) {
                Err(rustix::io::Errno::NOENT) if create => {
                    match fs::mkdirat(&fd, name, Mode::from_raw_mode(0o700)) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                        Err(e) => return Err(e.into()),
                    }
                    fs::openat(&fd, name, flags, Mode::empty())?
                }
                result => result?,
            };
        }
    }
    Ok(fd)
}
pub(super) fn mkdir(path: &Path) -> io::Result<()> {
    directory(path, true).map(drop)
}
fn leaf(p: &Path) -> io::Result<(OwnedFd, &OsStr)> {
    Ok((
        directory(parent(p)?, false)?,
        p.file_name().ok_or_else(|| denied(p))?,
    ))
}
pub(super) fn open(path: &Path, create: bool) -> io::Result<File> {
    let (parent, name) = leaf(path)?;
    let flags = OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let flags = if create {
        flags | OFlags::CREATE | OFlags::EXCL | OFlags::RDWR
    } else {
        flags | OFlags::RDONLY
    };
    Ok(fs::openat(parent, name, flags, Mode::from_raw_mode(0o600))?.into())
}
pub(super) fn unlink(p: &Path, dir: bool) -> io::Result<()> {
    let (parent, name) = leaf(p)?;
    fs::unlinkat(
        parent,
        name,
        if dir {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        },
    )?;
    Ok(())
}
pub(super) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let (a, x) = leaf(from)?;
    let (b, y) = leaf(to)?;
    fs::renameat(a, x, b, y)?;
    Ok(())
}

pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let (a, x) = leaf(from)?;
    let (b, y) = leaf(to)?;
    #[cfg(any(target_os = "linux", target_vendor = "apple", target_os = "android"))]
    fs::renameat_with(a, x, b, y, fs::RenameFlags::NOREPLACE)?;
    #[cfg(not(any(target_os = "linux", target_vendor = "apple", target_os = "android")))]
    {
        fs::linkat(&a, x, b, y, AtFlags::empty())?;
        fs::unlinkat(a, x, AtFlags::empty())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_follow_even_without_metadata_preflight() {
        let d = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("alias")).unwrap();
        assert!(open(&d.path().join("alias/file"), true).is_err());
        assert!(!d.path().join("file").exists());
    }
}
