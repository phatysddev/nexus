//! Strictly contained, read-only filesystem helpers scoped to registered NEXUS Project roots.
//!
//! Enforces canonical root containment via [`crate::storage::safe_fs`], rejects `..`,
//! absolute paths, and symlink escapes, applies an explicit secret-file denylist, bounds
//! bytes/lines/time, redacts outputs, and wraps untrusted file contents in prompt boundaries.

use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::domain::project::Project;
use crate::domain::prompt_boundary::wrap_untrusted_context;
use crate::redact::{redact, redact_preserving_lines};
use crate::storage::safe_fs;
use crate::storage::sqlite::Database;

pub const MAX_PROJECT_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_PROJECT_OUTPUT_BYTES: usize = 16 * 1024;
pub const MAX_PROJECT_LINES: usize = 250;
pub const MAX_SEARCH_RESULTS: usize = 30;
pub const MAX_SEARCH_FILES: usize = 2_000;
pub const MAX_SEARCH_DURATION: Duration = Duration::from_secs(3);

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".turbo",
    ".venv",
    "__pycache__",
];

/// Blocks sensitive path components in every project tool. All `.env.*`
/// files are blocked, including templates, because their content is unverified.
pub fn is_secret_or_blocked_path(rel_path: &Path) -> bool {
    for part in rel_path.components() {
        let Component::Normal(segment) = part else {
            continue;
        };
        let segment = segment.to_string_lossy().to_ascii_lowercase();
        let name = segment.trim_end_matches(['.', ' ']);
        if matches!(
            name,
            ".git"
                | ".ssh"
                | ".aws"
                | ".gnupg"
                | ".env"
                | "auth.json"
                | "bridge.json"
                | "remote-token"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | "service-account.json"
        ) || name.starts_with(".env.")
            || name.ends_with(".env")
            || ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            || name.contains("credentials")
            || name.contains("secret")
            || name.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext,
                    "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "der" | "kdbx"
                )
            })
        {
            return true;
        }
    }
    false
}

/// Looks up a registered NEXUS project by ID and returns `(project, canonical_root)`.
pub fn resolve_project_root(db: &Database, project_id: &str) -> Result<(Project, PathBuf), String> {
    let pid = project_id.trim();
    if pid.is_empty() {
        return Err("project_id cannot be empty".into());
    }
    let project = db
        .get_project(pid)
        .map_err(|e| {
            format!(
                "failed to look up project `{pid}`: {}",
                redact(&e.to_string())
            )
        })?
        .ok_or_else(|| format!("project `{pid}` is not registered in NEXUS"))?;
    let root = PathBuf::from(&project.root_path);
    if !root.is_dir() {
        return Err(format!(
            "registered root directory for project `{pid}` does not exist"
        ));
    }
    let canonical = root.canonicalize().map_err(|e| {
        format!(
            "cannot canonicalize project root: {}",
            redact(&e.to_string())
        )
    })?;
    Ok((project, canonical))
}

pub(crate) fn validate_relative_path(raw: &str) -> Result<PathBuf, String> {
    if raw.contains('\0') {
        return Err("invalid path: contains NUL byte".into());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("path cannot be empty".into());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
        return Err("path must be relative to the registered project root".into());
    }
    let mut clean = PathBuf::new();
    for component in Path::new(trimmed).components() {
        match component {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains('\\') {
                    return Err("backslash path separators are not allowed".into());
                }
                clean.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("path traversal outside registered project root is rejected".into());
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("path cannot resolve to the project root itself".into());
    }
    Ok(clean)
}

/// Validates and resolves `rel` strictly inside `canonical_root`, blocking traversal,
/// symlinks, and secret-denylisted files.
pub fn resolve_project_file(
    canonical_root: &Path,
    rel: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let clean_rel = validate_relative_path(rel)?;
    let candidate = canonical_root.join(&clean_rel);
    if is_secret_or_blocked_path(&clean_rel) {
        return Err("access denied: path matches secret-file denylist".into());
    }
    let meta = check_project_path(canonical_root, &clean_rel)
        .map_err(|_| "access denied: unsafe or sensitive project path".to_string())?
        .ok_or_else(|| "project file not found".to_string())?;
    if !meta.is_file() {
        return Err(format!(
            "path is not a regular file: `{}`",
            clean_rel.display()
        ));
    }
    Ok((clean_rel, candidate))
}

/// Checks both the requested path and its canonical spelling without following
/// aliases during the eventual read. Missing paths can represent Git deletions.
pub(crate) fn check_project_path(
    root: &Path,
    relative: &Path,
) -> Result<Option<std::fs::Metadata>, ()> {
    if is_secret_or_blocked_path(relative) {
        return Err(());
    }
    let target = root.join(relative);
    let meta = safe_fs::check(root, &target).map_err(|_| ())?;
    if meta.is_some() {
        let resolved = target.canonicalize().map_err(|_| ())?;
        let resolved_rel = safe_fs::relative_within(root, &resolved).map_err(|_| ())?;
        if is_secret_or_blocked_path(resolved_rel) {
            return Err(());
        }
    }
    Ok(meta)
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> (&str, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], true)
}

