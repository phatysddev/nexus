use std::fs;
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::{
    AuthStore, Config, ContainerEngine, DEFAULT_GRACEFUL_SHUTDOWN_SECS, DEFAULT_OLLAMA_BASE_URL,
    NexusConfig, NexusPaths, UpdateConfig, scan_config_for_literal_secrets,
    update_update_settings_in_file,
};
use crate::domain::agent::ExternalAdapterKind;
use crate::orchestrator::adapter::{AdapterOptions, AdapterPreflightStatus, adapter_for};
use crate::orchestrator::sandbox::detect_container_engine;
use crate::redact::redact;
use crate::storage::sqlite::Database;

use super::NexusRuntime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticCheck {
    pub id: String,
    pub category: String,
    pub label: String,
    pub status: DiagnosticStatus,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_settings_target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub passed: usize,
    pub warned: usize,
    pub failed: usize,
    pub checks: Vec<DiagnosticCheck>,
}

impl DoctorReport {
    pub fn from_checks(checks: Vec<DiagnosticCheck>) -> Self {
        let mut passed = 0usize;
        let mut warned = 0usize;
        let mut failed = 0usize;
        let mut clean_checks = Vec::with_capacity(checks.len());
        for mut c in checks {
            c.detail = redact(&c.detail).into_owned();
            c.remediation_hint = c.remediation_hint.map(|h| redact(&h).into_owned());
            match c.status {
                DiagnosticStatus::Pass => passed += 1,
                DiagnosticStatus::Warn => warned += 1,
                DiagnosticStatus::Fail => failed += 1,
            }
            clean_checks.push(c);
        }
        Self {
            passed,
            warned,
            failed,
            checks: clean_checks,
        }
    }
}

fn check_xdg_config_dir(paths: &NexusPaths) -> DiagnosticCheck {
    let root = paths.root();
    if !root.exists() {
        return DiagnosticCheck {
            id: "xdg_config_dir".into(),
            category: "storage".into(),
            label: "XDG Config Directory".into(),
            status: DiagnosticStatus::Fail,
            detail: format!("Config directory does not exist: {}", root.display()),
            remediation_hint: Some(format!(
                "Create `{}` or start NEXUS once to initialize config storage.",
                root.display()
            )),
            os_settings_target: None,
        };
    }
    if !root.is_dir() {
        return DiagnosticCheck {
            id: "xdg_config_dir".into(),
            category: "storage".into(),
            label: "XDG Config Directory".into(),
            status: DiagnosticStatus::Fail,
            detail: format!("Config path is not a directory: {}", root.display()),
            remediation_hint: Some(
                "Move or remove the conflicting file at the config path.".into(),
            ),
            os_settings_target: None,
        };
    }

    let probe = root.join(format!(".nexus-doctor-probe-{}", std::process::id()));
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            DiagnosticCheck {
                id: "xdg_config_dir".into(),
                category: "storage".into(),
                label: "XDG Config Directory".into(),
                status: DiagnosticStatus::Pass,
                detail: format!("Writable config root at {}", root.display()),
                remediation_hint: None,
                os_settings_target: None,
            }
        }
        Err(err) => DiagnosticCheck {
            id: "xdg_config_dir".into(),
            category: "storage".into(),
            label: "XDG Config Directory".into(),
            status: DiagnosticStatus::Fail,
            detail: format!("Config directory {} is not writable: {err}", root.display()),
            remediation_hint: Some(format!(
                "Ensure your user owns `{}` and has write permissions.",
                root.display()
            )),
            os_settings_target: None,
        },
    }
}

