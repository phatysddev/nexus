//! Validated coding requests. Side effects are available only to the approval resolver.

use std::{
    fmt::Write as _,
    io::Write as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    BuiltinToolSpec,
    project_fs::{check_project_path, resolve_project_root, validate_relative_path},
};
use crate::{
    NexusError,
    approvals::{
        ApprovalExecution, ApprovalRecord, NewApproval, RiskLevel, queue_execution_in_generation,
    },
    config::{ChatConfig, ToolPermission},
    db::Database,
    domain::project::{Project, ProjectPermissionMode, WorkspaceAccess},
    governance::limits::EmergencyStopController,
    redact::{collapse_home_path, redact, redact_preserving_lines, strip_ansi},
    storage::safe_fs,
};

pub(crate) mod command;

const MAX_FILE_BYTES: usize = 64 * 1024;
const MAX_DIFF_BYTES: usize = 16 * 1024;
pub(crate) const TEMPORARY_BLOCK: &str =
    "Coding tools are unavailable in Temporary Chat. Exit Temporary Chat and try again.";

pub(crate) const PROJECT_WRITE: &str = "project_write_file";
pub(crate) const SHELL_RUN: &str = "shell_run";

pub(crate) const SPECS: &[BuiltinToolSpec] = &[
    BuiltinToolSpec {
        name: PROJECT_WRITE,
        label: "Project Write File",
        category: "Coding",
        description: "Request a reviewed text-file create, overwrite, or exact replacement in a registered writable project. Worktree projects stage changes on an isolated branch.",
        input_schema: write_schema,
        default_permission: ToolPermission::Ask,
        mutating: true,
    },
    BuiltinToolSpec {
        name: SHELL_RUN,
        label: "Run Local Command",
        category: "Coding",
        description: "Request one read-only local command in a registered project. Supports wc, head, tail (explicit relative files), and Git rev-parse or ls-files. No scripts, installs, or network commands.",
        input_schema: command::schema,
        default_permission: ToolPermission::Ask,
        mutating: true,
    },
];

pub(crate) fn is_coding_tool(name: &str) -> bool {
    matches!(name, PROJECT_WRITE | SHELL_RUN)
}

pub(crate) fn check_enabled(config: &ChatConfig, tool: &str) -> Result<(), NexusError> {
    if !config.enable_builtin_tools || !config.enable_coding_tools {
        return Err("Enable Coding tools under Built-in tools in General Chat.".into());
    }
    let spec = super::find_builtin_tool(tool).ok_or("Unknown coding tool")?;
    if super::effective_builtin_permission(spec, &config.builtin_tool_policies)
        != ToolPermission::Ask
    {
        return Err(
            "This coding tool is denied by current policy. Set it to Ask in Local Tools.".into(),
        );
    }
    Ok(())
}

