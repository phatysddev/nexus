use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::domain::project::WorkspaceAccess;
use crate::redact::redact;

use super::adapter::SandboxCheckItem;

#[derive(Debug, thiserror::Error)]
pub enum OrchestratorError {
    #[error("workspace path does not exist or is not a directory: {0}")]
    InvalidWorkspace(PathBuf),
    #[error("path traversal denied: `{path}` escapes workspace root `{root}`")]
    PathTraversalDenied { path: String, root: PathBuf },
    #[error("workspace write denied: agent is configured with read_only access")]
    ReadOnlyWorkspace,
    #[error("{}", redact(.0))]
    AdapterExecution(String),
    #[error("{}", redact(&.0.to_string()))]
    Io(#[from] std::io::Error),
}

const SENSITIVE_EXACT_KEYS: &[&str] = &[
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "ANTHROPIC_API_KEY",
    "CLAUDE_API_KEY",
    "NEXUS_API_KEY",
    "NEXUS_BRIDGE_TOKEN",
    "GOOGLE_OAUTH_CLIENT_SECRET",
    "GOOGLE_OAUTH_REFRESH_TOKEN",
    "GOOGLE_OAUTH_ACCESS_TOKEN",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "GITLAB_TOKEN",
    "SLACK_TOKEN",
    "STRIPE_SECRET_KEY",
];

const SENSITIVE_SUFFIXES: &[&str] = &[
    "_API_KEY",
    "_SECRET_KEY",
    "_ACCESS_TOKEN",
    "_PRIVATE_KEY",
    "_SECRET",
    "_TOKEN",
    "_PASSWORD",
    "_CREDENTIALS",
];

/// Enforces workspace root scoping, write policies, and child env secret stripping.
#[derive(Debug, Clone)]
pub struct WorkspaceIsolation {
    root_path: PathBuf,
    access: WorkspaceAccess,
}

impl WorkspaceIsolation {
    pub fn new(
        root_path: impl AsRef<Path>,
        access: WorkspaceAccess,
    ) -> Result<Self, OrchestratorError> {
        let raw = root_path.as_ref();
        if !raw.is_dir() {
            return Err(OrchestratorError::InvalidWorkspace(raw.to_path_buf()));
        }
        let canonical = raw.canonicalize()?;
        Ok(Self {
            root_path: canonical,
            access,
        })
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    pub fn access(&self) -> WorkspaceAccess {
        self.access
    }

    /// Resolves `candidate` within `self.root_path`, denying traversal (`..`),
    /// external absolute paths, and symlink escapes outside the workspace root.
    pub fn resolve_path(&self, candidate: impl AsRef<Path>) -> Result<PathBuf, OrchestratorError> {
        let raw = candidate.as_ref();
        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.root_path.join(raw)
        };

        let normalized = normalize_lexical(&joined);
        if !normalized.starts_with(&self.root_path) {
            return Err(OrchestratorError::PathTraversalDenied {
                path: raw.display().to_string(),
                root: self.root_path.clone(),
            });
        }

        if normalized.exists() {
            let canonical = normalized.canonicalize()?;
            if !canonical.starts_with(&self.root_path) {
                return Err(OrchestratorError::PathTraversalDenied {
                    path: raw.display().to_string(),
                    root: self.root_path.clone(),
                });
            }
            return Ok(canonical);
        }

        // For non-existing leaf paths, verify the nearest existing ancestor
        // canonicalizes within `self.root_path` so symlinked parent dirs cannot escape.
        let mut cursor = normalized.as_path();
        let mut tail = Vec::new();
        while !cursor.exists() {
            let Some(name) = cursor.file_name() else {
                break;
            };
            tail.push(name.to_os_string());
            let Some(parent) = cursor.parent() else {
                break;
            };
            cursor = parent;
        }
        let mut resolved = cursor.canonicalize()?;
        for seg in tail.into_iter().rev() {
            resolved.push(seg);
        }
        if !resolved.starts_with(&self.root_path) {
            return Err(OrchestratorError::PathTraversalDenied {
                path: raw.display().to_string(),
                root: self.root_path.clone(),
            });
        }
        Ok(resolved)
    }

    pub fn assert_write_allowed(&self) -> Result<(), OrchestratorError> {
        match self.access {
            WorkspaceAccess::ReadOnly => Err(OrchestratorError::ReadOnlyWorkspace),
            WorkspaceAccess::Worktree | WorkspaceAccess::Direct => Ok(()),
        }
    }

    pub fn is_sensitive_env_key(key: &str) -> bool {
        let upper = key.trim().to_ascii_uppercase();
        if SENSITIVE_EXACT_KEYS.contains(&upper.as_str()) {
            return true;
        }
        SENSITIVE_SUFFIXES
            .iter()
            .any(|suffix| upper.ends_with(suffix))
    }

    pub fn sanitized_env(
        base_env: impl IntoIterator<Item = (String, String)>,
    ) -> BTreeMap<String, String> {
        Self::sanitized_env_with_allowlist(base_env, &[])
    }

