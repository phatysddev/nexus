//! Localhost-only (`127.0.0.1`) Axum HTTP bridge and remote worker protocol for External Agents.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub mod remote;
pub mod server;

/// Constant-time bearer token comparison using SHA-256 digests so neither token bytes
/// nor token length leak via timing side channels.
pub(crate) fn constant_time_bearer_eq(provided: &str, expected: &str) -> bool {
    if provided.is_empty() || expected.is_empty() {
        return false;
    }
    let a = Sha256::digest(provided.as_bytes());
    let b = Sha256::digest(expected.as_bytes());
    bool::from(a.ct_eq(&b))
}

pub use remote::{
    REMOTE_TOKEN_FILE, RemoteCancelResponse, RemoteConnectionStatus, RemoteDiffResponse,
    RemoteExternalWrite, RemoteHealthResponse, RemoteRunRequest, RemoteRunResponse,
    RemoteRuntimeClient, RemoteRuntimeTestResult, RemoteServeOptions, RemoteStreamEvent,
    RemoteTlsConfig, RemoteWorkerHandle, RemoteWorkerState, build_remote_worker_router,
    enforce_remote_local_only_policy, generate_remote_token, is_loopback_bind_host,
    is_loopback_url, queue_remote_diff_approval, read_remote_token_file, remote_token_fingerprint,
    start_remote_worker_server, start_remote_worker_server_with_options,
    validate_remote_bind_policy, write_remote_token_file,
};
pub use server::{
    BRIDGE_INFO_FILE, BridgeArtifactInput, BridgeArtifactResponse, BridgeHandle,
    BridgeProgressInput, BridgeState, EmergencyStopHandler, build_bridge_router,
    generate_bearer_token, notify_running_bridge_emergency_stop, remove_bridge_info,
    start_bridge_server, start_bridge_server_with_stop, write_bridge_info,
};
