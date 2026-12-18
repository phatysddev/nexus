//! Localhost-only (`127.0.0.1`) Axum HTTP bridge for IDE/External Agents.

pub mod server;

pub use server::{
    BRIDGE_INFO_FILE, BridgeArtifactInput, BridgeArtifactResponse, BridgeHandle,
    BridgeProgressInput, BridgeState, EmergencyStopHandler, build_bridge_router,
    generate_bearer_token, notify_running_bridge_emergency_stop, remove_bridge_info,
    start_bridge_server, start_bridge_server_with_stop, write_bridge_info,
};
