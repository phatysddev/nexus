use std::sync::{Arc, Mutex};
use tauri_plugin_updater::Update;

pub struct AppState(pub Arc<nexus_core::NexusRuntime>);
pub struct PendingUpdate(pub Mutex<Option<Update>>);