fn check_config_jsonc(paths: &NexusPaths) -> (DiagnosticCheck, Option<NexusConfig>) {
    let cfg_path = paths.config_file();
    if !cfg_path.is_file() {
        return (
            DiagnosticCheck {
                id: "config_jsonc".into(),
                category: "config".into(),
                label: "config.jsonc Schema & Parse".into(),
                status: DiagnosticStatus::Fail,
                detail: format!("Missing config file at {}", cfg_path.display()),
                remediation_hint: Some(
                    "Launch NEXUS or run `nexus status` to seed default config.jsonc.".into(),
                ),
                os_settings_target: None,
            },
            None,
        );
    }

    match Config::load(paths.clone()) {
        Ok(loaded) => (
            DiagnosticCheck {
                id: "config_jsonc".into(),
                category: "config".into(),
                label: "config.jsonc Schema & Parse".into(),
                status: DiagnosticStatus::Pass,
                detail: format!(
                    "Valid config.jsonc (channel={}, localOnly={})",
                    loaded.config.updates.channel.as_str(),
                    loaded.config.privacy.is_local_only_enforced()
                ),
                remediation_hint: None,
                os_settings_target: None,
            },
            Some(loaded.config),
        ),
        Err(err) => (
            DiagnosticCheck {
                id: "config_jsonc".into(),
                category: "config".into(),
                label: "config.jsonc Schema & Parse".into(),
                status: DiagnosticStatus::Fail,
                detail: format!("Failed to parse {}: {err}", cfg_path.display()),
                remediation_hint: Some(
                    "Fix JSONC syntax or unknown keys in config.jsonc against schema.json.".into(),
                ),
                os_settings_target: None,
            },
            None,
        ),
    }
}

fn check_auth_json(paths: &NexusPaths) -> DiagnosticCheck {
    let auth_path = paths.auth_file();
    if !auth_path.is_file() {
        return DiagnosticCheck {
            id: "auth_json".into(),
            category: "security".into(),
            label: "auth.json Permissions & Format".into(),
            status: DiagnosticStatus::Pass,
            detail: "No auth.json file present (using environment variables or local models)."
                .into(),
            remediation_hint: None,
            os_settings_target: None,
        };
    }

    let raw = match fs::read_to_string(&auth_path) {
        Ok(s) => s,
        Err(err) => {
            return DiagnosticCheck {
                id: "auth_json".into(),
                category: "security".into(),
                label: "auth.json Permissions & Format".into(),
                status: DiagnosticStatus::Fail,
                detail: format!("Unable to read {}: {err}", auth_path.display()),
                remediation_hint: Some(format!(
                    "Check read permissions on {}",
                    auth_path.display()
                )),
                os_settings_target: None,
            };
        }
    };

    if !raw.trim().is_empty()
        && let Err(err) = serde_json::from_str::<AuthStore>(&raw)
    {
        return DiagnosticCheck {
            id: "auth_json".into(),
            category: "security".into(),
            label: "auth.json Permissions & Format".into(),
            status: DiagnosticStatus::Fail,
            detail: format!("Invalid JSON in {}: {err}", auth_path.display()),
            remediation_hint: Some(
                "Repair JSON formatting in auth.json or re-save keys in Settings.".into(),
            ),
            os_settings_target: None,
        };
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match fs::metadata(&auth_path) {
            Ok(meta) => {
                let mode = meta.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    return DiagnosticCheck {
                        id: "auth_json".into(),
                        category: "security".into(),
                        label: "auth.json Permissions & Format".into(),
                        status: DiagnosticStatus::Warn,
                        detail: format!(
                            "{} has overly permissive mode {:04o} (expected 0600)",
                            auth_path.display(),
                            mode
                        ),
                        remediation_hint: Some(format!(
                            "Restrict permissions immediately: `chmod 600 {}`",
                            auth_path.display()
                        )),
                        os_settings_target: None,
                    };
                }
                DiagnosticCheck {
                    id: "auth_json".into(),
                    category: "security".into(),
                    label: "auth.json Permissions & Format".into(),
                    status: DiagnosticStatus::Pass,
                    detail: format!(
                        "Valid JSON with strict 0600 permissions at {}",
                        auth_path.display()
                    ),
                    remediation_hint: None,
                    os_settings_target: None,
                }
            }
            Err(err) => DiagnosticCheck {
                id: "auth_json".into(),
                category: "security".into(),
                label: "auth.json Permissions & Format".into(),
                status: DiagnosticStatus::Warn,
                detail: format!(
                    "Could not inspect permissions for {}: {err}",
                    auth_path.display()
                ),
                remediation_hint: Some(format!("Run `chmod 600 {}`", auth_path.display())),
                os_settings_target: None,
            },
        }
    }

    #[cfg(not(unix))]
    {
        DiagnosticCheck {
            id: "auth_json".into(),
            category: "security".into(),
            label: "auth.json Permissions & Format".into(),
            status: DiagnosticStatus::Pass,
            detail: format!("Valid JSON at {}", auth_path.display()),
            remediation_hint: None,
            os_settings_target: None,
        }
    }
}

