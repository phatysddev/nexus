//! Review an immutable pair of Git objects, including new files.
use crate::{NexusError, redact::redact};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
type Result<T> = std::result::Result<T, NexusError>;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    KeepBranch,
    ApplyPatch,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub insertions: u64,
    pub deletions: u64,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub files: Vec<FileChange>,
    pub insertions: u64,
    pub deletions: u64,
    pub preview: String,
    pub truncated: bool,
    pub tree: String,
    pub branch: String,
}

pub struct WorktreeManager {
    pub(crate) repo: PathBuf,
    pub path: PathBuf,
    pub branch: String,
    pub(crate) base: String,
}

fn command(dir: &Path) -> Command {
    let mut c = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    // Use the same isolated Git configuration for preflight and execution.
    // Never run ambient filters (e.g. Git LFS installed on a hosted runner).
    // Repository-specific filters are still rejected by check_coding_filters.
    c.env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .kill_on_drop(true)
        .current_dir(dir)
        .args([
            "-c",
            if cfg!(windows) {
                "core.hooksPath=NUL"
            } else {
                "core.hooksPath=/dev/null"
            },
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.allow=never",
        ]);
    c
}
async fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = command(dir).args(args).output().await?;
    if !out.status.success() {
        return Err(format!(
            "Git {} failed. Check repository, branch and workspace state.",
            args[0]
        )
        .into());
    }
    Ok(out.stdout)
}
async fn value(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(git(dir, args).await?)
        .map_err(|_| "Invalid Git output")?
        .trim_end()
        .into())
}
fn string(p: &Path) -> Result<&str> {
    // Git for Windows expects a DOS/UNC path, not a verbatim Win32 prefix.
    #[cfg(windows)]
    let p = dunce::simplified(p);
    p.to_str().ok_or("Invalid workspace path".into())
}
impl WorktreeManager {
    /// A coding approval grants a file edit. Git filters would additionally
    /// grant execution of commands from the repository or user's Git config.
    pub(crate) async fn check_coding_filters(repo: &Path) -> Result<()> {
        let config = command(repo)
            .args([
                "config",
                "--name-only",
                "--get-regexp",
                r"^filter\..*\.(clean|smudge|process)$",
            ])
            .output()
            .await?;
        match config.status.code() {
            Some(1) if config.stderr.is_empty() => Ok(()),
            Some(0) => Err("This repository configures external Git filters. Use a checkout without external filters for governed coding writes.".into()),
            _ => Err("Unable to verify Git filter configuration.".into()),
        }
    }

    pub(crate) async fn verify_coding_blob(
        &self,
        diff: &Diff,
        path: &Path,
        bytes: &[u8],
    ) -> Result<()> {
        let path = string(path)?.replace(std::path::MAIN_SEPARATOR, "/");
        let names = git(
            &self.repo,
            &[
                "diff",
                "--no-renames",
                "--name-only",
                "-z",
                &self.base,
                &diff.tree,
            ],
        )
        .await?;
        if names.strip_suffix(&[0]) != Some(path.as_bytes())
            || git(
                &self.path,
                &["cat-file", "--filters", &format!("{}:{path}", diff.tree)],
            )
            .await?
                != bytes
        {
            return Err("Git did not stage the exact approved file bytes.".into());
        }
        Ok(())
    }

