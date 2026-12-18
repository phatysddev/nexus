//! Localhost-only (`127.0.0.1`) Axum HTTP bridge and remote worker protocol for External Agents.

pub mod remote;
pub mod server;

pub use remote::{
    RemoteCancelResponse, RemoteConnectionStatus, RemoteDiffResponse, RemoteExternalWrite,
    RemoteHealthResponse, RemoteRunRequest, RemoteRunResponse, RemoteRuntimeClient,
    RemoteRuntimeTestResult, RemoteStreamEvent, RemoteWorkerHandle, RemoteWorkerState,
    build_remote_worker_router, enforce_remote_local_only_policy, generate_remote_token,
    is_loopback_url, queue_remote_diff_approval, start_remote_worker_server,
};
pub use server::{
    BRIDGE_INFO_FILE, BridgeArtifactInput, BridgeArtifactResponse, BridgeHandle,
    BridgeProgressInput, BridgeState, EmergencyStopHandler, build_bridge_router,
    generate_bearer_token, notify_running_bridge_emergency_stop, remove_bridge_info,
    start_bridge_server, start_bridge_server_with_stop, write_bridge_info,
};