fn check_sqlite_vec(paths: &NexusPaths) -> DiagnosticCheck {
    let db_path = paths.database_file();
    match Database::open(&db_path) {
        Ok(db) => {
            let versions: rusqlite::Result<(String, String)> =
                db.conn()
                    .query_row("SELECT sqlite_version(), vec_version()", [], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    });
            match versions {
                Ok((sql_v, vec_v)) => DiagnosticCheck {
                    id: "sqlite_vec".into(),
                    category: "database".into(),
                    label: "SQLite & sqlite-vec Extension".into(),
                    status: DiagnosticStatus::Pass,
                    detail: format!(
                        "SQLite {sql_v} + sqlite-vec {vec_v} healthy ({})",
                        db_path.display()
                    ),
                    remediation_hint: None,
                    os_settings_target: None,
                },
                Err(err) => DiagnosticCheck {
                    id: "sqlite_vec".into(),
                    category: "database".into(),
                    label: "SQLite & sqlite-vec Extension".into(),
                    status: DiagnosticStatus::Fail,
                    detail: format!("sqlite-vec query failed: {err}"),
                    remediation_hint: Some(
                        "Verify nexus.db is not corrupted or locked by another process.".into(),
                    ),
                    os_settings_target: None,
                },
            }
        }
        Err(err) => DiagnosticCheck {
            id: "sqlite_vec".into(),
            category: "database".into(),
            label: "SQLite & sqlite-vec Extension".into(),
            status: DiagnosticStatus::Fail,
            detail: format!("Failed to open {}: {err}", db_path.display()),
            remediation_hint: Some(
                "Verify filesystem permissions and disk space for nexus.db.".into(),
            ),
            os_settings_target: None,
        },
    }
}

async fn check_git_cli() -> DiagnosticCheck {
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    match tokio::time::timeout(Duration::from_secs(5), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
            DiagnosticCheck {
                id: "git_cli".into(),
                category: "orchestrator".into(),
                label: "Git CLI (Worktree Isolation)".into(),
                status: DiagnosticStatus::Pass,
                detail: if ver.is_empty() {
                    "git available".into()
                } else {
                    ver
                },
                remediation_hint: None,
                os_settings_target: None,
            }
        }
        Ok(Ok(out)) => DiagnosticCheck {
            id: "git_cli".into(),
            category: "orchestrator".into(),
            label: "Git CLI (Worktree Isolation)".into(),
            status: DiagnosticStatus::Warn,
            detail: format!("git exited with status {:?}", out.status.code()),
            remediation_hint: Some(
                "Install Git on PATH to enable isolated `git worktree` Safe Write Mode.".into(),
            ),
            os_settings_target: None,
        },
        Ok(Err(err)) => DiagnosticCheck {
            id: "git_cli".into(),
            category: "orchestrator".into(),
            label: "Git CLI (Worktree Isolation)".into(),
            status: DiagnosticStatus::Warn,
            detail: format!("git executable not found: {err}"),
            remediation_hint: Some(
                "Install Git (`xcode-select --install` on macOS, `apt install git` on Ubuntu)."
                    .into(),
            ),
            os_settings_target: None,
        },
        Err(_) => DiagnosticCheck {
            id: "git_cli".into(),
            category: "orchestrator".into(),
            label: "Git CLI (Worktree Isolation)".into(),
            status: DiagnosticStatus::Warn,
            detail: "git --version timed out after 5s".into(),
            remediation_hint: Some("Check git installation on PATH.".into()),
            os_settings_target: None,
        },
    }
}

