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
use crate::redact::redact;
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

/// Returns `true` when `rel_path` matches the secret-file denylist and must never be
/// read or returned by built-in tools.
pub fn is_secret_file(rel_path: &Path) -> bool {
    let normalized: Vec<String> = rel_path
        .components()
        .filter_map(|c| match c {
            Component::Normal(seg) => Some(seg.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    if normalized.is_empty() {
        return false;
    }

    // Block `.git/config` and anything inside `.ssh` / `.aws` / `.gnupg`
    for i in 0..normalized.len() {
        let seg = normalized[i].as_str();
        if matches!(seg, ".ssh" | ".aws" | ".gnupg") {
            return true;
        }
        if seg == ".git" && i + 1 < normalized.len() && normalized[i + 1] == "config" {
            return true;
        }
    }

    let Some(file_name) = normalized.last().map(String::as_str) else {
        return false;
    };

    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".env")
        || matches!(
            file_name,
            "auth.json"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | "master.key"
                | "credentials"
                | "credentials.json"
                | "service-account.json"
        )
        || file_name.starts_with("id_rsa")
        || file_name.starts_with("id_ed25519")
        || file_name.starts_with("id_ecdsa")
        || file_name.starts_with("id_dsa")
        || file_name.contains("credentials")
        || file_name.contains("secret")
    {
        return true;
    }

    if let Some((_, ext)) = file_name.rsplit_once('.')
        && matches!(
            ext,
            "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "der" | "kdbx"
        )
    {
        return true;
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
        .map_err(|e| format!("failed to look up project `{pid}`: {}", redact(&e.to_string())))?
        .ok_or_else(|| format!("project `{pid}` is not registered in NEXUS"))?;
    let root = PathBuf::from(&project.root_path);
    if !root.is_dir() {
        return Err(format!(
            "registered root directory for project `{pid}` does not exist"
        ));
    }
    let canonical = root
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize project root: {}", redact(&e.to_string())))?;
    Ok((project, canonical))
}

fn validate_relative_path(raw: &str) -> Result<PathBuf, String> {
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
pub fn resolve_project_file(canonical_root: &Path, rel: &str) -> Result<(PathBuf, PathBuf), String> {
    let clean_rel = validate_relative_path(rel)?;
    if is_secret_file(&clean_rel) {
        return Err(format!(
            "access denied: `{}` matches secret-file denylist",
            clean_rel.display()
        ));
    }
    let candidate = canonical_root.join(&clean_rel);
    let meta = safe_fs::check(canonical_root, &candidate)
        .map_err(|_| format!("path rejected outside project root: `{}`", clean_rel.display()))?
        .ok_or_else(|| format!("file not found: `{}`", clean_rel.display()))?;
    if !meta.is_file() {
        return Err(format!("path is not a regular file: `{}`", clean_rel.display()));
    }
    let resolved = candidate
        .canonicalize()
        .map_err(|_| format!("cannot resolve `{}`", clean_rel.display()))?;
    if !resolved.starts_with(canonical_root) {
        return Err(format!(
            "path escapes registered project root: `{}`",
            clean_rel.display()
        ));
    }
    Ok((clean_rel, resolved))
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
    let bytes = safe_fs::read_bounded(canonical_root, &resolved, MAX_PROJECT_FILE_BYTES)
        .map_err(|e| format!("failed to read `{}`: {}", clean_rel.display(), redact(&e.to_string())))?;
    if bytes.contains(&0) {
        return Err(format!("binary file rejected: `{}`", clean_rel.display()));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("non-UTF-8 file rejected: `{}`", clean_rel.display()))?;

    let all_lines: Vec<&str> = text.lines().collect();
    let total_lines = all_lines.len();
    let start = start_line.unwrap_or(1).max(1);
    if total_lines > 0 && start > total_lines {
        return Ok(json!({
            "projectId": project_id,
            "path": clean_rel.to_string_lossy(),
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
    let (bounded, byte_truncated) = truncate_utf8_bytes(redacted.as_ref(), MAX_PROJECT_OUTPUT_BYTES);
    lines_truncated |= byte_truncated;

    Ok(json!({
        "projectId": project_id,
        "path": clean_rel.to_string_lossy(),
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
            if is_secret_file(&clean) {
                return Err("access denied: path_prefix matches secret-file denylist".into());
            }
            let target = canonical_root.join(&clean);
            let meta = safe_fs::check(canonical_root, &target)
                .map_err(|_| format!("path_prefix rejected outside project root: `{prefix}`"))?
                .ok_or_else(|| format!("path_prefix not found: `{prefix}`"))?;
            let resolved = target
                .canonicalize()
                .map_err(|_| format!("cannot resolve path_prefix `{prefix}`"))?;
            if !resolved.starts_with(canonical_root) {
                return Err("path_prefix escapes registered project root".into());
            }
            if !meta.is_dir() && !meta.is_file() {
                return Err("path_prefix must be a file or directory".into());
            }
            resolved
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
        if current.is_file() {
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
        let mut sorted: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        sorted.sort();
        for path in sorted {
            if Instant::now() >= deadline
                || files_scanned >= MAX_SEARCH_FILES
                || matches.len() >= limit
            {
                truncated = true;
                break;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if safe_fs::link(&meta) {
                continue;
            }
            let Ok(rel) = path.strip_prefix(canonical_root) else {
                continue;
            };
            if is_secret_file(rel) {
                continue;
            }
            if meta.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str())
                    && SKIP_DIRS.contains(&name)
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
    if is_secret_file(rel) {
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
    for (idx, line) in text.lines().enumerate() {
        if line.to_ascii_lowercase().contains(needle_lower) {
            let trimmed = line.trim();
            let snippet_raw: String = trimmed.chars().take(200).collect();
            matches.push(json!({
                "path": redact(&rel_str),
                "kind": "content",
                "line": idx + 1,
                "snippet": redact(&snippet_raw),
            }));
            if matches.len() >= limit {
                return;
            }
        }
    }
}
