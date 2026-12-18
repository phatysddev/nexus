use crate::orchestrator::process::ProcessRegistry;
use crate::orchestrator::sandbox::ContainerRegistry;
use crate::providers::RouterError;
use crate::redact::redact;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    future::Future,
    sync::{Arc, Mutex},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyStopReport {
    pub cancelled_tasks: usize,
    pub killed_processes: usize,
    pub ts: i64,
    pub message: String,
}

/// Coordinates global Emergency Stop across async task loops (`CancellationToken`),
/// supervised [`ProcessRegistry`] trees, and legacy tracked child subprocess PIDs.
pub struct EmergencyStopController {
    root_token: Mutex<CancellationToken>,
    active_pids: Mutex<BTreeSet<u32>>,
    process_registry: Arc<ProcessRegistry>,
    container_registry: Arc<ContainerRegistry>,
}

impl Default for EmergencyStopController {
    fn default() -> Self {
        Self::new()
    }
}

impl EmergencyStopController {
    pub fn new() -> Self {
        Self {
            root_token: Mutex::new(CancellationToken::new()),
            active_pids: Mutex::new(BTreeSet::new()),
            process_registry: Arc::new(ProcessRegistry::new()),
            container_registry: Arc::new(ContainerRegistry::new()),
        }
    }

    pub fn process_registry(&self) -> &Arc<ProcessRegistry> {
        &self.process_registry
    }

    pub fn container_registry(&self) -> &Arc<ContainerRegistry> {
        &self.container_registry
    }

    pub fn child_token(&self) -> CancellationToken {
        self.root_token
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .child_token()
    }

    pub fn register_pid(&self, pid: u32) {
        self.active_pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(pid);
    }

    pub fn unregister_pid(&self, pid: u32) {
        self.active_pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&pid);
    }

    pub fn active_pid_count(&self) -> usize {
        self.active_pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
            + self.process_registry.active_count()
            + self.container_registry.active_count()
    }

    /// Cancels the current root token (swapping in a fresh token for future runs)
    /// and terminates all tracked child subprocess trees and sandbox containers cross-platform.
    pub fn trigger_emergency_stop(&self) -> usize {
        {
            let mut guard = self.root_token.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancel();
            *guard = CancellationToken::new();
        }

        let mut killed = self.process_registry.stop_all();
        killed += self.container_registry.stop_all();

        let pids: Vec<u32> = {
            let mut guard = self.active_pids.lock().unwrap_or_else(|e| e.into_inner());
            let drained: Vec<u32> = guard.iter().copied().collect();
            guard.clear();
            drained
        };

        for pid in pids {
            if terminate_pid(pid) {
                killed += 1;
            }
        }
        killed
    }
}

fn terminate_pid(pid: u32) -> bool {
    #[cfg(unix)]
    {
        match std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output()
        {
            Ok(out) => out.status.success(),
            Err(err) => {
                tracing::warn!(pid, error = %redact(&err.to_string()), "failed to terminate pid");
                false
            }
        }
    }
    #[cfg(windows)]
    {
        match std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
        {
            Ok(out) => out.status.success(),
            Err(err) => {
                tracing::warn!(pid, error = %redact(&err.to_string()), "failed to terminate pid");
                false
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

#[derive(Default)]
pub struct StopSignal(AtomicBool);
impl StopSignal {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release)
    }
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
/// Opt-in deadline for new callers. Legacy runs have no wall-clock cutoff.
pub async fn with_deadline<T>(
    max_duration_mins: Option<u32>,
    run: impl Future<Output = T>,
) -> Result<T, tokio::time::error::Elapsed> {
    match max_duration_mins {
        Some(mins) => tokio::time::timeout(Duration::from_secs(u64::from(mins) * 60), run).await,
        None => Ok(run.await),
    }
}
pub(crate) struct RunLimits {
    pub max_tool_calls: u32,
    pub execution_budget_usd: Option<f64>,
}
impl RunLimits {
    pub fn check_cost(&self, total_cost_usd: f64) -> Result<(), RouterError> {
        if let Some(limit) = self.execution_budget_usd
            && total_cost_usd > limit
        {
            return Err(RouterError::ExecutionBudgetExceeded {
                spent_usd: total_cost_usd,
                limit_usd: limit,
            });
        }
        Ok(())
    }
    pub fn check_calls(&self, tool_calls_executed: u32) -> Result<(), RouterError> {
        if tool_calls_executed > self.max_tool_calls {
            return Err(RouterError::MaxToolCallsExceeded {
                limit: self.max_tool_calls,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn deadline_is_opt_in_and_stop_is_sticky() {
        assert_eq!(with_deadline(None, async { 42 }).await.unwrap(), 42);
        assert!(
            with_deadline(Some(0), std::future::pending::<()>())
                .await
                .is_err()
        );
        let signal = StopSignal::default();
        assert!(!signal.stopped());
        signal.stop();
        assert!(signal.stopped());
    }
}