async fn check_ollama_endpoint(cfg: Option<&NexusConfig>) -> DiagnosticCheck {
    let base_url = cfg
        .and_then(|c| c.provider_base_url("ollama"))
        .unwrap_or(DEFAULT_OLLAMA_BASE_URL)
        .trim_end_matches('/');
    let local_only = cfg.is_some_and(|c| c.privacy.is_local_only_enforced());
    let tags_url = format!("{base_url}/api/tags");

    if !crate::config::locality::permitted(base_url, true, false) {
        return DiagnosticCheck {
            id: "ollama_endpoint".into(),
            category: "providers".into(),
            label: "Ollama Local Endpoint".into(),
            status: DiagnosticStatus::Fail,
            detail: "Ollama requires a loopback endpoint".into(),
            remediation_hint: None,
            os_settings_target: None,
        };
    }
    let client = match crate::config::locality::client()
        .timeout(Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            return DiagnosticCheck {
                id: "ollama_endpoint".into(),
                category: "providers".into(),
                label: "Ollama Local Endpoint".into(),
                status: if local_only {
                    DiagnosticStatus::Fail
                } else {
                    DiagnosticStatus::Warn
                },
                detail: format!("Failed to construct HTTP client for Ollama: {err}"),
                remediation_hint: Some("Check local network stack or Ollama baseUrl.".into()),
                os_settings_target: None,
            };
        }
    };

    match client.get(&tags_url).send().await {
        Ok(resp) if resp.status().is_success() => DiagnosticCheck {
            id: "ollama_endpoint".into(),
            category: "providers".into(),
            label: "Ollama Local Endpoint".into(),
            status: DiagnosticStatus::Pass,
            detail: format!("Reachable at {base_url} (HTTP {})", resp.status().as_u16()),
            remediation_hint: None,
            os_settings_target: None,
        },
        Ok(resp) => DiagnosticCheck {
            id: "ollama_endpoint".into(),
            category: "providers".into(),
            label: "Ollama Local Endpoint".into(),
            status: if local_only {
                DiagnosticStatus::Fail
            } else {
                DiagnosticStatus::Warn
            },
            detail: format!(
                "Ollama returned HTTP {} at {base_url}",
                resp.status().as_u16()
            ),
            remediation_hint: Some(
                "Start Ollama (`ollama serve`) or verify providers.ollama.baseUrl in config.jsonc.".into(),
            ),
            os_settings_target: None,
        },
        Err(err) => DiagnosticCheck {
            id: "ollama_endpoint".into(),
            category: "providers".into(),
            label: "Ollama Local Endpoint".into(),
            status: if local_only {
                DiagnosticStatus::Fail
            } else {
                DiagnosticStatus::Warn
            },
            detail: if local_only {
                format!("Local-only mode is active, but Ollama is unreachable at {base_url}: {err}")
            } else {
                format!("Ollama not running at {base_url} (cloud providers remain available)")
            },
            remediation_hint: Some(
                "Start Ollama (`ollama serve`) or disable Local-Only Requests in Settings > Models & Providers.".into(),
            ),
            os_settings_target: None,
        },
    }
}

async fn check_local_bridge(
    cfg: Option<&NexusConfig>,
    bridge_addr: Option<&str>,
) -> DiagnosticCheck {
    if let Some(addr) = bridge_addr {
        return DiagnosticCheck {
            id: "local_bridge".into(),
            category: "runtime".into(),
            label: "Local Axum Bridge (127.0.0.1)".into(),
            status: DiagnosticStatus::Pass,
            detail: format!("Active bridge bound on http://{addr}"),
            remediation_hint: None,
            os_settings_target: None,
        };
    }

    let enabled = cfg.is_none_or(|c| c.runtime.bridge_enabled);
    if !enabled {
        return DiagnosticCheck {
            id: "local_bridge".into(),
            category: "runtime".into(),
            label: "Local Axum Bridge (127.0.0.1)".into(),
            status: DiagnosticStatus::Pass,
            detail: "Local Axum bridge is disabled in runtime settings.".into(),
            remediation_hint: None,
            os_settings_target: None,
        };
    }

    let port = cfg.map(|c| c.runtime.bridge_port).unwrap_or(0);
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => {
            let bound = listener
                .local_addr()
                .map(|a| a.to_string())
                .unwrap_or_else(|_| format!("127.0.0.1:{port}"));
            drop(listener);
            DiagnosticCheck {
                id: "local_bridge".into(),
                category: "runtime".into(),
                label: "Local Axum Bridge (127.0.0.1)".into(),
                status: DiagnosticStatus::Pass,
                detail: format!("Loopback bind check succeeded on {bound}"),
                remediation_hint: None,
                os_settings_target: None,
            }
        }
        Err(err) => DiagnosticCheck {
            id: "local_bridge".into(),
            category: "runtime".into(),
            label: "Local Axum Bridge (127.0.0.1)".into(),
            status: DiagnosticStatus::Warn,
            detail: format!("Unable to bind 127.0.0.1:{port}: {err}"),
            remediation_hint: Some(
                "Set `runtime.bridgePort` to `0` for ephemeral port selection or free the configured port.".into(),
            ),
            os_settings_target: None,
        },
    }
}

