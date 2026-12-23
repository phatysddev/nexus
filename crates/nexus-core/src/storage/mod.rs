pub mod activity_repo;
pub mod agent_index;
pub mod agent_store;
pub mod approval_repo;
pub mod artifact_repo;
pub mod audit_repo;
pub mod backup;
pub mod brain_index;
pub mod brain_store;
pub mod brain_watcher;
pub mod chat_repo;
pub mod cleanup;
pub mod maintenance;
pub mod project_repo;
pub(crate) mod safe_fs;
pub mod scoped_approval_repo;
pub mod sqlite;
pub mod task_repo;
pub mod usage_repo;
pub mod worktree_repo;

fn unix_seconds_rfc3339(seconds: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(seconds, 0)
        .map(|time| time.to_rfc3339())
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339())
}