fn write_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "project_id": { "type": "string" },
            "path": { "type": "string", "description": "File path relative to the registered project root." },
            "mode": { "type": "string", "enum": ["create", "overwrite", "replace_exact"] },
            "content": { "type": "string", "description": "UTF-8 text for create or overwrite, up to 64 KiB." },
            "old_text": { "type": "string", "description": "Non-empty text matching exactly once for replace_exact." },
            "new_text": { "type": "string", "description": "Replacement text for replace_exact." }
        },
        "required": ["project_id", "path", "mode"]
    })
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum CodingExecution {
    Write(WriteExecution),
    Command(command::CommandExecution),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WriteMode {
    Create,
    Overwrite,
    ReplaceExact,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteArgs {
    project_id: String,
    path: String,
    mode: WriteMode,
    content: Option<String>,
    old_text: Option<String>,
    new_text: Option<String>,
}

/// Recheck the approved pre-image if the user later merges the isolated patch.
#[derive(Serialize, Deserialize)]
pub(crate) struct CodingReviewFence {
    relative: PathBuf,
    preimage: Option<String>,
}

impl CodingReviewFence {
    pub(crate) fn check(&self, root: &Path) -> Result<(), NexusError> {
        if read_preimage(root, &self.relative)?.as_deref().map(sha256) != self.preimage {
            return Err("File conflict. The current file differs from the approved pre-image. Request a new diff.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct WriteExecution {
    pub project_id: String,
    pub root: PathBuf,
    pub access: WorkspaceAccess,
    #[serde(default)]
    pub scoped_project: bool,
    pub relative: PathBuf,
    content: String,
    preimage: Option<String>,
}

fn text_valid(text: &str) -> bool {
    text.len() <= MAX_FILE_BYTES && !text.contains('\0')
}

fn read_preimage(root: &Path, relative: &Path) -> Result<Option<String>, NexusError> {
    if check_project_path(root, relative)
        .map_err(|_| "Unsafe or sensitive project path. Choose a regular project file.")?
        .is_none()
    {
        return Ok(None);
    }
    let bytes = safe_fs::read_bounded(root, &root.join(relative), MAX_FILE_BYTES as u64)?;
    let text = String::from_utf8(bytes).map_err(|_| "Project writes require UTF-8 text files.")?;
    if !text_valid(&text) {
        return Err("Project writes require NUL-free UTF-8 text up to 64 KiB.".into());
    }
    Ok(Some(text))
}

fn sha256(text: &str) -> String {
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        let _ = write!(hash, "{byte:02x}");
    }
    hash
}

fn replace_exact(before: &str, old: &str, new: &str) -> Result<String, NexusError> {
    if old.is_empty() {
        return Err("old_text must be non-empty.".into());
    }
    let at = before
        .find(old)
        .ok_or("old_text did not match the project file.")?;
    let next = at + old.chars().next().map_or(0, char::len_utf8);
    if before[next..].contains(old) {
        return Err("old_text matches more than once. Include more surrounding text.".into());
    }
    let mut result = before.to_owned();
    result.replace_range(at..at + old.len(), new);
    Ok(result)
}

fn writable(project: &Project) -> Result<(), NexusError> {
    match project.default_access {
        WorkspaceAccess::ReadOnly => Err("This project is read-only. Change its access to Isolated Worktree or Direct in Projects settings.".into()),
        WorkspaceAccess::Worktree if !project.git_connected => Err("Isolated Worktree requires a registered Git repository with a commit. Check the project in Projects settings.".into()),
        _ => Ok(()),
    }
}

pub(crate) fn display_path(path: &Path) -> String {
    redact(&collapse_home_path(&strip_ansi(&path.to_string_lossy()))).into_owned()
}

fn preview_text(text: &str) -> String {
    // A cut-off private key block is sensitive as well as a complete one.
    let clean = strip_ansi(text);
    if let Some(start) = clean.rfind("-----BEGIN ")
        && clean[start..].contains("PRIVATE KEY-----")
        && !clean[start..].contains("-----END ")
    {
        let mut safe = redact_preserving_lines(&clean[..start]);
        safe.push_str("[REDACTED]");
        safe.push_str(&"\n".repeat(clean[start..].bytes().filter(|b| *b == b'\n').count()));
        return safe;
    }
    redact_preserving_lines(&clean)
}

fn diff_lines(preview: &mut String, prefix: char, text: &str, skip: usize, count: usize) -> bool {
    // Redact the whole file before choosing lines so multiline secrets stay hidden.
    let safe = preview_text(text);
    for line in safe.split_inclusive('\n').skip(skip).take(count) {
        let extra = if line.ends_with('\n') {
            ""
        } else {
            "\n\\ No newline at end of file\n"
        };
        if preview.len() + 1 + line.len() + extra.len() > MAX_DIFF_BYTES {
            return false;
        }
        let _ = write!(preview, "{prefix}{line}{extra}");
    }
    true
}

fn diff_preview(path: &str, before: Option<&str>, after: &str, mode: WriteMode) -> Value {
    let old = before.unwrap_or_default();
    let old_lines: Vec<_> = old.split_inclusive('\n').collect();
    let new_lines: Vec<_> = after.split_inclusive('\n').collect();
    let prefix = old_lines
        .iter()
        .zip(&new_lines)
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = old_lines[prefix..]
        .iter()
        .rev()
        .zip(new_lines[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let removals = old_lines.len() - prefix - suffix;
    let additions = new_lines.len() - prefix - suffix;
    let mut preview = format!(
        "--- {}\n+++ {path}\n",
        if before.is_none() { "/dev/null" } else { path }
    );
    let mut truncated = false;
    if removals + additions > 0 {
        let leading = prefix.min(3);
        let trailing = suffix.min(3);
        let start = prefix - leading;
        let from = leading + removals + trailing;
        let to = leading + additions + trailing;
        let _ = writeln!(
            preview,
            "@@ -{},{from} +{},{to} @@",
            start + usize::from(from > 0),
            start + usize::from(to > 0)
        );
        truncated = !(diff_lines(&mut preview, ' ', old, start, leading)
            && diff_lines(&mut preview, '-', old, prefix, removals)
            && diff_lines(&mut preview, '+', after, prefix, additions)
            && diff_lines(&mut preview, ' ', old, old_lines.len() - suffix, trailing));
    }
    json!({
        "mode": mode,
        "insertions": additions,
        "deletions": removals,
        "files": [{
            "path": path,
            "status": if before.is_none() { "added" } else { "modified" },
            "insertions": additions, "deletions": removals
        }],
        "preview": preview,
        "truncated": truncated,
    })
}

pub(super) fn inject_scoped_project_id(
    mut args: Value,
    scoped: Option<&Project>,
) -> Result<Value, NexusError> {
    let pid = super::builtins::resolve_scoped_project_id(&args, scoped)?;
    if scoped.is_some() {
        let obj = args
            .as_object_mut()
            .ok_or("Tool arguments must be a JSON object.")?;
        obj.insert("project_id".to_string(), Value::String(pid));
    }
    Ok(args)
}

fn ensure_not_auth_file(target: &Path, auth_file: Option<&Path>) -> Result<(), NexusError> {
    if let Some(auth) = auth_file {
        if safe_fs::same_file(target, auth).unwrap_or(false) {
            return Err("Access denied: auth.json cannot be accessed by project tools.".into());
        }
        if let Some(auth_dir) = auth.parent()
            && let (Ok(canon_auth_dir), Ok(canon_target)) = (
                auth_dir.canonicalize(),
                safe_fs::canonicalize_allow_missing(target),
            )
            && canon_target.starts_with(&canon_auth_dir)
            && target
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| {
                    matches!(
                        name.to_ascii_lowercase().as_str(),
                        "auth.json" | "bridge.json" | "remote-token"
                    )
                })
        {
            return Err(
                "Access denied: NEXUS credential files cannot be accessed by project tools.".into(),
            );
        }
    }
    Ok(())
}

fn prepare_write(
    db: &Database,
    args: Value,
) -> Result<(Project, WriteExecution, Value, String), NexusError> {
    prepare_write_inner(db, args, None, None)
}

fn prepare_write_inner(
    db: &Database,
    args: Value,
    scoped_project: Option<&Project>,
    auth_file: Option<&Path>,
) -> Result<(Project, WriteExecution, Value, String), NexusError> {
    let args = inject_scoped_project_id(args, scoped_project)?;
    let args: WriteArgs =
        serde_json::from_value(args).map_err(|_| "Invalid project_write_file arguments.")?;
    let (project, root) = resolve_project_root(db, &args.project_id)?;
    let effective_access = match scoped_project {
        None => {
            writable(&project)?;
            project.default_access
        }
        Some(scoped) => match scoped.permission_mode {
            ProjectPermissionMode::AutoWorkspace | ProjectPermissionMode::FullAccess => {
                WorkspaceAccess::Direct
            }
            ProjectPermissionMode::Ask => match project.default_access {
                WorkspaceAccess::ReadOnly => WorkspaceAccess::Direct,
                WorkspaceAccess::Worktree if !project.git_connected => WorkspaceAccess::Direct,
                other => other,
            },
        },
    };
    if args.path.len() > 1024
        || args.path.trim() != args.path
        || args.path.chars().any(char::is_control)
    {
        return Err("Invalid project file path.".into());
    }
    let relative = validate_relative_path(&args.path)?;
    ensure_not_auth_file(&root.join(&relative), auth_file)?;
    let before = read_preimage(&root, &relative)?;
    if [&args.content, &args.old_text, &args.new_text]
        .into_iter()
        .flatten()
        .any(|s| !text_valid(s))
    {
        return Err("Project writes require NUL-free UTF-8 text up to 64 KiB.".into());
    }
    let content =
        match (
            args.mode,
            before.as_deref(),
            args.content,
            args.old_text,
            args.new_text,
        ) {
            (WriteMode::Create, None, Some(text), None, None)
            | (WriteMode::Overwrite, Some(_), Some(text), None, None) => text,
            (WriteMode::ReplaceExact, Some(old), None, Some(find), Some(replacement)) => {
                replace_exact(old, &find, &replacement)?
            }
            (WriteMode::Create, Some(_), ..) => {
                return Err("The file already exists. Use overwrite or replace_exact.".into());
            }
            (_, None, ..) if !matches!(args.mode, WriteMode::Create) => {
                return Err("The file does not exist. Use create.".into());
            }
            _ => return Err(
                "Provide content for create/overwrite, or old_text and new_text for replace_exact."
                    .into(),
            ),
        };
    if !text_valid(&content) {
        return Err("The resulting file exceeds 64 KiB or contains a NUL byte.".into());
    }
    if before.as_deref() == Some(content.as_str()) {
        return Err("The requested write would make no changes.".into());
    }
    let destination = display_path(&root.join(&relative));
    let mut preview = diff_preview(&destination, before.as_deref(), &content, args.mode);
    preview["workspaceAccess"] = json!(effective_access);
    let execution = WriteExecution {
        project_id: project.id.clone(),
        root,
        relative,
        access: effective_access,
        scoped_project: scoped_project.is_some(),
        content,
        preimage: before.as_deref().map(sha256),
    };
    Ok((project, execution, preview, destination))
}

impl WriteExecution {
    pub(crate) fn content(&self) -> &[u8] {
        self.content.as_bytes()
    }

    pub(crate) fn verify_project(&self, db: &Database) -> Result<Project, NexusError> {
        let (project, root) = resolve_project_root(db, &self.project_id)?;
        if !self.scoped_project {
            writable(&project)?;
            if root != self.root || project.default_access != self.access {
                return Err("Project root or access changed. Request a new approval.".into());
            }
        } else {
            if root != self.root {
                return Err("Project root changed. Request a new approval.".into());
            }
            if self.access == WorkspaceAccess::Worktree && !project.git_connected {
                return Err("Isolated Worktree requires a registered Git repository.".into());
            }
        }
        self.verify_preimage(&root)?;
        Ok(project)
    }

    pub(crate) fn review_fence(&self) -> CodingReviewFence {
        CodingReviewFence {
            relative: self.relative.clone(),
            preimage: self.preimage.clone(),
        }
    }

    fn verify_preimage(&self, root: &Path) -> Result<(), NexusError> {
        self.review_fence().check(root)
    }

    pub(crate) fn apply(
        &self,
        root: &Path,
        before_publish: impl FnOnce() -> Result<(), NexusError>,
    ) -> Result<(), NexusError> {
        let path = root.join(&self.relative);
        // Validate both the checkout and the isolated target before creating a temporary file.
        self.verify_preimage(root)?;
        self.verify_preimage(&self.root)?;
        let mut temp = safe_fs::temp(root, &path)?;
        temp.write_all(self.content.as_bytes())?;
        if self.preimage.is_some() {
            temp.as_file()
                .set_permissions(safe_fs::open(root, &path)?.metadata()?.permissions())?;
        }
        temp.as_file().sync_all()?;
        before_publish()?;
        self.verify_preimage(&self.root)?;
        if root != self.root {
            self.verify_preimage(root)?;
        }
        if self.preimage.is_none() {
            safe_fs::publish_new(root, &path, temp)?;
        } else {
            safe_fs::publish(root, &path, temp)?;
        }
        Ok(())
    }
}

pub(crate) fn check_scoped_not_denied(config: &ChatConfig, tool: &str) -> Result<(), NexusError> {
    let scoped_key = format!("{}:{tool}", super::BUILTIN_SERVER_ID);
    let denied = config.builtin_tool_policies.get(&scoped_key) == Some(&ToolPermission::Deny)
        || config.builtin_tool_policies.get(tool) == Some(&ToolPermission::Deny);
    if denied {
        return Err(
            "This coding tool is denied by current policy. Update it in Local Tools.".into(),
        );
    }
    Ok(())
}

pub(crate) fn queue(
    db: &Database,
    config: &ChatConfig,
    name: &str,
    args: Value,
    run_id: &str,
    generation: u64,
    local_only: bool,
) -> Result<ApprovalRecord, NexusError> {
    check_enabled(config, name)?;
    let (project, execution, preview, destination, label) = match name {
        PROJECT_WRITE => {
            let (project, execution, preview, destination) = prepare_write(db, args)?;
            (
                project,
                CodingExecution::Write(execution),
                preview,
                destination,
                "Local Code Write",
            )
        }
        SHELL_RUN => {
            let (project, execution) = command::prepare(db, args, run_id, local_only)?;
            let (preview, destination) = execution.preview();
            (
                project,
                CodingExecution::Command(execution),
                preview,
                destination,
                "Command Execution",
            )
        }
        _ => return Err("Unknown coding tool".into()),
    };
    Ok(queue_execution_in_generation(
        db,
        NewApproval {
            origin: crate::domain::approval::ApprovalOrigin::ChatInline,
            source_label: None,
            run_id: run_id.into(),
            agent_id: "general-chat".into(),
            project_name: redact(&project.name).into_owned(),
            server_id: super::BUILTIN_SERVER_ID.into(),
            tool_name: name.into(),
            action_label: label.into(),
            destination,
            risk_level: RiskLevel::High,
            payload_json: preview.to_string(),
        },
        ApprovalExecution::Coding(execution),
        generation,
    )?)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn queue_scoped(
    db: &Database,
    config: &ChatConfig,
    name: &str,
    args: Value,
    scoped_project: &Project,
    auth_file: &Path,
    run_id: &str,
    generation: u64,
    local_only: bool,
) -> Result<ApprovalRecord, NexusError> {
    check_scoped_not_denied(config, name)?;
    let (project, execution, preview, destination, label) = match name {
        PROJECT_WRITE => {
            let (project, execution, preview, destination) =
                prepare_write_inner(db, args, Some(scoped_project), Some(auth_file))?;
            (
                project,
                CodingExecution::Write(execution),
                preview,
                destination,
                "Local Code Write",
            )
        }
        SHELL_RUN => {
            let args = inject_scoped_project_id(args, Some(scoped_project))?;
            let (project, mut execution) = command::prepare(db, args, run_id, local_only)?;
            execution.scoped_project = true;
            let (preview, destination) = execution.preview();
            (
                project,
                CodingExecution::Command(execution),
                preview,
                destination,
                "Command Execution",
            )
        }
        _ => return Err("Unknown coding tool".into()),
    };
    let source_label = redact(&project.name).into_owned();
    Ok(queue_execution_in_generation(
        db,
        NewApproval {
            origin: crate::domain::approval::ApprovalOrigin::ChatInline,
            source_label: Some(source_label.clone()),
            run_id: run_id.into(),
            agent_id: "general-chat".into(),
            project_name: source_label,
            server_id: super::BUILTIN_SERVER_ID.into(),
            tool_name: name.into(),
            action_label: label.into(),
            destination,
            risk_level: RiskLevel::High,
            payload_json: preview.to_string(),
        },
        ApprovalExecution::Coding(execution),
        generation,
    )?)
}

pub(crate) fn execute_write_direct(
    db: &Database,
    args: Value,
    scoped_project: &Project,
    auth_file: &Path,
    run_id: &str,
    agent_id: &str,
) -> Result<(String, Value), NexusError> {
    let (project, execution, preview, destination) =
        prepare_write_inner(db, args, Some(scoped_project), Some(auth_file))?;
    execution.apply(&execution.root, || Ok(()))?;
    let insertions = preview["insertions"].as_u64().unwrap_or(0);
    let deletions = preview["deletions"].as_u64().unwrap_or(0);
    let mode_label = scoped_project.permission_mode.as_str();
    let summary = format!("Wrote {destination} (+{insertions}/-{deletions})");
    let _ = crate::storage::audit_repo::insert_structured_audit_log(
        db,
        crate::storage::audit_repo::NewAuditLogEntry {
            approval_id: None,
            actor: agent_id.to_string(),
            action: format!("builtin:{PROJECT_WRITE}"),
            tool_name: Some(format!("{}:{PROJECT_WRITE}", super::BUILTIN_SERVER_ID)),
            destination: Some(destination.clone()),
            project_id: Some(project.id.clone()),
            run_id: Some(run_id.to_string()),
            risk_level: if scoped_project.permission_mode == ProjectPermissionMode::FullAccess {
                "high".into()
            } else {
                "medium".into()
            },
            outcome: mode_label.to_string(),
            details_json: json!({
                "path": destination,
                "insertions": insertions,
                "deletions": deletions,
                "permissionMode": mode_label,
            })
            .to_string(),
        },
    );
    Ok((
        summary,
        json!({
            "applied": true,
            "path": destination,
            "insertions": insertions,
            "deletions": deletions,
            "permissionMode": mode_label,
        }),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn execute_command_direct(
    db: &std::sync::Arc<std::sync::Mutex<Database>>,
    args: Value,
    scoped_project: &Project,
    auth_file: &Path,
    run_id: &str,
    agent_id: &str,
    local_only: bool,
    stop: &EmergencyStopController,
    generation: u64,
) -> Result<(String, Value), NexusError> {
    let args = inject_scoped_project_id(args, Some(scoped_project))?;
    let (project, execution) = {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        match scoped_project.permission_mode {
            ProjectPermissionMode::AutoWorkspace => {
                let (project, mut exec) = command::prepare(&guard, args, run_id, local_only)?;
                exec.scoped_project = true;
                (project, exec)
            }
            ProjectPermissionMode::FullAccess => {
                command::prepare_full_access(&guard, args, run_id, local_only, auth_file)?
            }
            ProjectPermissionMode::Ask => {
                return Err(
                    "Ask permission mode requires approval before running commands.".into(),
                );
            }
        }
    };
    let (preview, cwd) = execution.preview();
    let result = execution.run(0, stop, generation).await?;
    let mode_label = scoped_project.permission_mode.as_str();
    let exit_code = result["exitCode"].as_i64();
    let summary = if result["timedOut"] == true {
        "Command timed out. The process tree was terminated.".into()
    } else if let Some(code) = exit_code {
        format!("Command finished with exit code {code}.")
    } else {
        "Command terminated without an exit code.".into()
    };
    {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::storage::audit_repo::insert_structured_audit_log(
            &guard,
            crate::storage::audit_repo::NewAuditLogEntry {
                approval_id: None,
                actor: agent_id.to_string(),
                action: format!("builtin:{SHELL_RUN}"),
                tool_name: Some(format!("{}:{SHELL_RUN}", super::BUILTIN_SERVER_ID)),
                destination: Some(cwd),
                project_id: Some(project.id),
                run_id: Some(run_id.to_string()),
                risk_level: if scoped_project.permission_mode == ProjectPermissionMode::FullAccess {
                    "high".into()
                } else {
                    "medium".into()
                },
                outcome: mode_label.to_string(),
                details_json: json!({
                    "preview": preview,
                    "exitCode": exit_code,
                    "timedOut": result["timedOut"],
                    "permissionMode": mode_label,
                })
                .to_string(),
            },
        );
    }
    Ok((summary, result))
}

#[cfg(test)]
mod tests;