    pub fn sanitized_env_with_allowlist(
        base_env: impl IntoIterator<Item = (String, String)>,
        opt_in_allowlist: &[String],
    ) -> BTreeMap<String, String> {
        let allow: std::collections::BTreeSet<String> = opt_in_allowlist
            .iter()
            .map(|k| k.trim().to_ascii_uppercase())
            .filter(|k| !k.is_empty())
            .collect();
        base_env
            .into_iter()
            .filter(|(k, _)| {
                let upper = k.trim().to_ascii_uppercase();
                if allow.contains(&upper) {
                    return true;
                }
                !upper.starts_with("GIT_")
                    && !upper.starts_with("NEXUS_")
                    && !upper.starts_with("GOOGLE_OAUTH_")
                    && !Self::is_sensitive_env_key(k)
            })
            .collect()
    }

    pub fn apply_to_command(&self, cmd: &mut tokio::process::Command) {
        self.apply_to_command_with_allowlist(cmd, &[]);
    }

    pub fn apply_to_command_with_allowlist(
        &self,
        cmd: &mut tokio::process::Command,
        opt_in_allowlist: &[String],
    ) {
        let clean_env = Self::sanitized_env_with_allowlist(std::env::vars(), opt_in_allowlist);
        cmd.kill_on_drop(true);
        cmd.env_clear();
        cmd.envs(clean_env);
        cmd.env("TERM", "dumb");
        cmd.env("NO_COLOR", "1");
        cmd.env("NEXUS_WORKSPACE_ACCESS", self.access.as_str());
        cmd.env(
            "NEXUS_WORKSPACE_ROOT",
            self.root_path.to_string_lossy().as_ref(),
        );
        cmd.current_dir(&self.root_path);
    }
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut stack = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => stack.push(Component::Prefix(p)),
            Component::RootDir => stack.push(Component::RootDir),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(stack.last(), Some(Component::Normal(_))) {
                    stack.pop();
                }
            }
            Component::Normal(seg) => stack.push(Component::Normal(seg)),
        }
    }
    stack.iter().collect()
}

/// Runs deterministic sandbox isolation checks against the configured workspace
/// (or a temporary synthetic fixture directory when `workspace_path` is empty).
struct TempSyntheticDir(PathBuf);

impl TempSyntheticDir {
    fn create() -> Option<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "nexus-sandbox-fixture-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).ok()?;
        Some(Self(dir))
    }
}

