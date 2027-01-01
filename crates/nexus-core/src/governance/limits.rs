use crate::orchestrator::process::ProcessRegistry;
use crate::orchestrator::sandbox::ContainerRegistry;
use crate::providers::RouterError;
use crate::redact::redact;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio_util::sync::CancellationToken;

const MAX_RETIRED_TOKENS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyStopReport {
    pub cancelled_tasks: usize,
    pub killed_processes: usize,
    pub ts: i64,
    pub message: String,
}

/// Captures a `(stop_generation, CancellationToken)` pair atomically so in-flight
/// operations can observe cancellation and fence side effects against emergency stops.
#[derive(Debug, Clone)]
pub struct StopFence {
    pub generation: u64,
    pub token: CancellationToken,
}

impl StopFence {
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

type StopHook = dyn Fn() -> usize + Send + Sync;

struct StopCoordinatorState {
    generation: u64,
    current_token: CancellationToken,
    retired_tokens: VecDeque<(u64, CancellationToken)>,
}

/// Coordinates global Emergency Stop across async task loops (generation-fenced
/// `CancellationToken`s), supervised [`ProcessRegistry`] trees, local and remote
/// [`ContainerRegistry`] instances, registered stop hooks, and legacy tracked child PIDs.
pub struct EmergencyStopController {
    state: Mutex<StopCoordinatorState>,
    active_pids: Mutex<BTreeSet<u32>>,
    process_registry: Arc<ProcessRegistry>,
    container_registry: Arc<ContainerRegistry>,
    extra_container_registries: Mutex<Vec<Weak<ContainerRegistry>>>,
    stop_hooks: Mutex<Vec<Weak<StopHook>>>,
}

impl Default for EmergencyStopController {
    fn default() -> Self {
        Self::new()
    }
}

impl EmergencyStopController {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(StopCoordinatorState {
                generation: 0,
                current_token: CancellationToken::new(),
                retired_tokens: VecDeque::new(),
            }),
            active_pids: Mutex::new(BTreeSet::new()),
            process_registry: Arc::new(ProcessRegistry::new()),
            container_registry: Arc::new(ContainerRegistry::new()),
            extra_container_registries: Mutex::new(Vec::new()),
            stop_hooks: Mutex::new(Vec::new()),
        }
    }

    pub fn process_registry(&self) -> &Arc<ProcessRegistry> {
        &self.process_registry
    }

    pub fn container_registry(&self) -> &Arc<ContainerRegistry> {
        &self.container_registry
    }

    /// Registers an additional [`ContainerRegistry`] (e.g., from a remote worker)
    /// so global `emergency_stop_all()` tears down its containers too.
    pub fn register_container_registry(&self, registry: &Arc<ContainerRegistry>) {
        if Arc::ptr_eq(&self.container_registry, registry) {
            return;
        }
        let mut guard = self
            .extra_container_registries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|w| w.strong_count() > 0);
        if !guard.iter().any(|w| {
            w.upgrade()
                .is_some_and(|existing| Arc::ptr_eq(&existing, registry))
        }) {
            guard.push(Arc::downgrade(registry));
        }
    }

    /// Registers a weak cleanup callback invoked during `trigger_emergency_stop()`
    /// (for example, to cancel active remote worker runs).
    pub fn register_stop_hook(&self, hook: &Arc<StopHook>) {
        let mut guard = self.stop_hooks.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|w| w.strong_count() > 0);
        guard.push(Arc::downgrade(hook));
    }

    pub fn current_generation(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .generation
    }

    pub fn is_generation_current(&self, generation: u64) -> bool {
        self.current_generation() == generation
    }

    /// Fails closed with [`crate::NexusError::EmergencyStopped`] if `generation`
    /// predates the latest global emergency stop.
    pub fn check_generation(&self, generation: u64) -> Result<(), crate::NexusError> {
        let current = self.current_generation();
        if generation != current {
            return Err(crate::NexusError::EmergencyStopped(format!(
                "operation invalidated by emergency stop (captured generation {generation}, current generation {current})"
            )));
        }
        Ok(())
    }

    /// Atomically captures the current `stop_generation` and a child `CancellationToken`.
    pub fn fence(&self) -> StopFence {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        StopFence {
            generation: guard.generation,
            token: guard.current_token.child_token(),
        }
    }

    pub fn child_token(&self) -> CancellationToken {
        self.fence().token
    }

    pub fn register_pid(&self, pid: u32) {
        if !is_safe_target_pid(pid, std::process::id()) {
            return;
        }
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
        let extra_containers: usize = {
            let mut guard = self
                .extra_container_registries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.retain(|w| w.strong_count() > 0);
            guard
                .iter()
                .filter_map(Weak::upgrade)
                .map(|r| r.active_count())
                .sum()
        };
        self.active_pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
            + self.process_registry.active_count()
            + self.container_registry.active_count()
            + extra_containers
    }

    /// Advances `stop_generation`, cancels the previous generation's token (retaining it
    /// in a bounded history so in-flight tasks reliably observe cancellation), and terminates
    /// all tracked local process trees, local & remote sandbox containers, registered stop
    /// hooks, and legacy child PIDs.
    pub fn trigger_emergency_stop(&self) -> usize {
        self.trigger_emergency_stop_with_generation().0
    }

    /// Like [`Self::trigger_emergency_stop`], returning `(killed_count, new_generation)`.
    pub fn trigger_emergency_stop_with_generation(&self) -> (usize, u64) {
        let new_generation = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let old_gen = guard.generation;
            guard.current_token.cancel();
            let retired = std::mem::replace(&mut guard.current_token, CancellationToken::new());
            guard.retired_tokens.push_back((old_gen, retired));
            while guard.retired_tokens.len() > MAX_RETIRED_TOKENS {
                guard.retired_tokens.pop_front();
            }
            guard.generation = guard.generation.saturating_add(1);
            guard.generation
        };

        let mut killed = self.process_registry.stop_all();
        killed += self.container_registry.stop_all();

        let extra_regs: Vec<Arc<ContainerRegistry>> = {
            let mut guard = self
                .extra_container_registries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.retain(|w| w.strong_count() > 0);
            guard.iter().filter_map(Weak::upgrade).collect()
        };
        for reg in extra_regs {
            killed += reg.stop_all();
        }

        let hooks: Vec<Arc<StopHook>> = {
            let mut guard = self.stop_hooks.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|w| w.strong_count() > 0);
            guard.iter().filter_map(Weak::upgrade).collect()
        };
        for hook in hooks {
            killed += hook();
        }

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
        (killed, new_generation)
    }
}

