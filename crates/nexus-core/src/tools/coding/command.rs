//! A closed set of inspection commands. Programs that load project scripts or
//! package hooks require stronger workspace isolation before joining this list.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;

use super::{display_path, preview_text};
use crate::{
    NexusError,
    db::Database,
    domain::{project::Project, prompt_boundary::wrap_untrusted_tool_output},
    governance::limits::EmergencyStopController,
    orchestrator::process::ManagedProcess,
    redact::redact,
    storage::safe_fs,
    tools::project_fs::{resolve_project_file, resolve_project_root},
};

const MAX_OUTPUT: usize = 16 * 1024;
const DEFAULT_TIMEOUT: u64 = 20;

pub(super) fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "project_id": { "type": "string" },
            "program": { "type": "string", "enum": ["wc", "head", "tail", "git"] },
            "args": { "type": "array", "maxItems": 32, "items": { "type": "string" } },
            "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 60, "default": DEFAULT_TIMEOUT }
        },
        "required": ["project_id", "program"]
    })
}

pub(crate) fn full_access_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "project_id": { "type": "string" },
            "program": { "type": "string", "description": "Local executable name (bare name, no path separators)." },
            "args": { "type": "array", "maxItems": 64, "items": { "type": "string" } },
            "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 60, "default": DEFAULT_TIMEOUT }
        },
        "required": ["program"]
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandArgs {
    project_id: String,
    program: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default = "default_timeout")]
    timeout_secs: u64,
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct CommandExecution {
    project_id: String,
    root: PathBuf,
    cwd: PathBuf,
    worktree_run: Option<String>,
    program: String,
    executable: PathBuf,
    args: Vec<String>,
    timeout_secs: u64,
    pub(crate) local_only: bool,
    #[serde(default)]
    pub(crate) scoped_project: bool,
    #[serde(default)]
    full_access: bool,
}

const PRIVILEGED_PROGRAMS: &[&str] = &["sudo", "su", "doas", "pkexec"];
const NETWORK_PROGRAMS: &[&str] = &[
    "curl", "wget", "ssh", "scp", "rsync", "nc", "ncat", "telnet", "ftp",
];
const GIT_NETWORK_SUBCOMMANDS: &[&str] = &["push", "pull", "fetch", "clone", "ls-remote"];
const SAFE_FULL_ACCESS_ENV: &[&str] = &["PATH", "TMPDIR", "TEMP", "TMP"];

fn resolve_full_access_program(program: &str) -> Result<PathBuf, NexusError> {
    if let Ok(found) = system_program(program) {
        return Ok(found);
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if !dir.is_absolute() {
                continue;
            }
            #[cfg(windows)]
            let candidate = {
                let p = dir.join(program);
                if p.is_file() {
                    p
                } else {
                    dir.join(format!("{program}.exe"))
                }
            };
            #[cfg(not(windows))]
            let candidate = dir.join(program);
            if let Ok(canonical) = candidate.canonicalize()
                && canonical.is_file()
            {
                return Ok(canonical);
            }
        }
    }
    Err(format!("Executable `{program}` was not found on PATH.").into())
}

fn arg_references_blocked_secret(cwd: &Path, arg: &str, auth_file: &Path) -> bool {
    let lower = arg.to_ascii_lowercase();
    if lower.contains("auth.json")
        || lower.contains("bridge.json")
        || lower.contains("remote-token")
    {
        return true;
    }
    if let Some(config_dir) = auth_file.parent() {
        let dir_str = config_dir.to_string_lossy().to_ascii_lowercase();
        let auth_str = auth_file.to_string_lossy().to_ascii_lowercase();
        if (!auth_str.is_empty() && lower.contains(&auth_str))
            || (!dir_str.is_empty() && lower.contains(&dir_str))
        {
            return true;
        }
        if let Ok(canon_cfg) = config_dir.canonicalize() {
            let canon_str = canon_cfg.to_string_lossy().to_ascii_lowercase();
            if !canon_str.is_empty() && lower.contains(&canon_str) {
                return true;
            }
        }
    }
    if arg.contains("..") {
        let candidate = Path::new(arg);
        if candidate
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            let joined = if candidate.is_absolute() {
                candidate.to_path_buf()
            } else {
                cwd.join(candidate)
            };
            if let (Ok(canon_cwd), Ok(canon_target)) = (
                cwd.canonicalize(),
                safe_fs::canonicalize_allow_missing(&joined),
            ) && !canon_target.starts_with(&canon_cwd)
            {
                return true;
            }
        }
    }
    false
}

