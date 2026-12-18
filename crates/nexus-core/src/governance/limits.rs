use crate::providers::RouterError;
use std::{
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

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
