use std::process::Command;

use nexus_core::approvals::{NewApproval, build_approval_payload, create_approval};
use nexus_core::config::NexusPaths;
use nexus_core::db::Database;
use nexus_core::domain::approval::RiskLevel;
use serde_json::{Value, json};

fn run_nexus(config_dir: &std::path::Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nexus"))
        .env("NEXUS_CONFIG_DIR", config_dir)
        .args(args)
        .output()
        .expect("failed to execute nexus binary");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[tokio::test]
async fn agents_route_json_reports_scores_and_winner_without_running_agent() {
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_partial_json(json!({"model": "test-decision"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "message": { "content": json!({
                "user_intent": "execute_tool_workflow", "general_chat_score": 0.25,
                "scores": [{"agent_id":"agent-1","score":0.1,"reason":"Unrelated"},
                           {"agent_id":"agent-2","score":0.8,"reason":"Clear fit"}],
                "selected_agent_id": "agent-2", "no_match_reason": null,
            }).to_string() }
        })))
        .expect(2)
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.agents_dir()).unwrap();
    for (id, enabled) in [
        ("agent-1", true),
        ("agent-2", true),
        (nexus_core::agents::PIXEL_GEN_STYLE, false),
        (nexus_core::agents::MY_SUBSCRIPTION, false),
    ] {
        let tags = if enabled {
            "\nrouting_tags: [routing]"
        } else {
            ""
        };
        std::fs::write(
            paths.agents_dir().join(format!("{id}.md")),
            format!("---\nenabled: {enabled}{tags}\n---\nAgent instructions"),
        )
        .unwrap();
    }
    std::fs::write(paths.config_file(), json!({
        "providers": {"ollama": {"enabled": true, "baseUrl": server.uri()}},
        "chat": {"autoRouting": {"decisionProvider": "ollama", "decisionModel": "test-decision"}},
        "memory": {"embeddingProvider": "disabled"}
    }).to_string()).unwrap();
    let (json_output, human_output) = tokio::task::spawn_blocking(move || {
        (
            run_nexus(
                dir.path(),
                &["agents", "route", "Test routing", "--local-only", "--json"],
            ),
            run_nexus(
                dir.path(),
                &["agents", "route", "Test routing", "--local-only"],
            ),
        )
    })
    .await
    .unwrap();
    let (ok, stdout, stderr) = json_output;
    assert!(ok, "stderr: {stderr}");
    let response: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(response["selectedAgentId"], "agent-2");
    assert_eq!(response["userIntent"], "execute_tool_workflow");
    assert_eq!(response["generalChatScore"], 0.25);
    assert_eq!(response["candidateCount"], 2);
    assert_eq!(response["scores"][0]["agent_id"], "agent-2");
    assert!((response["scores"][0]["score"].as_f64().unwrap() - 0.8).abs() < 0.000001);
    let (ok, stdout, stderr) = human_output;
    assert!(ok, "stderr: {stderr}");
    assert!(
        stdout.contains("general_chat: 0.25 | agent-2: 0.80"),
        "{stdout}"
    );
    assert!(
        stdout.contains("intent: execute_tool_workflow → agent-2"),
        "{stdout}"
    );
    let requests = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["format"]["properties"]["scores"]["type"], "array");
}