async fn check_external_adapters(cfg: Option<&NexusConfig>) -> DiagnosticCheck {
    let mut ready = 0usize;
    let mut auth_req = 0usize;
    let mut missing = 0usize;
    let mut parts = Vec::with_capacity(3);

    for kind in [
        ExternalAdapterKind::Codex,
        ExternalAdapterKind::ClaudeCode,
        ExternalAdapterKind::Antigravity,
    ] {
        let entry = cfg.and_then(|c| c.adapter_config(kind.as_str()));
        let opts = AdapterOptions {
            executable_override: entry.and_then(|e| e.executable_path.clone()),
            extra_args: entry.map(|e| e.extra_args.clone()).unwrap_or_default(),
            args_template: entry.map(|e| e.args_template.clone()).unwrap_or_default(),
            graceful_shutdown_secs: entry
                .map(|e| e.graceful_shutdown_secs)
                .unwrap_or(DEFAULT_GRACEFUL_SHUTDOWN_SECS),
            env_allowlist: entry.map(|e| e.env_allowlist.clone()).unwrap_or_default(),
            synthetic: entry.is_some_and(|e| e.synthetic),
            ..Default::default()
        };
        let label = match adapter_for(kind).detect_installation(&opts).await {
            Ok(det) => match det.status {
                AdapterPreflightStatus::Ready => {
                    ready += 1;
                    format!("{}=ready", kind.as_str())
                }
                AdapterPreflightStatus::AuthRequired => {
                    auth_req += 1;
                    format!("{}=auth_required", kind.as_str())
                }
                AdapterPreflightStatus::MissingBinary => {
                    missing += 1;
                    format!("{}=missing", kind.as_str())
                }
                AdapterPreflightStatus::VersionUnsupported => {
                    format!("{}=version_issue", kind.as_str())
                }
                AdapterPreflightStatus::Error => {
                    format!("{}=error", kind.as_str())
                }
            },
            Err(_) => {
                missing += 1;
                format!("{}=error", kind.as_str())
            }
        };
        parts.push(label);
    }

    let status = if ready > 0 {
        DiagnosticStatus::Pass
    } else {
        DiagnosticStatus::Warn
    };
    let remediation_hint = if ready == 0 {
        Some(
            "Install or authenticate Codex, Claude Code, or Antigravity CLI, or configure binary paths in Settings > Runtime.".into(),
        )
    } else if auth_req > 0 || missing > 0 {
        Some("Run `nexus agents detect --verbose` for per-adapter setup details.".into())
    } else {
        None
    };

    DiagnosticCheck {
        id: "external_adapters".into(),
        category: "orchestrator".into(),
        label: "External CLI Adapters".into(),
        status,
        detail: format!("{} ready · {}", ready, parts.join(", ")),
        remediation_hint,
        os_settings_target: None,
    }
}

async fn check_container_sandbox(cfg: Option<&NexusConfig>) -> DiagnosticCheck {
    let sandbox_cfg = cfg.map(|c| &c.runtime.sandbox);
    let engine = sandbox_cfg
        .map(|s| s.engine)
        .unwrap_or(ContainerEngine::Docker);
    let enabled = sandbox_cfg.is_some_and(|s| s.enabled);
    let probe = detect_container_engine(engine).await;

    let status = if probe.daemon_responsive {
        DiagnosticStatus::Pass
    } else if enabled {
        DiagnosticStatus::Warn
    } else {
        DiagnosticStatus::Pass
    };

    let detail = if !enabled && !probe.daemon_responsive {
        format!("Container sandbox disabled ({})", probe.message)
    } else {
        probe.message
    };

    DiagnosticCheck {
        id: "container_sandbox".into(),
        category: "runtime".into(),
        label: format!("Container Sandbox ({})", engine.as_str()),
        status,
        detail,
        remediation_hint: if enabled && !probe.daemon_responsive {
            probe.remediation_hint
        } else {
            None
        },
        os_settings_target: None,
    }
}