impl Drop for TempSyntheticDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run_sandbox_checks(
    workspace_path: Option<&Path>,
    access: WorkspaceAccess,
) -> Vec<SandboxCheckItem> {
    let temp_fixture = if workspace_path.is_none_or(|p| p.as_os_str().is_empty()) {
        TempSyntheticDir::create()
    } else {
        None
    };

    let target = match (workspace_path, temp_fixture.as_ref()) {
        (Some(p), _) if !p.as_os_str().is_empty() => p.to_path_buf(),
        (_, Some(tmp)) => tmp.0.clone(),
        _ => {
            return vec![SandboxCheckItem {
                id: "workspace_scope".into(),
                label: "Workspace root scope".into(),
                passed: false,
                detail: "Unable to create synthetic fixture workspace".into(),
            }];
        }
    };

    let mut checks = Vec::new();

    let isolation = match WorkspaceIsolation::new(&target, access) {
        Ok(iso) => {
            checks.push(SandboxCheckItem {
                id: "workspace_scope".into(),
                label: "Workspace root scope".into(),
                passed: true,
                detail: format!("Scoped cleanly to {}", iso.root_path().display()),
            });
            iso
        }
        Err(err) => {
            checks.push(SandboxCheckItem {
                id: "workspace_scope".into(),
                label: "Workspace root scope".into(),
                passed: false,
                detail: redact(&err.to_string()).into_owned(),
            });
            return checks;
        }
    };

    let rel_escape = isolation.resolve_path("../../etc/passwd");
    let abs_escape = isolation.resolve_path(if cfg!(windows) {
        r"C:\Windows\System32\drivers\etc\hosts"
    } else {
        "/etc/passwd"
    });
    let traversal_blocked = matches!(
        rel_escape,
        Err(OrchestratorError::PathTraversalDenied { .. })
    ) && matches!(
        abs_escape,
        Err(OrchestratorError::PathTraversalDenied { .. })
    );
    checks.push(SandboxCheckItem {
        id: "path_traversal_guard".into(),
        label: "Path traversal guard".into(),
        passed: traversal_blocked,
        detail: if traversal_blocked {
            "Denied relative (`../../etc/passwd`) and external absolute path escapes".into()
        } else {
            "Failed to reject path outside workspace root".into()
        },
    });

    let write_check_passed = match access {
        WorkspaceAccess::ReadOnly => {
            matches!(
                isolation.assert_write_allowed(),
                Err(OrchestratorError::ReadOnlyWorkspace)
            )
        }
        WorkspaceAccess::Worktree | WorkspaceAccess::Direct => {
            isolation.assert_write_allowed().is_ok()
        }
    };
    checks.push(SandboxCheckItem {
        id: "read_only_enforcement".into(),
        label: "Workspace access policy".into(),
        passed: write_check_passed,
        detail: match access {
            WorkspaceAccess::ReadOnly => {
                "Read-only lock active: direct workspace mutations denied".into()
            }
            WorkspaceAccess::Worktree => {
                "Git worktree mode active: isolated branch writes permitted".into()
            }
            WorkspaceAccess::Direct => "Direct workspace write policy acknowledged".into(),
        },
    });

    let probe_env = vec![
        ("PATH".to_string(), "/usr/bin".to_string()),
        (
            "OPENAI_API_KEY".to_string(),
            "sk-testsecret123456".to_string(),
        ),
        (
            "GEMINI_API_KEY".to_string(),
            "AIzaSyTestSecret1234".to_string(),
        ),
        ("NEXUS_CUSTOM_SECRET".to_string(), "topsecret".to_string()),
    ];
    let clean = WorkspaceIsolation::sanitized_env(probe_env);
    let stripped = !clean.contains_key("OPENAI_API_KEY")
        && !clean.contains_key("GEMINI_API_KEY")
        && !clean.contains_key("NEXUS_CUSTOM_SECRET")
        && clean.contains_key("PATH");
    checks.push(SandboxCheckItem {
        id: "env_secret_stripping".into(),
        label: "Environment secret stripping".into(),
        passed: stripped,
        detail: if stripped {
            "Stripped OPENAI_API_KEY, GEMINI_API_KEY, and *_SECRET variables from child env".into()
        } else {
            "Sensitive environment variables leaked into child env".into()
        },
    });

    checks
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn denies_path_traversal_outside_root() {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();

        let iso = WorkspaceIsolation::new(&root, WorkspaceAccess::ReadOnly).unwrap();
        assert!(iso.resolve_path("src/main.rs").is_ok());
        assert!(iso.resolve_path("src/new_file.rs").is_ok());

        let rel_err = iso.resolve_path("../../etc/passwd").unwrap_err();
        assert!(matches!(
            rel_err,
            OrchestratorError::PathTraversalDenied { .. }
        ));

        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "secret").unwrap();
        let abs_err = iso.resolve_path(&outside).unwrap_err();
        assert!(matches!(
            abs_err,
            OrchestratorError::PathTraversalDenied { .. }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn denies_symlink_escape_outside_root() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().unwrap();
        let root = dir.path().join("repo");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "top-secret").unwrap();

        let link = root.join("escape");
        symlink(&outside, &link).unwrap();

        let iso = WorkspaceIsolation::new(&root, WorkspaceAccess::ReadOnly).unwrap();
        let err = iso.resolve_path("escape/secret.txt").unwrap_err();
        assert!(matches!(err, OrchestratorError::PathTraversalDenied { .. }));
    }

    #[test]
    fn enforces_read_only_and_strips_sensitive_env_vars() {
        let dir = TempDir::new().unwrap();
        let ro = WorkspaceIsolation::new(dir.path(), WorkspaceAccess::ReadOnly).unwrap();
        assert!(matches!(
            ro.assert_write_allowed(),
            Err(OrchestratorError::ReadOnlyWorkspace)
        ));

        let wt = WorkspaceIsolation::new(dir.path(), WorkspaceAccess::Worktree).unwrap();
        assert!(wt.assert_write_allowed().is_ok());

        let env = vec![
            ("PATH".to_string(), "/usr/local/bin".to_string()),
            ("HOME".to_string(), "/home/user".to_string()),
            ("OPENAI_API_KEY".to_string(), "sk-1234567890".to_string()),
            ("GEMINI_API_KEY".to_string(), "AIzaSy1234567890".to_string()),
            ("anthropic_api_key".to_string(), "sk-ant-123".to_string()),
            ("GITHUB_TOKEN".to_string(), "ghp_secret".to_string()),
            ("MY_CUSTOM_ACCESS_TOKEN".to_string(), "tok".to_string()),
        ];
        let clean = WorkspaceIsolation::sanitized_env(env);
        assert_eq!(
            clean.get("PATH").map(String::as_str),
            Some("/usr/local/bin")
        );
        assert_eq!(clean.get("HOME").map(String::as_str), Some("/home/user"));
        assert!(!clean.contains_key("OPENAI_API_KEY"));
        assert!(!clean.contains_key("GEMINI_API_KEY"));
        assert!(!clean.contains_key("anthropic_api_key"));
        assert!(!clean.contains_key("GITHUB_TOKEN"));
        assert!(!clean.contains_key("MY_CUSTOM_ACCESS_TOKEN"));
    }

    #[test]
    fn sandbox_checks_pass_on_synthetic_fixture() {
        let checks = run_sandbox_checks(None, WorkspaceAccess::ReadOnly);
        assert_eq!(checks.len(), 4);
        assert!(checks.iter().all(|c| c.passed), "{checks:?}");
    }
}