#[test]
fn cli_status_budget_brain_agents_and_stop_work_headlessly() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // 1. status (human + json)
    let (ok, stdout, stderr) = run_nexus(root, &["status"]);
    assert!(ok, "stderr: {stderr}");
    assert!(
        stdout.contains(&format!("NEXUS v{}", nexus_core::VERSION)),
        "{stdout}"
    );
    assert!(stdout.contains("Pending Approvals: 0"), "{stdout}");

    let (ok, stdout, stderr) = run_nexus(root, &["status", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let status_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(status_json["version"], nexus_core::VERSION);
    assert_eq!(status_json["pendingApprovals"], 0);
    assert!(status_json["providers"].is_array());

    // 2. budget --json
    let (ok, stdout, stderr) = run_nexus(root, &["budget", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let budget_json: Value = serde_json::from_str(&stdout).unwrap();
    let budgets = budget_json["budgets"].as_array().unwrap();
    let openai = budgets.iter().find(|b| b["provider"] == "openai").unwrap();
    let gemini = budgets.iter().find(|b| b["provider"] == "gemini").unwrap();
    let anthropic = budgets
        .iter()
        .find(|b| b["provider"] == "anthropic")
        .unwrap();
    assert_eq!(openai["capUsd"], 40.0);
    assert_eq!(gemini["capUsd"], 10.0);
    assert!(anthropic["capUsd"].is_null());

    // 3. brain reindex & search (clean fresh install starts with 0 brain docs)
    let (ok, stdout, stderr) = run_nexus(root, &["brain", "reindex", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let reindex_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(reindex_json["filesScanned"].as_u64(), Some(0));

    let (ok, stdout, stderr) = run_nexus(
        root,
        &[
            "brain", "search", "NEXUS", "--scope", "personal", "--top-k", "5", "--json",
        ],
    );
    assert!(ok, "stderr: {stderr}");
    let search_json: Value = serde_json::from_str(&stdout).unwrap();
    assert!(search_json["hits"].is_array());

    // 4. agents list --json (clean fresh install starts with 0 agents)
    let (ok, stdout, stderr) = run_nexus(root, &["agents", "list", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let agents_json: Value = serde_json::from_str(&stdout).unwrap();
    let agents = agents_json["agents"].as_array().unwrap();
    assert!(
        agents.is_empty(),
        "expected 0 seeded agents, got: {agents:?}"
    );

    // 5. approvals list --json (empty)
    let (ok, stdout, stderr) = run_nexus(root, &["approvals", "list", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let approvals_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(approvals_json["approvals"].as_array().unwrap().len(), 0);

    // 6. stop --json
    let (ok, stdout, stderr) = run_nexus(root, &["stop", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let stop_json: Value = serde_json::from_str(&stdout).unwrap();
    assert!(
        stop_json["message"]
            .as_str()
            .unwrap()
            .contains("Emergency Stop")
    );
}

#[test]
fn cli_approvals_show_redacts_secrets_and_resolves_headlessly() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Initialize runtime files via `status` first so config & DB exist.
    let (ok, _stdout, stderr) = run_nexus(root, &["status", "--json"]);
    assert!(ok, "stderr: {stderr}");

    let paths = NexusPaths::from_root(root);
    let db = Database::open(&paths.database_file()).unwrap();
    let payload = build_approval_payload(
        "google-calendar",
        "create_event",
        &json!({
            "title": "Q4 Release Review",
            "start": "2026-12-20T14:00:00+07:00",
            "end": "2026-12-20T14:30:00+07:00",
            "attendees": ["alex@nexus.local"],
            "apiKey": "sk-secret1234567890"
        }),
    );
    let created = create_approval(
        &db,
        NewApproval {
            origin: nexus_core::domain::approval::ApprovalOrigin::Autonomous,
            source_label: None,
            run_id: "Run #777".into(),
            agent_id: "my-subscription".into(),
            project_name: "Personal Workspace".into(),
            server_id: "google-calendar".into(),
            tool_name: "create_event".into(),
            action_label: "Create Google Calendar event".into(),
            destination: "Google Calendar · Q4 Release Review".into(),
            risk_level: RiskLevel::Medium,
            payload_json: payload,
        },
    )
    .unwrap();
    drop(db);

    let (ok, stdout, stderr) = run_nexus(root, &["approvals", "list", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let list_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(list_json["approvals"].as_array().unwrap().len(), 1);

    let id_str = created.id.to_string();
    let (ok, stdout, stderr) = run_nexus(root, &["approvals", "show", &id_str, "--json"]);
    assert!(ok, "stderr: {stderr}");
    assert!(!stdout.contains("sk-secret"));
    let show_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        show_json["payload"]["previewRows"][0],
        json!(["Title", "Q4 Release Review"])
    );

    let (ok, stdout, stderr) = run_nexus(root, &["approvals", "deny", &id_str, "--json"]);
    assert!(ok, "stderr: {stderr}");
    let deny_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(deny_json["approval"]["status"], "denied");
    assert_eq!(deny_json["executed"], false);
}

#[test]
fn cli_auth_status_and_revoke_redact_tokens_and_clear_google_oauth() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let (ok, _stdout, stderr) = run_nexus(root, &["status", "--json"]);
    assert!(ok, "stderr: {stderr}");

    let paths = NexusPaths::from_root(root);
    let mut store = nexus_core::config::AuthStore::load(&paths.auth_file()).unwrap();
    store.set_google_oauth(nexus_core::config::GoogleOAuthTokens {
        client_id: "desktop-cli-test.apps.googleusercontent.com".into(),
        client_secret: Some("GOCSPX-cliSecretValue123".into()),
        access_token: "ya29.cliSecretAccessToken".into(),
        refresh_token: Some("1//0gCliSecretRefresh".into()),
        expires_at: 4_102_444_800,
        granted_scopes: vec!["https://www.googleapis.com/auth/gmail.readonly".into()],
        account_email: Some("cli-user@gmail.com".into()),
    });
    store.save(&paths.auth_file()).unwrap();

    let (ok, stdout, stderr) = run_nexus(root, &["auth", "status", "--json"]);
    assert!(ok, "stderr: {stderr}");
    assert!(!stdout.contains("ya29.cliSecretAccessToken"));
    assert!(!stdout.contains("1//0gCliSecretRefresh"));
    assert!(!stdout.contains("GOCSPX-cliSecretValue123"));
    let auth_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(auth_json["googleAuth"]["connected"], true);
    assert_eq!(
        auth_json["googleAuth"]["accountEmail"],
        "cli-user@gmail.com"
    );

    let (ok, stdout, stderr) = run_nexus(root, &["auth", "revoke", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let revoke_json: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(revoke_json["ok"], true);
    assert_eq!(revoke_json["status"]["connected"], false);

    let reloaded = nexus_core::config::AuthStore::load(&paths.auth_file()).unwrap();
    assert!(reloaded.google_oauth().is_none());
}

#[test]
fn cli_agents_detect_verbose_json_returns_preflight_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let (ok, stdout, stderr) = run_nexus(root, &["agents", "detect", "--verbose", "--json"]);
    assert!(ok, "stderr: {stderr}");

    let payload: Value = serde_json::from_str(&stdout).unwrap();
    let adapters = payload["adapters"].as_array().unwrap();
    assert_eq!(adapters.len(), 3);
    for entry in adapters {
        assert!(entry.get("status").is_some(), "{entry}");
        assert!(entry.get("latencyMs").is_some(), "{entry}");
        assert!(entry.get("executableOk").is_some(), "{entry}");
        assert!(entry.get("remediationHint").is_some(), "{entry}");
    }
}

#[test]
fn cli_doctor_json_reports_checks_and_exits_nonzero_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // Initialize default config and database via `nexus status`.
    let (ok, _stdout, stderr) = run_nexus(root, &["status", "--json"]);
    assert!(ok, "stderr: {stderr}");

    let (ok, stdout, stderr) = run_nexus(root, &["doctor", "--json"]);
    assert!(
        ok,
        "expected exit 0 for healthy config, stderr: {stderr}, stdout: {stdout}"
    );
    let report: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["failed"], 0);
    let checks = report["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 10);
    assert!(checks.iter().any(|c| c["id"] == "container_sandbox"));
    assert!(checks.iter().any(|c| c["id"] == "config_secret_separation"));

    // Corrupt config.jsonc and verify `nexus doctor --json` exits non-zero (1).
    let paths = NexusPaths::from_root(root);
    std::fs::write(paths.config_file(), "{ invalid jsonc").unwrap();
    let (ok_fail, stdout_fail, _stderr_fail) = run_nexus(root, &["doctor", "--json"]);
    assert!(!ok_fail, "expected exit 1 on failed check: {stdout_fail}");
    let fail_report: Value = serde_json::from_str(&stdout_fail).unwrap();
    assert!(fail_report["failed"].as_u64().unwrap() >= 1);
}

#[test]
fn cli_sandbox_check_json_returns_engine_status() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let (ok, stdout, stderr) = run_nexus(root, &["sandbox", "check", "--json"]);
    assert!(ok, "stderr: {stderr}");

    let payload: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(payload["engine"], "docker");
    assert!(payload.get("available").is_some());
    assert!(payload.get("daemonResponsive").is_some());
    assert!(payload.get("message").is_some());
    assert_eq!(payload["config"]["networkMode"], "none");
}

#[test]
fn cli_approvals_scopes_and_audit_list_json_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let (ok, stdout, stderr) = run_nexus(root, &["approvals", "scopes", "list", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let scopes_json: Value = serde_json::from_str(&stdout).unwrap();
    assert!(scopes_json["scopes"].as_array().unwrap().is_empty());

    let (ok_audit, stdout_audit, stderr_audit) = run_nexus(root, &["audit", "list", "--json"]);
    assert!(ok_audit, "stderr: {stderr_audit}");
    let audit_json: Value = serde_json::from_str(&stdout_audit).unwrap();
    assert!(audit_json["entries"].as_array().is_some());
    assert!(audit_json.get("total").is_some());

    let (ok_tasks, stdout_tasks, stderr_tasks) = run_nexus(root, &["tasks", "list", "--json"]);
    assert!(ok_tasks, "stderr: {stderr_tasks}");
    let tasks_json: Value = serde_json::from_str(&stdout_tasks).unwrap();
    assert!(tasks_json["tasks"].as_array().is_some());
}

#[test]
fn cli_backup_create_list_and_export_json_work() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    let (ok, stdout, stderr) = run_nexus(root, &["backup", "create", "--json"]);
    assert!(ok, "stderr: {stderr}");
    let created: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(created["excludedAuthJson"], true);
    assert!(std::path::Path::new(created["archivePath"].as_str().unwrap()).is_file());

    let (ok_list, stdout_list, stderr_list) = run_nexus(root, &["backup", "list", "--json"]);
    assert!(ok_list, "stderr: {stderr_list}");
    let listed: Value = serde_json::from_str(&stdout_list).unwrap();
    assert_eq!(listed["backups"].as_array().unwrap().len(), 1);

    let export_out = dir.path().join("portable-export.zip");
    let (ok_exp, stdout_exp, stderr_exp) = run_nexus(
        root,
        &["export", "--out", export_out.to_str().unwrap(), "--json"],
    );
    assert!(ok_exp, "stderr: {stderr_exp}");
    let exp_json: Value = serde_json::from_str(&stdout_exp).unwrap();
    assert!(exp_json["filesIncluded"].as_u64().unwrap() >= 5);
    assert!(export_out.is_file());
}

#[test]
fn cli_serve_refuses_non_loopback_without_tls_and_never_prints_raw_nxr_token() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // S-18: Non-loopback bind without TLS or explicit proxy flags fails closed immediately.
    let (ok_bad, stdout_bad, stderr_bad) = run_nexus(
        root,
        &["serve", "--host", "0.0.0.0", "--port", "0", "--json"],
    );
    assert!(
        !ok_bad,
        "expected non-loopback serve to fail closed: {stdout_bad}"
    );
    assert!(
        stderr_bad.contains("Refusing to bind plaintext HTTP")
            || stdout_bad.contains("Refusing to bind plaintext HTTP"),
        "stderr={stderr_bad} stdout={stdout_bad}"
    );
    assert!(!stdout_bad.contains("nxr_"), "{stdout_bad}");
    assert!(!stderr_bad.contains("nxr_"), "{stderr_bad}");

    // S-17: Loopback `nexus serve --json` saves auto-generated token to 0600 file and NEVER prints raw nxr_*.
    let mut child = Command::new(env!("CARGO_BIN_EXE_nexus"))
        .env("NEXUS_CONFIG_DIR", root)
        .args(["serve", "--host", "127.0.0.1", "--port", "0", "--json"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn nexus serve");

    let stdout = child.stdout.take().unwrap();
    let mut reader = std::io::BufReader::new(stdout);
    let mut collected = String::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let mut line = String::new();
        let n = std::io::BufRead::read_line(&mut reader, &mut line).unwrap();
        if n == 0 {
            break;
        }
        collected.push_str(&line);
        if line.trim() == "}" {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();

    let payload: Value = serde_json::from_str(&collected)
        .unwrap_or_else(|e| panic!("invalid JSON from nexus serve ({e}): {collected}"));
    assert_eq!(payload["status"], "listening");
    assert_eq!(payload["tokenSource"], "generated_file");
    assert!(payload.get("oneTimeToken").is_none(), "{collected}");
    let token_file = payload["tokenFile"].as_str().unwrap();
    let saved_token = std::fs::read_to_string(token_file).unwrap();
    let saved_token = saved_token.trim();
    assert!(saved_token.starts_with("nxr_"), "{saved_token}");
    assert!(
        !collected.contains(saved_token),
        "raw nxr_* token leaked into stdout JSON: {collected}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(token_file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