fn check_config_secret_separation(paths: &NexusPaths) -> DiagnosticCheck {
    let cfg_path = paths.config_file();
    match scan_config_for_literal_secrets(&cfg_path) {
        Ok(findings) if findings.is_empty() => DiagnosticCheck {
            id: "config_secret_separation".into(),
            category: "security".into(),
            label: "config.jsonc Secret Separation".into(),
            status: DiagnosticStatus::Pass,
            detail: "No raw literal credentials detected in config.jsonc.".into(),
            remediation_hint: None,
            os_settings_target: None,
        },
        Ok(findings) => DiagnosticCheck {
            id: "config_secret_separation".into(),
            category: "security".into(),
            label: "config.jsonc Secret Separation".into(),
            status: DiagnosticStatus::Warn,
            detail: format!(
                "Legacy raw literal credential(s) found in config.jsonc: {}",
                findings.join(", ")
            ),
            remediation_hint: Some(
                "Move raw API keys and MCP secrets into auth.json (0600) or use `{env:VAR_NAME}` / `auth:<key>` references."
                    .into(),
            ),
            os_settings_target: None,
        },
        Err(err) => DiagnosticCheck {
            id: "config_secret_separation".into(),
            category: "security".into(),
            label: "config.jsonc Secret Separation".into(),
            status: DiagnosticStatus::Warn,
            detail: format!("Could not scan config.jsonc for raw secrets: {err}"),
            remediation_hint: None,
            os_settings_target: None,
        },
    }
}

/// Runs all UI-agnostic NEXUS core diagnostics against `paths`.
pub async fn run_core_diagnostics(paths: &NexusPaths, bridge_addr: Option<&str>) -> DoctorReport {
    let xdg_check = check_xdg_config_dir(paths);
    // Check auth.json permissions before Config::load(), which auto-tightens loose modes.
    let auth_check = check_auth_json(paths);
    let (cfg_check, loaded_cfg) = check_config_jsonc(paths);
    let secret_sep_check = check_config_secret_separation(paths);
    let sqlite_check = check_sqlite_vec(paths);

    let (git_check, ollama_check, bridge_check, adapters_check, sandbox_check) = tokio::join!(
        check_git_cli(),
        check_ollama_endpoint(loaded_cfg.as_ref()),
        check_local_bridge(loaded_cfg.as_ref(), bridge_addr),
        check_external_adapters(loaded_cfg.as_ref()),
        check_container_sandbox(loaded_cfg.as_ref()),
    );

    DoctorReport::from_checks(vec![
        xdg_check,
        cfg_check,
        secret_sep_check,
        auth_check,
        sqlite_check,
        git_check,
        ollama_check,
        bridge_check,
        adapters_check,
        sandbox_check,
    ])
}