/// Ensures legacy PID termination never targets PID 0, init (PID 1), the current NEXUS
/// process itself, or values overflowing `i32::MAX` on Unix.
pub(crate) fn is_safe_target_pid(pid: u32, current_pid: u32) -> bool {
    pid > 1 && pid != current_pid && pid <= i32::MAX as u32
}

fn terminate_pid(pid: u32) -> bool {
    if !is_safe_target_pid(pid, std::process::id()) {
        tracing::warn!(pid, "refused to terminate unsafe pid");
        return false;
    }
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
pub struct StopSignal {
    stopped: AtomicBool,
    cancellation: Option<CancellationToken>,
}
impl StopSignal {
    pub(crate) fn from_fence(fence: &StopFence) -> Self {
        Self {
            cancellation: Some(fence.token.clone()),
            ..Default::default()
        }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release)
    }
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
            || self
                .cancellation
                .as_ref()
                .is_some_and(CancellationToken::is_cancelled)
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

    #[test]
    fn pid_safety_guard_rejects_zero_init_self_and_overflow() {
        let self_pid = std::process::id();
        assert!(!is_safe_target_pid(0, self_pid));
        assert!(!is_safe_target_pid(1, self_pid));
        assert!(!is_safe_target_pid(self_pid, self_pid));
        assert!(!is_safe_target_pid(u32::MAX, self_pid));
        assert!(!terminate_pid(0));
        assert!(!terminate_pid(1));
        assert!(!terminate_pid(self_pid));
        let other = if self_pid == 999_999 {
            999_998
        } else {
            999_999
        };
        assert!(is_safe_target_pid(other, self_pid));
    }

    #[test]
    fn emergency_stop_advances_generation_retains_cancelled_tokens_and_runs_hooks() {
        let controller = EmergencyStopController::new();
        assert_eq!(controller.current_generation(), 0);
        let fence0 = controller.fence();
        assert_eq!(fence0.generation, 0);
        assert!(!fence0.is_cancelled());
        assert!(controller.check_generation(0).is_ok());

        let hook_hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hook_hits_clone = Arc::clone(&hook_hits);
        let hook: Arc<StopHook> = Arc::new(move || {
            hook_hits_clone.fetch_add(1, Ordering::SeqCst);
            1
        });
        controller.register_stop_hook(&hook);

        let (killed, gen1) = controller.trigger_emergency_stop_with_generation();
        assert_eq!(gen1, 1);
        assert_eq!(killed, 1);
        assert_eq!(hook_hits.load(Ordering::SeqCst), 1);
        assert!(fence0.is_cancelled());
        assert!(matches!(
            controller.check_generation(0),
            Err(crate::NexusError::EmergencyStopped(_))
        ));
        assert!(controller.check_generation(1).is_ok());

        // New tasks after emergency stop receive a fresh uncancelled token at generation 1.
        let fence1 = controller.fence();
        assert_eq!(fence1.generation, 1);
        assert!(!fence1.is_cancelled());
        drop(hook);
    }
}
