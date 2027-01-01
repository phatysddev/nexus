use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use tokio::process::{Child, ChildStderr, ChildStdout, Command};

use crate::redact::redact;

#[cfg(windows)]
mod win_job {
    use std::ffi::c_void;
    use std::os::windows::io::RawHandle;

    pub type Handle = *mut c_void;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    unsafe extern "system" {
        fn CreateJobObjectW(lp_job_attributes: *mut c_void, lp_name: *const u16) -> Handle;
        fn SetInformationJobObject(
            h_job: Handle,
            job_object_information_class: i32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(h_job: Handle, h_process: Handle) -> i32;
        fn TerminateJobObject(h_job: Handle, u_exit_code: u32) -> i32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    pub struct WinJobHandle(isize);

    impl WinJobHandle {
        pub fn create_and_assign(process_handle: RawHandle) -> std::io::Result<Self> {
            unsafe {
                let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }

                let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
                info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&info as *const JobObjectExtendedLimitInformation).cast(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                );
                if ok == 0 {
                    let err = std::io::Error::last_os_error();
                    CloseHandle(job);
                    return Err(err);
                }

                let assigned = AssignProcessToJobObject(job, process_handle.cast());
                if assigned == 0 {
                    let err = std::io::Error::last_os_error();
                    CloseHandle(job);
                    return Err(err);
                }

                Ok(Self(job as isize))
            }
        }

        pub fn terminate(&self) -> std::io::Result<()> {
            if self.0 == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "invalid Win32 Job Object handle",
                ));
            }
            let rc = unsafe { TerminateJobObject(self.0 as Handle, 1) };
            super::check_terminate_job_result(rc, std::io::Error::last_os_error)
        }
    }

    impl Drop for WinJobHandle {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    CloseHandle(self.0 as Handle);
                }
                self.0 = 0;
            }
        }
    }
}

/// Verifies a Win32 `TerminateJobObject` return code (`0` indicates failure).
#[cfg(any(windows, test))]
pub(crate) fn check_terminate_job_result(
    rc: i32,
    os_error: impl FnOnce() -> std::io::Error,
) -> std::io::Result<()> {
    if rc == 0 { Err(os_error()) } else { Ok(()) }
}

/// Fail-closed guard for Windows Job Object creation/assignment: if supervision
/// cannot be attached, terminates the spawned child immediately and returns an error.
#[cfg(any(windows, test))]
pub(crate) fn check_win_job_assignment<T>(
    assigned: std::io::Result<T>,
    kill_child: impl FnOnce(),
) -> std::io::Result<T> {
    match assigned {
        Ok(job) => Ok(job),
        Err(err) => {
            kill_child();
            Err(std::io::Error::new(
                err.kind(),
                format!(
                    "failed to attach child process to Win32 Job Object; terminated unsupervised child: {}",
                    redact(&err.to_string())
                ),
            ))
        }
    }
}

#[cfg(unix)]
pub(crate) fn is_safe_target_pgid(pgid: libc::pid_t, current_pgid: libc::pid_t) -> bool {
    pgid > 1 && pgid != current_pgid
}

#[cfg(unix)]
fn current_process_pgid() -> libc::pid_t {
    unsafe { libc::getpgrp() }
}

/// Cross-platform handle to a spawned process tree (PGID on Unix, Job Object on Windows).
pub struct ProcessHandle {
    run_id: String,
    pid: u32,
    #[cfg(not(windows))]
    graceful_shutdown: Duration,
    terminated: AtomicBool,
    reaped: AtomicBool,
    #[cfg(unix)]
    pgid: libc::pid_t,
    #[cfg(windows)]
    job: Mutex<Option<win_job::WinJobHandle>>,
}

impl ProcessHandle {
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    #[cfg(unix)]
    fn send_signal(&self, sig: libc::c_int) -> bool {
        if !is_safe_target_pgid(self.pgid, current_process_pgid()) {
            tracing::warn!(
                run_id = %self.run_id,
                pgid = self.pgid,
                "refused to signal unsafe process group id"
            );
            return false;
        }
        // Negative PGID targets the entire process group (parent + grandchildren).
        let rc = unsafe { libc::kill(-self.pgid, sig) };
        rc == 0
    }