pub(super) fn prepare_full_access(
    db: &Database,
    args: Value,
    run: &str,
    local_only: bool,
    auth_file: &Path,
) -> Result<(Project, CommandExecution), NexusError> {
    let args: CommandArgs =
        serde_json::from_value(args).map_err(|_| "Invalid shell_run arguments.")?;
    let program = args.program.trim().to_string();
    if program.is_empty()
        || program.len() > 128
        || program.contains(['/', '\\', '\0'])
        || program.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Program must be a bare executable name without path separators.".into());
    }
    let program_lower = program.to_ascii_lowercase();
    if PRIVILEGED_PROGRAMS.contains(&program_lower.as_str()) {
        return Err(format!("Privilege escalation command `{program}` is blocked.").into());
    }
    if local_only {
        if NETWORK_PROGRAMS.contains(&program_lower.as_str()) {
            return Err(NexusError::LocalOnlyPolicyBlocked(format!(
                "Network command `{program}` blocked by Local-only privacy mode."
            )));
        }
        if program_lower == "git"
            && args
                .args
                .iter()
                .find(|a| !a.starts_with('-'))
                .is_some_and(|sub| {
                    GIT_NETWORK_SUBCOMMANDS.contains(&sub.to_ascii_lowercase().as_str())
                })
        {
            return Err(NexusError::LocalOnlyPolicyBlocked(
                "Network git subcommand blocked by Local-only privacy mode.".into(),
            ));
        }
    }
    if !(1..=60).contains(&args.timeout_secs)
        || args.args.len() > 64
        || args.args.iter().any(|arg| {
            arg.len() > 2048
                || arg
                    .chars()
                    .any(|c| c == '\0' || (c.is_control() && c != '\n' && c != '\t'))
        })
    {
        return Err(
            "Invalid command arguments or timeout. Use a timeout from 1 to 60 seconds.".into(),
        );
    }

    let (project, root) = resolve_project_root(db, &args.project_id)?;
    let worktree = active_worktree(db, &project.id, run)?;
    let worktree_run = worktree.as_ref().map(|_| run.to_owned());
    let cwd = worktree.unwrap_or_else(|| root.clone());
    for arg in &args.args {
        if arg_references_blocked_secret(&cwd, arg, auth_file) {
            return Err(
                "Access denied: command argument references NEXUS credentials or escapes the project root."
                    .into(),
            );
        }
    }
    let executable = resolve_full_access_program(&program)?;
    let project_id = project.id.clone();
    Ok((
        project,
        CommandExecution {
            project_id,
            root,
            cwd,
            worktree_run,
            executable,
            program,
            args: args.args,
            timeout_secs: args.timeout_secs,
            local_only,
            scoped_project: true,
            full_access: true,
        },
    ))
}

fn system_program(program: &str) -> Result<PathBuf, NexusError> {
    #[cfg(unix)]
    let candidates = ["/usr/bin", "/bin", "/usr/local/bin", "/opt/homebrew/bin"]
        .map(|dir| Path::new(dir).join(program));
    #[cfg(windows)]
    let candidates = [
        Path::new(r"C:\Program Files\Git\cmd"),
        Path::new(r"C:\Program Files\Git\bin"),
        Path::new(r"C:\Program Files (x86)\Git\cmd"),
        Path::new(r"C:\Program Files\Git\mingw64\bin"),
        Path::new(r"C:\Program Files\Git\usr\bin"),
        Path::new(r"C:\Program Files (x86)\Git\mingw32\bin"),
        Path::new(r"C:\Program Files (x86)\Git\usr\bin"),
    ]
    .map(|dir| dir.join(format!("{program}.exe")));
    #[cfg(not(any(unix, windows)))]
    let candidates: [PathBuf; 0] = [];

    candidates
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .find(|path| path.is_file())
        .ok_or_else(|| {
            "The allowlisted executable was not found in a trusted system directory.".into()
        })
}

fn validate_files(cwd: &Path, args: &[String]) -> Result<(), NexusError> {
    if args.is_empty() {
        return Err("This command requires explicit project file arguments.".into());
    }
    for arg in args {
        if arg.starts_with('-') || arg.trim() != arg || arg.contains(['*', '?', '[', ']']) {
            return Err("Command paths must be literal relative project files.".into());
        }
        resolve_project_file(cwd, arg)?;
    }
    Ok(())
}

