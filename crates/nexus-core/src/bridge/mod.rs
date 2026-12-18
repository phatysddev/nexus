//! Localhost-only (`127.0.0.1`) Axum HTTP bridge for IDE/External Agents.

pub mod server;

pub use server::{
    BridgeArtifactInput, BridgeArtifactResponse, BridgeHandle, BridgeProgressInput, BridgeState,
    build_bridge_router, generate_bearer_token, start_bridge_server,
};