/// Reads a bounded slice of a regular text file inside `canonical_root`.
pub fn read_project_file_bounded(
    canonical_root: &Path,
    project_id: &str,
    rel: &str,
    start_line: Option<usize>,
    end_line: Option<usize>,
) -> Result<Value, String> {
    let (clean_rel, resolved) = resolve_project_file(canonical_root, rel)?;
    let bytes =
        safe_fs::read_bounded(canonical_root, &resolved, MAX_PROJECT_FILE_BYTES).map_err(|e| {
            format!(
                "failed to read `{}`: {}",
                clean_rel.display(),
                redact(&e.to_string())
            )
        })?;
    if bytes.contains(&0) {
        return Err(format!("binary file rejected: `{}`", clean_rel.display()));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("non-UTF-8 file rejected: `{}`", clean_rel.display()))?;

    let text = redact_preserving_lines(&text);
    let all_lines: Vec<&str> = text.lines().collect();
    let total_lines = all_lines.len();
    let start = start_line.unwrap_or(1).max(1);
    if total_lines > 0 && start > total_lines {
        return Ok(json!({
            "projectId": project_id,
            "path": redact(&clean_rel.to_string_lossy()),
            "startLine": start,
            "endLine": start,
            "totalLines": total_lines,
            "truncated": false,
            "content": wrap_untrusted_context("project_read_file", ""),
        }));
    }
    let requested_end = end_line.unwrap_or_else(|| start.saturating_add(MAX_PROJECT_LINES - 1));
    let clamped_end = requested_end
        .max(start)
        .min(start.saturating_add(MAX_PROJECT_LINES - 1))
        .min(total_lines.max(1));

    let mut body = String::new();
    let mut lines_truncated = clamped_end < total_lines;
    for (offset, line) in all_lines
        .iter()
        .skip(start.saturating_sub(1))
        .take(clamped_end.saturating_sub(start.saturating_sub(1)))
        .enumerate()
    {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(&format!("{}: {}", start + offset, line));
    }

    let redacted = redact(&body);
    let (bounded, byte_truncated) =
        truncate_utf8_bytes(redacted.as_ref(), MAX_PROJECT_OUTPUT_BYTES);
    lines_truncated |= byte_truncated;

    Ok(json!({
        "projectId": project_id,
        "path": redact(&clean_rel.to_string_lossy()),
        "startLine": start,
        "endLine": clamped_end,
        "totalLines": total_lines,
        "truncated": lines_truncated,
        "content": wrap_untrusted_context("project_read_file", bounded),
    }))
}