fn validate(cwd: &Path, program: &str, args: &[String], timeout: u64) -> Result<(), NexusError> {
    if !(1..=60).contains(&timeout)
        || args.len() > 32
        || args
            .iter()
            .any(|arg| arg.len() > 1024 || arg.chars().any(char::is_control))
    {
        return Err(
            "Invalid command arguments or timeout. Use a timeout from 1 to 60 seconds.".into(),
        );
    }
    match (program, args) {
        ("wc", args) => {
            let files = match args {
                [flag, rest @ ..] if ["--", "-l", "-w", "-c", "-m"].contains(&flag.as_str()) => rest,
                _ => args,
            };
            validate_files(cwd, files)
        }
        ("head" | "tail", [flag, count, files @ ..]) if flag == "-n" => {
            if !count.bytes().all(|b| b.is_ascii_digit())
                || !count.parse::<u32>().is_ok_and(|n| (1..=250).contains(&n))
            {
                return Err("Use a positive line count up to 250.".into());
            }
            validate_files(cwd, files)
        }
        ("head" | "tail", files) => validate_files(cwd, files),
        ("git", [operation, flag]) if operation == "rev-parse"
            && ["--show-toplevel", "--is-inside-work-tree", "--show-prefix", "HEAD"].contains(&flag.as_str()) => {
            validate_git_root(cwd)
        }
        ("git", [operation, separator, files @ ..]) if operation == "ls-files" && separator == "--" => {
            validate_git_root(cwd)?;
            validate_files(cwd, files)
        }
        ("git", _) => Err("Git allows rev-parse with a supported inspection argument, or ls-files -- followed by explicit project files.".into()),
        _ => Err("Command denied. Only allowlisted local inspection programs can run. Scripts, package installs, and network commands are blocked, including in Local-only mode.".into()),
    }
}

fn validate_git_root(cwd: &Path) -> Result<(), NexusError> {
    if safe_fs::check(cwd, &cwd.join(".git"))?.is_none() {
        return Err("Git commands require the registered Git repository root.".into());
    }
    Ok(())
}

fn active_worktree(
    db: &Database,
    project_id: &str,
    run: &str,
) -> Result<Option<PathBuf>, NexusError> {
    let tree = db.open_worktrees()?.into_iter().find(|tree| {
        tree.run_id == run && tree.project_id == project_id && tree.status == "active"
    });
    tree.map(|tree| {
        let path = tree.manager.path;
        if !safe_fs::check(&path, &path)?.is_some_and(|metadata| metadata.is_dir())
            || path.canonicalize()? != path
        {
            return Err("The active project worktree is no longer available.".into());
        }
        Ok(path)
    })
    .transpose()
}

pub(super) fn prepare(
    db: &Database,
    args: Value,
    run: &str,
    local_only: bool,
) -> Result<(Project, CommandExecution), NexusError> {
    let args: CommandArgs =
        serde_json::from_value(args).map_err(|_| "Invalid shell_run arguments.")?;
    let (project, root) = resolve_project_root(db, &args.project_id)?;
    let worktree = active_worktree(db, &project.id, run)?;
    let worktree_run = worktree.as_ref().map(|_| run.to_owned());
    let cwd = worktree.unwrap_or_else(|| root.clone());
    validate(&cwd, &args.program, &args.args, args.timeout_secs)?;
    let executable = system_program(&args.program)?;
    let project_id = project.id.clone();
    Ok((
        project,
        CommandExecution {
            project_id,
            root,
            cwd,
            worktree_run,
            executable,
            program: args.program,
            args: args.args,
            timeout_secs: args.timeout_secs,
            local_only,
            scoped_project: false,
            full_access: false,
        },
    ))
}

impl CommandExecution {
    pub(crate) fn verify(&self, db: &Database) -> Result<(), NexusError> {
        let (_, root) = resolve_project_root(db, &self.project_id)?;
        let cwd = match self.worktree_run.as_deref() {
            Some(run) => active_worktree(db, &self.project_id, run)?
                .ok_or("The approved worktree session has ended.")?,
            None => root.clone(),
        };
        if self.root != root || self.cwd != cwd || self.executable != system_program(&self.program)?
        {
            return Err(
                "Project root or executable changed. Request a new command approval.".into(),
            );
        }
        validate(&cwd, &self.program, &self.args, self.timeout_secs)
    }