    #[cfg(unix)]
    fn is_group_alive(&self) -> bool {
        if !is_safe_target_pgid(self.pgid, current_process_pgid()) {
            return false;
        }
        let rc = unsafe { libc::kill(-self.pgid, 0) };
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// Gracefully terminates the entire process tree (`SIGTERM` -> wait -> `SIGKILL` on Unix,
    /// `TerminateJobObject` on Windows).
    pub async fn terminate_async(&self) -> bool {
        if self.reaped.load(Ordering::Acquire) {
            return false;
        }
        let first = !self.terminated.swap(true, Ordering::AcqRel);

        #[cfg(unix)]
        {
            if first {
                let _ = self.send_signal(libc::SIGTERM);
            }
            let deadline = Instant::now() + self.graceful_shutdown;
            while Instant::now() < deadline {
                if self.reaped.load(Ordering::Acquire) || !self.is_group_alive() {
                    return first;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            if !self.reaped.load(Ordering::Acquire) && self.is_group_alive() {
                let _ = self.send_signal(libc::SIGKILL);
            }
            first
        }

        #[cfg(windows)]
        {
            let mut guard = self.job.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = guard.take() {
                if let Err(err) = job.terminate() {
                    tracing::warn!(
                        run_id = %self.run_id,
                        error = %redact(&err.to_string()),
                        "TerminateJobObject failed during async shutdown"
                    );
                }
                drop(job);
            }
            first
        }

        #[cfg(not(any(unix, windows)))]
        {
            let _ = self.graceful_shutdown;
            first
        }
    }

    /// Triggers immediate non-blocking tree termination, spawning a background escalation
    /// watcher on Unix to force-kill after `graceful_shutdown` if needed.
    pub fn terminate_nonblocking(self: &Arc<Self>) -> bool {
        if self.reaped.load(Ordering::Acquire) {
            return false;
        }
        let first = !self.terminated.swap(true, Ordering::AcqRel);

        #[cfg(unix)]
        {
            let sent = self.send_signal(libc::SIGTERM);
            if sent && self.is_group_alive() {
                let handle = Arc::clone(self);
                std::thread::spawn(move || {
                    let deadline = Instant::now() + handle.graceful_shutdown;
                    while Instant::now() < deadline {
                        if handle.reaped.load(Ordering::Acquire) || !handle.is_group_alive() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    if !handle.reaped.load(Ordering::Acquire) && handle.is_group_alive() {
                        let _ = handle.send_signal(libc::SIGKILL);
                    }
                });
            }
            first && sent
        }

        #[cfg(windows)]
        {
            let mut guard = self.job.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = guard.take() {
                let terminated_ok = match job.terminate() {
                    Ok(()) => true,
                    Err(err) => {
                        tracing::warn!(
                            run_id = %self.run_id,
                            error = %redact(&err.to_string()),
                            "TerminateJobObject failed during non-blocking shutdown"
                        );
                        false
                    }
                };
                drop(job);
                return first && terminated_ok;
            }
            false
        }

        #[cfg(not(any(unix, windows)))]
        {
            let _ = self.graceful_shutdown;
            first
        }
    }

    fn force_kill_sync(&self) {
        if self.reaped.load(Ordering::Acquire) {
            return;
        }
        self.terminated.store(true, Ordering::Release);

        #[cfg(unix)]
        {
            if self.is_group_alive() {
                let _ = self.send_signal(libc::SIGKILL);
            }
        }

        #[cfg(windows)]
        {
            let mut guard = self.job.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = guard.take() {
                if let Err(err) = job.terminate() {
                    tracing::warn!(
                        run_id = %self.run_id,
                        error = %redact(&err.to_string()),
                        "TerminateJobObject failed during force kill"
                    );
                }
                drop(job);
            }
        }
    }
}

/// Thread-safe registry of active supervised process handles keyed by `run_id`.
#[derive(Default)]
pub struct ProcessRegistry {
    handles: Mutex<HashMap<String, Arc<ProcessHandle>>>,
}

impl ProcessRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, run_id: String, handle: Arc<ProcessHandle>) {
        self.handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(run_id, handle);
    }

    pub fn unregister(&self, run_id: &str) {
        self.handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
    }

    pub fn active_count(&self) -> usize {
        self.handles.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn stop_run(&self, run_id: &str) -> bool {
        let handle = self
            .handles
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
        match handle {
            Some(h) => h.terminate_nonblocking(),
            None => false,
        }
    }

    pub fn stop_runs_for_task(&self, task_id: &str) -> usize {
        let prefix = format!("{task_id}-run-");
        let matching: Vec<Arc<ProcessHandle>> = {
            let mut guard = self.handles.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<String> = guard
                .keys()
                .filter(|k| *k == task_id || k.starts_with(&prefix))
                .cloned()
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        matching
            .into_iter()
            .filter(|h| h.terminate_nonblocking())
            .count()
    }

    pub fn stop_all(&self) -> usize {
        let drained: Vec<Arc<ProcessHandle>> = {
            let mut guard = self.handles.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().map(|(_, h)| h).collect()
        };
        drained
            .into_iter()
            .filter(|h| h.terminate_nonblocking())
            .count()
    }
}

/// Supervised child process guaranteeing zero orphaned descendants on cancellation,
/// timeout, emergency stop, or drop.
pub struct ManagedProcess {
    child: Child,
    handle: Arc<ProcessHandle>,
    registry: Option<Arc<ProcessRegistry>>,
}

impl ManagedProcess {
    pub fn spawn(
        mut cmd: Command,
        run_id: impl Into<String>,
        graceful_shutdown: Duration,
        registry: Option<Arc<ProcessRegistry>>,
    ) -> std::io::Result<Self> {
        let run_id = run_id.into();
        // Windows terminates the Job Object immediately.
        #[cfg(windows)]
        let _ = graceful_shutdown;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(unix)]
        {
            cmd.process_group(0);
        }

        let mut child = cmd.spawn()?;
        let pid = child.id().unwrap_or(0);

        #[cfg(unix)]
        let pgid = {
            let candidate = pid as libc::pid_t;
            if !is_safe_target_pgid(candidate, current_process_pgid()) {
                let _ = child.start_kill();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("spawned child produced unsafe process group id {candidate}"),
                ));
            }
            candidate
        };

        #[cfg(windows)]
        let job = {
            let assigned = match child.raw_handle() {
                Some(raw) => win_job::WinJobHandle::create_and_assign(raw),
                None => Err(std::io::Error::other(
                    "spawned Windows child process handle unavailable for Job Object supervision",
                )),
            };
            Some(check_win_job_assignment(assigned, || {
                let _ = child.start_kill();
            })?)
        };

        let handle = Arc::new(ProcessHandle {
            run_id: run_id.clone(),
            pid,
            #[cfg(not(windows))]
            graceful_shutdown,
            terminated: AtomicBool::new(false),
            reaped: AtomicBool::new(false),
            #[cfg(unix)]
            pgid,
            #[cfg(windows)]
            job: Mutex::new(job),
        });

        if let Some(reg) = &registry {
            reg.register(run_id, Arc::clone(&handle));
        }

        Ok(Self {
            child,
            handle,
            registry,
        })
    }

    pub fn handle(&self) -> &Arc<ProcessHandle> {
        &self.handle
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    pub async fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        let res = self.child.wait().await;
        if res.is_ok() {
            self.handle.reaped.store(true, Ordering::Release);
            if let Some(reg) = &self.registry {
                reg.unregister(&self.handle.run_id);
            }
        }
        res
    }

    pub async fn terminate_and_wait(
        &mut self,
    ) -> std::io::Result<Option<std::process::ExitStatus>> {
        let _ = self.handle.terminate_async().await;
        let waited = tokio::time::timeout(Duration::from_secs(2), self.child.wait()).await;
        let status = match waited {
            Ok(Ok(st)) => Some(st),
            Ok(Err(err)) => {
                self.handle.force_kill_sync();
                if let Some(reg) = &self.registry {
                    reg.unregister(&self.handle.run_id);
                }
                return Err(err);
            }
            Err(_) => {
                self.handle.force_kill_sync();
                let _ = self.child.kill().await;
                tokio::time::timeout(Duration::from_millis(500), self.child.wait())
                    .await
                    .ok()
                    .and_then(|r| r.ok())
            }
        };
        self.handle.reaped.store(true, Ordering::Release);
        if let Some(reg) = &self.registry {
            reg.unregister(&self.handle.run_id);
        }
        let _ = redact("");
        Ok(status)
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        if !self.handle.reaped.load(Ordering::Acquire) {
            self.handle.force_kill_sync();
        }
        if let Some(reg) = &self.registry {
            reg.unregister(&self.handle.run_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use tokio::io::AsyncBufReadExt;

    #[cfg(unix)]
    fn is_pid_alive(pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        let rc = unsafe { libc::kill(pid, 0) };
        if rc == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn killing_managed_process_terminates_parent_and_grandchild_zero_leftovers() {
        let registry = Arc::new(ProcessRegistry::new());
        let mut cmd = Command::new("sh");
        // Spawn a background grandchild (`sleep 30`), print its PID, and wait.
        // Also ignore SIGTERM in the shell so escalation to SIGKILL is exercised if needed.
        cmd.args(["-c", "sleep 30 & echo $!; wait"]);

        let mut proc = ManagedProcess::spawn(
            cmd,
            "test-tree-run-1",
            Duration::from_millis(200),
            Some(Arc::clone(&registry)),
        )
        .unwrap();

        let parent_pid = proc.pid().unwrap() as i32;
        assert_eq!(registry.active_count(), 1);

        let stdout = proc.take_stdout().unwrap();
        let mut reader = tokio::io::BufReader::new(stdout).lines();
        let grandchild_line = tokio::time::timeout(Duration::from_secs(3), reader.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let grandchild_pid: i32 = grandchild_line.trim().parse().unwrap();

        assert!(is_pid_alive(parent_pid));
        assert!(is_pid_alive(grandchild_pid));

        let _ = proc.terminate_and_wait().await.unwrap();
        assert_eq!(registry.active_count(), 0);

        // Give kernel a brief moment to clean up process table entries.
        for _ in 0..20 {
            if !is_pid_alive(parent_pid) && !is_pid_alive(grandchild_pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        assert!(
            !is_pid_alive(parent_pid),
            "parent pid {parent_pid} leaked after kill"
        );
        assert!(
            !is_pid_alive(grandchild_pid),
            "grandchild pid {grandchild_pid} leaked after kill"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn registry_stop_run_escalates_sigterm_to_sigkill_for_trapped_process() {
        let registry = Arc::new(ProcessRegistry::new());
        let mut cmd = Command::new("sh");
        // Trap SIGTERM so graceful shutdown must escalate to SIGKILL.
        cmd.args(["-c", "trap '' TERM; echo ready; sleep 30"]);

        let mut proc = ManagedProcess::spawn(
            cmd,
            "task-42-run-1",
            Duration::from_millis(150),
            Some(Arc::clone(&registry)),
        )
        .unwrap();
        let parent_pid = proc.pid().unwrap() as i32;

        let stdout = proc.take_stdout().unwrap();
        let mut reader = tokio::io::BufReader::new(stdout).lines();
        let line = tokio::time::timeout(Duration::from_secs(3), reader.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(line.trim(), "ready");

        let stopped = registry.stop_runs_for_task("task-42");
        assert_eq!(stopped, 1);

        let status = tokio::time::timeout(Duration::from_secs(3), proc.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(!status.success());

        for _ in 0..20 {
            if !is_pid_alive(parent_pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(!is_pid_alive(parent_pid));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn killing_managed_process_terminates_windows_job_tree() {
        let registry = Arc::new(ProcessRegistry::new());
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "ping -n 30 127.0.0.1 >NUL"]);
        let mut proc = ManagedProcess::spawn(
            cmd,
            "win-tree-run-1",
            Duration::from_millis(200),
            Some(Arc::clone(&registry)),
        )
        .unwrap();
        assert_eq!(registry.active_count(), 1);
        let _ = proc.terminate_and_wait().await.unwrap();
        assert_eq!(registry.active_count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn unix_signal_guard_rejects_unsafe_pgids_and_self_pgrp() {
        let self_pgid = current_process_pgid();
        assert!(!is_safe_target_pgid(0, self_pgid));
        assert!(!is_safe_target_pgid(1, self_pgid));
        assert!(!is_safe_target_pgid(-1, self_pgid));
        assert!(!is_safe_target_pgid(-42, self_pgid));
        assert!(!is_safe_target_pgid(self_pgid, self_pgid));
        let safe_candidate = if self_pgid == 999_999 {
            999_998
        } else {
            999_999
        };
        assert!(is_safe_target_pgid(safe_candidate, self_pgid));

        for unsafe_pgid in [0, 1, -1, self_pgid] {
            let handle = ProcessHandle {
                run_id: "unsafe-test".into(),
                pid: 0,
                graceful_shutdown: Duration::from_millis(10),
                terminated: AtomicBool::new(false),
                reaped: AtomicBool::new(false),
                pgid: unsafe_pgid,
            };
            assert!(
                !handle.send_signal(libc::SIGTERM),
                "must refuse pgid={unsafe_pgid}"
            );
            assert!(
                !handle.is_group_alive(),
                "must refuse probe pgid={unsafe_pgid}"
            );
        }
    }

    #[test]
    fn windows_job_object_helpers_check_terminate_result_and_fail_closed() {
        assert!(check_terminate_job_result(1, || std::io::Error::other("unused")).is_ok());
        let err = check_terminate_job_result(0, || {
            std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied")
        })
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);

        let killed = AtomicBool::new(false);
        let res: std::io::Result<i32> = check_win_job_assignment(
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "AssignProcessToJobObject denied",
            )),
            || killed.store(true, Ordering::SeqCst),
        );
        assert!(res.is_err());
        assert!(
            killed.load(Ordering::SeqCst),
            "child must be killed immediately when Job Object assignment fails"
        );

        let killed_ok = AtomicBool::new(false);
        let ok_res = check_win_job_assignment(Ok(42usize), || {
            killed_ok.store(true, Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(ok_res, 42);
        assert!(!killed_ok.load(Ordering::SeqCst));
    }
}