/// Bounded case-insensitive text and filename search inside a registered project root.
pub fn search_project_files(
    canonical_root: &Path,
    project_id: &str,
    query: &str,
    path_prefix: Option<&str>,
    max_results: usize,
) -> Result<Value, String> {
    let needle_raw = query.trim();
    if needle_raw.is_empty() {
        return Err("search query cannot be empty".into());
    }
    let needle = needle_raw.to_ascii_lowercase();
    let limit = max_results.clamp(1, MAX_SEARCH_RESULTS);

    let search_root = match path_prefix.map(str::trim).filter(|s| !s.is_empty()) {
        Some(prefix) => {
            let clean = validate_relative_path(prefix)?;
            if is_secret_or_blocked_path(&clean) {
                return Err("access denied: path_prefix matches secret-file denylist".into());
            }
            let meta = check_project_path(canonical_root, &clean)
                .map_err(|_| "access denied: unsafe or sensitive path_prefix".to_string())?
                .ok_or_else(|| "path_prefix not found".to_string())?;
            if !meta.is_dir() && !meta.is_file() {
                return Err("path_prefix must be a file or directory".into());
            }
            canonical_root.join(clean)
        }
        None => canonical_root.to_path_buf(),
    };

    let deadline = Instant::now() + MAX_SEARCH_DURATION;
    let mut queue = VecDeque::new();
    queue.push_back(search_root);
    let mut matches: Vec<Value> = Vec::new();
    let mut files_scanned = 0usize;
    let mut truncated = false;

    while let Some(current) = queue.pop_front() {
        if Instant::now() >= deadline || files_scanned >= MAX_SEARCH_FILES || matches.len() >= limit
        {
            truncated = true;
            break;
        }
        let Ok(Some(meta)) = safe_fs::check(canonical_root, &current) else {
            continue;
        };
        if meta.is_file() {
            scan_single_file(
                canonical_root,
                &current,
                &needle,
                limit,
                &mut files_scanned,
                &mut matches,
            );
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        let mut sorted: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        sorted.sort();
        for path in sorted {
            if Instant::now() >= deadline
                || files_scanned >= MAX_SEARCH_FILES
                || matches.len() >= limit
            {
                truncated = true;
                break;
            }
            let Ok(rel) = path.strip_prefix(canonical_root) else {
                continue;
            };
            let Ok(Some(meta)) = check_project_path(canonical_root, rel) else {
                continue;
            };
            if meta.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && SKIP_DIRS.iter().any(|dir| dir.eq_ignore_ascii_case(name))
                {
                    continue;
                }
                queue.push_back(path);
            } else if meta.is_file() {
                scan_single_file(
                    canonical_root,
                    &path,
                    &needle,
                    limit,
                    &mut files_scanned,
                    &mut matches,
                );
            }
        }
    }

    let payload_text = serde_json::to_string_pretty(&matches).unwrap_or_else(|_| "[]".into());
    Ok(json!({
        "projectId": project_id,
        "query": redact(needle_raw),
        "filesScanned": files_scanned,
        "matchCount": matches.len(),
        "truncated": truncated,
        "results": wrap_untrusted_context("project_search_files", &payload_text),
    }))
}

fn scan_single_file(
    canonical_root: &Path,
    path: &Path,
    needle_lower: &str,
    limit: usize,
    files_scanned: &mut usize,
    matches: &mut Vec<Value>,
) {
    let Ok(rel) = path.strip_prefix(canonical_root) else {
        return;
    };
    if !matches!(check_project_path(canonical_root, rel), Ok(Some(meta)) if meta.is_file()) {
        return;
    }
    *files_scanned += 1;
    let rel_str = rel.to_string_lossy().replace('\\', "/");

    if rel_str.to_ascii_lowercase().contains(needle_lower) && matches.len() < limit {
        matches.push(json!({
            "path": redact(&rel_str),
            "kind": "filename",
            "line": Value::Null,
            "snippet": "",
        }));
    }
    if matches.len() >= limit {
        return;
    }

    let Ok(bytes) = safe_fs::read_bounded(canonical_root, path, MAX_PROJECT_FILE_BYTES) else {
        return;
    };
    if bytes.contains(&0) {
        return;
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let redacted = redact_preserving_lines(&text);
    for (idx, (raw, safe)) in text.lines().zip(redacted.lines()).enumerate() {
        if raw.to_ascii_lowercase().contains(needle_lower) {
            let snippet: String = safe.trim().chars().take(200).collect();
            matches.push(json!({
                "path": redact(&rel_str),
                "kind": "content",
                "line": idx + 1,
                "snippet": snippet,
            }));
            if matches.len() >= limit {
                return;
            }
        }
    }
}