impl NexusRuntime {
    pub async fn run_core_diagnostics(&self) -> DoctorReport {
        let bridge_addr = self
            .bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|h| h.addr.to_string());
        run_core_diagnostics(&self.config.paths, bridge_addr.as_deref()).await
    }

    pub fn updates_blocked(&self) -> Result<bool, crate::NexusError> {
        Ok(crate::config::Config::load(self.paths().clone())?
            .config
            .privacy
            .is_local_only_enforced())
    }
    pub fn get_update_settings(&self) -> Result<UpdateConfig, crate::NexusError> {
        Ok(self.reload().config.updates)
    }

    pub fn update_update_settings(
        &self,
        input: UpdateConfig,
    ) -> Result<UpdateConfig, crate::NexusError> {
        let mut normalized = input;
        normalized.endpoint_override = normalized
            .endpoint_override
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let cfg = update_update_settings_in_file(&self.config.paths.config_file(), &normalized)?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::updates",
            &format!(
                "Updated release preferences (channel={}, autoCheck={})",
                cfg.updates.channel.as_str(),
                cfg.updates.auto_check_on_startup
            ),
        );
        Ok(cfg.updates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn write_minimal_config(paths: &NexusPaths, local_only: bool) {
        fs::create_dir_all(paths.root()).unwrap();
        let body = format!(
            r#"{{
                "providers": {{
                    "ollama": {{
                        "baseUrl": "http://127.0.0.1:9"
                    }}
                }},
                "privacy": {{
                    "cloudModelUsage": {},
                    "localOnlyRequests": {}
                }}
            }}"#,
            !local_only, local_only
        );
        fs::write(paths.config_file(), body).unwrap();
    }

    #[tokio::test]
    async fn flags_missing_or_corrupted_config_as_fail() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("cfg"));
        fs::create_dir_all(paths.root()).unwrap();

        let report_missing = run_core_diagnostics(&paths, None).await;
        let cfg_check = report_missing
            .checks
            .iter()
            .find(|c| c.id == "config_jsonc")
            .unwrap();
        assert_eq!(cfg_check.status, DiagnosticStatus::Fail);

        fs::write(paths.config_file(), "{ broken jsonc sk-proj-secret123456").unwrap();
        let report_bad = run_core_diagnostics(&paths, None).await;
        let bad_check = report_bad
            .checks
            .iter()
            .find(|c| c.id == "config_jsonc")
            .unwrap();
        assert_eq!(bad_check.status, DiagnosticStatus::Fail);
        assert!(!bad_check.detail.contains("sk-proj-secret123456"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn checks_auth_json_permissions_0644_warn_and_0600_pass() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("cfg"));
        write_minimal_config(&paths, false);

        fs::write(paths.auth_file(), "{}").unwrap();
        fs::set_permissions(paths.auth_file(), fs::Permissions::from_mode(0o644)).unwrap();

        let report_warn = run_core_diagnostics(&paths, None).await;
        let auth_warn = report_warn
            .checks
            .iter()
            .find(|c| c.id == "auth_json")
            .unwrap();
        assert_eq!(auth_warn.status, DiagnosticStatus::Warn);
        assert!(
            auth_warn
                .remediation_hint
                .as_deref()
                .unwrap_or("")
                .contains("chmod 600")
        );

        fs::set_permissions(paths.auth_file(), fs::Permissions::from_mode(0o600)).unwrap();
        let report_ok = run_core_diagnostics(&paths, None).await;
        let auth_ok = report_ok
            .checks
            .iter()
            .find(|c| c.id == "auth_json")
            .unwrap();
        assert_eq!(auth_ok.status, DiagnosticStatus::Pass);
    }

    #[tokio::test]
    async fn local_only_mode_flags_unreachable_ollama_as_fail() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("cfg"));
        write_minimal_config(&paths, true);

        let report = run_core_diagnostics(&paths, None).await;
        let ollama = report
            .checks
            .iter()
            .find(|c| c.id == "ollama_endpoint")
            .unwrap();
        assert_eq!(ollama.status, DiagnosticStatus::Fail);
    }

    #[test]
    fn redacts_secrets_in_diagnostic_details_and_hints() {
        let report = DoctorReport::from_checks(vec![DiagnosticCheck {
            id: "test".into(),
            category: "security".into(),
            label: "Secret Redact".into(),
            status: DiagnosticStatus::Warn,
            detail: "leaked sk-ant-api03-secret123456 and AIzaSySecretKey12345".into(),
            remediation_hint: Some("remove ya29.a0AfSecretToken123".into()),
            os_settings_target: None,
        }]);
        assert!(!report.checks[0].detail.contains("sk-ant-api03"));
        assert!(!report.checks[0].detail.contains("AIzaSySecret"));
        assert!(report.checks[0].detail.contains("[REDACTED]"));
        assert!(
            !report.checks[0]
                .remediation_hint
                .as_deref()
                .unwrap()
                .contains("ya29.a0Af")
        );
    }

    #[tokio::test]
    async fn doctor_rejects_nonlocal_ollama_before_probe() {
        let mut cfg = NexusConfig::default();
        cfg.privacy.local_only_requests = true;
        cfg.providers.entry("ollama".into()).or_default().base_url =
            Some("https://example.org".into());
        let result = check_ollama_endpoint(Some(&cfg)).await;
        assert_eq!(result.status, DiagnosticStatus::Fail);
        assert!(result.detail.contains("loopback"));
    }
}