    pub async fn create_worktree(
        root: &Path,
        project: &str,
        repo: &Path,
        run: &str,
        base_ref: &str,
    ) -> Result<Self> {
        for id in [project, run] {
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            {
                return Err("Invalid workspace identifier".into());
            }
        }
        let repo = repo.canonicalize()?;
        if root
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
            || root.starts_with(&repo)
        {
            return Err("Invalid worktree root".into());
        }
        if Path::new(&value(&repo, &["rev-parse", "--show-toplevel"]).await?).canonicalize()?
            != repo
        {
            return Err("Select a Git repository root".into());
        }
        let base = value(
            &repo,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{base_ref}^{{commit}}"),
            ],
        )
        .await?;
        std::fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        if root.starts_with(&repo) {
            return Err("Worktree root must be outside the repository".into());
        }
        let parent = root.join(project);
        std::fs::create_dir_all(&parent)?;
        let path = parent.join(run);
        if parent.canonicalize()? != parent
            || path.symlink_metadata().is_ok()
            || path.starts_with(&repo)
        {
            return Err("Unsafe or occupied worktree location".into());
        }
        let branch = format!("nexus/run-{run}");
        git(
            &repo,
            &["worktree", "add", "-b", &branch, string(&path)?, &base],
        )
        .await?;
        Ok(Self {
            repo,
            path,
            branch,
            base,
        })
    }
    async fn validate(&self) -> Result<()> {
        let p = &self.path;
        if self.repo.canonicalize()? != self.repo
            || p.canonicalize()? != *p
            || !p.join(".git").is_file()
            || value(p, &["symbolic-ref", "HEAD"]).await? != format!("refs/heads/{}", self.branch)
            || Path::new(&value(p, &["rev-parse", "--show-toplevel"]).await?).canonicalize()? != *p
            || Path::new(
                &value(
                    p,
                    &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                )
                .await?,
            )
            .canonicalize()?
                != Path::new(
                    &value(
                        &self.repo,
                        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                    )
                    .await?,
                )
                .canonicalize()?
        {
            return Err("Worktree identity changed".into());
        }
        Ok(())
    }
    async fn snapshot(&self) -> Result<String> {
        self.validate().await?;
        git(&self.path, &["add", "-A", "--", "."]).await?;
        value(&self.path, &["write-tree"]).await
    }
    pub async fn inspect_diff(&self) -> Result<Diff> {
        self.inspect_tree(self.snapshot().await?).await
    }
    pub(crate) async fn inspect_coding_diff(&self, path: &Path) -> Result<Diff> {
        self.validate().await?;
        Self::check_coding_filters(&self.path).await?;
        let path = string(path)?.replace(std::path::MAIN_SEPARATOR, "/");
        git(
            &self.path,
            &["--literal-pathspecs", "add", "--force", "--", &path],
        )
        .await?;
        self.inspect_tree(value(&self.path, &["write-tree"]).await?)
            .await
    }
    async fn inspect_tree(&self, tree: String) -> Result<Diff> {
        let stats = git(
            &self.path,
            &["diff", "--no-renames", "--numstat", "-z", &self.base, &tree],
        )
        .await?;
        let names = git(
            &self.path,
            &[
                "diff",
                "--no-renames",
                "--name-status",
                "-z",
                &self.base,
                &tree,
            ],
        )
        .await?;
        let mut names = names.split(|b| *b == 0);
        let mut files = vec![];

        for row in stats.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let mut parts = row.splitn(3, |b| *b == b'\t');
            let mut count = || {
                String::from_utf8_lossy(parts.next().unwrap_or_default())
                    .parse::<u64>()
                    .unwrap_or_default()
            };
            let insertions = count();
            let deletions = count();
            let status = match names.next() {
                Some(b"A") => "added",
                Some(b"D") => "deleted",
                _ => "modified",
            };
            let path = String::from_utf8_lossy(names.next().ok_or("Missing file name")?);

            files.push(FileChange {
                path: redact(&path).into_owned(),
                status: status.into(),
                insertions,
                deletions,
            });
        }
        // Bound the read as well as the serialized preview, even for huge single-line files.
        const LIMIT: usize = 128 * 1024;
        let mut child = command(&self.path)
            .args([
                "diff",
                "--no-renames",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                &self.base,
                &tree,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut raw = Vec::new();
        child
            .stdout
            .take()
            .ok_or("Missing Git output")?
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut raw)
            .await?;
        let mut truncated = raw.len() > LIMIT;
        if truncated {
            let _ = child.kill().await;
            raw.truncate(raw.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
        } else if !child.wait().await?.success() {
            return Err("Git preview failed".into());
        }
        let (preview, masked_truncated) = crate::redact::redact_diff(&raw, LIMIT);
        truncated |= masked_truncated;
        Ok(Diff {
            insertions: files.iter().map(|f| f.insertions).sum(),
            deletions: files.iter().map(|f| f.deletions).sum(),
            files,
            preview,
            truncated,
            tree,
            branch: self.branch.clone(),
        })
    }
    pub async fn apply_worktree(&self, d: &Diff, strategy: Strategy) -> Result<()> {
        if d.tree.len() != self.base.len()
            || !d.tree.bytes().all(|b| b.is_ascii_hexdigit())
            || d.branch != self.branch
        {
            return Err("Invalid Git review snapshot".into());
        }
        if !git(
            &self.repo,
            &[
                "diff",
                "--no-renames",
                "--diff-filter=D",
                "--name-only",
                &self.base,
                &d.tree,
            ],
        )
        .await?
        .is_empty()
        {
            return Err("Delete project files is denied".into());
        }
        if self.snapshot().await? != d.tree
            || value(&self.path, &["rev-parse", "HEAD"]).await? != self.base
        {
            return Err("Worktree changed since review. Discard and rerun.".into());
        }
        match strategy {
            Strategy::KeepBranch => {
                let commit = value(
                    &self.repo,
                    &[
                        "commit-tree",
                        &d.tree,
                        "-p",
                        &self.base,
                        "-m",
                        "NEXUS approved changes",
                    ],
                )
                .await?;
                git(
                    &self.repo,
                    &[
                        "update-ref",
                        &format!("refs/heads/{}", self.branch),
                        &commit,
                        &self.base,
                    ],
                )
                .await?;
            }
            Strategy::ApplyPatch => {
                let patch = git(
                    &self.repo,
                    &[
                        "diff",
                        "--binary",
                        "--src-prefix=a/",
                        "--dst-prefix=b/",
                        "--no-renames",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--no-color",
                        &self.base,
                        &d.tree,
                    ],
                )
                .await?;
                let mut child = command(&self.repo)
                    .args(["apply", "--whitespace=nowarn", "-"])
                    .stdin(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?;
                let wrote = child
                    .stdin
                    .take()
                    .ok_or("No Git input")?
                    .write_all(&patch)
                    .await;
                if !child.wait().await?.success() || wrote.is_err() {
                    return Err(NexusError::WorktreeConflict);
                }
            }
        }
        Ok(())
    }
    pub async fn cleanup_worktree(&self, delete_branch: bool) -> Result<()> {
        if self.repo.canonicalize()? != self.repo {
            return Err("Project root changed".into());
        }
        if self.path.try_exists()? {
            self.validate().await?;
            git(
                &self.repo,
                &["worktree", "remove", "--force", string(&self.path)?],
            )
            .await?;
        }
        git(&self.repo, &["worktree", "prune"]).await?;
        if delete_branch
            && !value(&self.repo, &["branch", "--list", &self.branch])
                .await?
                .is_empty()
        {
            git(&self.repo, &["branch", "-D", "--", &self.branch]).await?;
        }
        Ok(())
    }
}