    pub(crate) fn preview(&self) -> (Value, String) {
        let cwd = display_path(&self.cwd);
        let args: Vec<_> = self
            .args
            .iter()
            .map(|arg| redact(arg).into_owned())
            .collect();
        (
            json!({
                "program": self.program,
                "args": args,
                "cwd": cwd,
                "timeoutSecs": self.timeout_secs,
                "strippedEnv": true,
            }),
            cwd,
        )
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.executable);
        self.configure(&mut cmd);
        cmd
    }

    fn configure(&self, cmd: &mut Command) {
        cmd.current_dir(&self.cwd)
            .env_clear()
            .env("LC_ALL", "C")
            .env("TERM", "dumb");
        if self.full_access {
            for key in SAFE_FULL_ACCESS_ENV {
                if let Some(val) = std::env::var_os(key) {
                    cmd.env(key, val);
                }
            }
            #[cfg(windows)]
            for key in ["SystemRoot", "ComSpec", "PATHEXT"] {
                if let Some(val) = std::env::var_os(key) {
                    cmd.env(key, val);
                }
            }
        } else {
            // Windows needs SystemRoot for some system DLLs and Git installations.
            #[cfg(windows)]
            if let Some(root) = std::env::var_os("SystemRoot") {
                cmd.env("SystemRoot", root);
            }
        }
        if self.program == "git" {
            let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
            cmd.env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", null)
                .env("GIT_TERMINAL_PROMPT", "0")
                .env("GIT_NO_LAZY_FETCH", "1")
                .env("GIT_LITERAL_PATHSPECS", "1")
                .args([
                    "--no-pager",
                    "--no-optional-locks",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "protocol.allow=never",
                ]);
        }
        cmd.args(&self.args);
    }

    pub(crate) async fn run(
        &self,
        approval_id: i64,
        stop: &EmergencyStopController,
        generation: u64,
    ) -> Result<Value, NexusError> {
        let fence = stop.fence();
        stop.check_generation(generation)?;
        let mut process = ManagedProcess::spawn(
            self.command(),
            format!("coding-command-{approval_id}"),
            Duration::from_millis(250),
            Some(stop.process_registry().clone()),
        )?;
        capture(
            &mut process,
            &fence.token,
            Duration::from_secs(self.timeout_secs),
        )
        .await
    }
}

async fn capture(
    process: &mut ManagedProcess,
    token: &CancellationToken,
    limit: Duration,
) -> Result<Value, NexusError> {
    let started = Instant::now();
    let stdout = process.take_stdout().ok_or("Missing command stdout.")?;
    let stderr = process.take_stderr().ok_or("Missing command stderr.")?;
    let mut output = BoundedOutput::default();
    let mut errors = BoundedOutput::default();
    let completed = tokio::select! {
        biased;
        _ = token.cancelled() => {
            process.terminate_and_wait().await?;
            return Err(NexusError::EmergencyStopped("Command execution cancelled.".into()));
        }
        result = tokio::time::timeout(limit, async {
            tokio::try_join!(output.drain(stdout), errors.drain(stderr))?;
            process.wait().await
        }) => result,
    };
    let (status, timed_out) = match completed {
        Ok(Ok(status)) => (Some(status), false),
        Ok(Err(err)) => {
            process.terminate_and_wait().await?;
            return Err(err.into());
        }
        Err(_) => (process.terminate_and_wait().await?, true),
    };
    if token.is_cancelled() {
        return Err(NexusError::EmergencyStopped(
            "Command execution cancelled.".into(),
        ));
    }
    let (stdout, stdout_truncated) = output.safe_text();
    let (stderr, stderr_truncated) = errors.safe_text();
    Ok(json!({
        "exitCode": status.and_then(|status| status.code()),
        "durationMs": started.elapsed().as_millis(),
        "timedOut": timed_out,
        "stdout": stdout,
        "stderr": stderr,
        "stdoutTruncated": stdout_truncated,
        "stderrTruncated": stderr_truncated,
    }))
}

#[derive(Default)]
struct BoundedOutput {
    bytes: Vec<u8>,
    truncated: bool,
}

impl BoundedOutput {
    async fn drain(&mut self, mut pipe: impl AsyncRead + Unpin) -> std::io::Result<()> {
        let mut chunk = [0; 4096];
        loop {
            let read = pipe.read(&mut chunk).await?;
            if read == 0 {
                return Ok(());
            }
            let retain = read.min(MAX_OUTPUT.saturating_sub(self.bytes.len()));
            self.bytes.extend_from_slice(&chunk[..retain]);
            self.truncated |= retain < read;
        }
    }

    fn safe_text(&self) -> (String, bool) {
        let mut safe = preview_text(&String::from_utf8_lossy(&self.bytes));
        safe.retain(|c| !c.is_control() || matches!(c, '\n' | '\t'));
        // The boundary is escaped after this cap. Keep room for its escaping and tags.
        let mut end = safe.len().min(MAX_OUTPUT / 2);
        while !safe.is_char_boundary(end) {
            end -= 1;
        }
        let truncated = self.truncated || end < safe.len();
        if truncated {
            safe.truncate(end);
            safe.push_str("\n[Output truncated]");
        }
        (wrap_untrusted_tool_output(&safe), truncated)
    }
}

#[cfg(test)]
mod tests;
