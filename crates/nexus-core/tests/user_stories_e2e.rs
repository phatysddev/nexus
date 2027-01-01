use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use nexus_core::NexusRuntime;
use nexus_core::approvals::{ApprovalStatus, RiskLevel};
use nexus_core::config::{NexusPaths, ToolPermission};
use nexus_core::domain::project::{SaveProjectInput, WorkspaceAccess};
use nexus_core::domain::task::{PlanAndDispatchInput, TaskPriority, TaskStatus};
use nexus_core::mcp::{McpManager, NativeSyntheticTestRequest, run_native_synthetic_test};
use nexus_core::providers::router::ChatMessage;
use nexus_core::scheduler::{EventEmitter, RuntimeEvent};
use nexus_core::services::{RunAgentInput, RunGenerativeAgentInput};
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Default)]
struct NoopEvents;

impl EventEmitter for NoopEvents {
    fn emit(&self, _event: RuntimeEvent<'_>) {}
    fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
        Ok(())
    }
}

fn write_mock_openai_config(root: &Path, base_url: &str) {
    let config_json = json!({
        "models": {
            "primary": "openai/gpt-6.1-terra",
            "triage": "openai/gpt-6-luna",
            "planning": "openai/gpt-6.2-sol",
            "imageGen": "openai/gpt-image-2.5-sunburst"
        },
        "providers": {
            "openai": {
                "apiKey": "sk-test-openai-key-12345678",
                "baseUrl": base_url,
                "models": ["gpt-6.1-terra", "gpt-6-luna", "gpt-6.2-sol", "gpt-image-2.5-sunburst"]
            },
            "gemini": {
                "apiKey": "AIzaSyTestGeminiKey12345678",
                "baseUrl": base_url
            }
        }
    });
    fs::create_dir_all(root).unwrap();
    fs::write(
        root.join("config.jsonc"),
        serde_json::to_string_pretty(&config_json).unwrap(),
    )
    .unwrap();
}

#[tokio::test]
async fn story3_pixel_gen_style_enhances_generates_saves_artifact_and_logs_budget() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "16-bit pixel art mage holding arcane staff, crisp 1px outline" } }],
            "usage": { "prompt_tokens": 120, "completion_tokens": 24 }
        })))
        .mount(&server)
        .await;

    // 1x1 transparent PNG base64
    let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    Mock::given(method("POST"))
        .and(path("/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "b64_json": png_b64 }]
        })))
        .mount(&server)
        .await;

    let dir = TempDir::new().unwrap();
    write_mock_openai_config(dir.path(), &server.uri());
    let paths = NexusPaths::from_root(dir.path());
    let runtime = NexusRuntime::at(paths.clone(), Arc::new(NoopEvents)).unwrap();
    std::fs::write(
        paths.agents_dir().join("pixel-gen-style.md"),
        "---\nname: pixel-gen-style\ndescription: Pixel art generator.\narchetype: generative\ntier: imageGen\n---\nPixel art prompt",
    )
    .unwrap();

    let blocked = runtime
        .run_agent(RunAgentInput {
            agent_name: "pixel-gen-style".into(),
            prompt: "private prompt".into(),
            local_only: true,
            ..Default::default()
        })
        .await;
    assert!(matches!(
        blocked,
        Err(nexus_core::NexusError::LocalOnlyPolicyBlocked(_))
    ));
    let direct = runtime
        .run_generative_agent(
            serde_json::from_value(json!({
                "prompt": "private prompt", "localOnly": true
            }))
            .unwrap(),
        )
        .await;
    assert!(matches!(
        direct,
        Err(nexus_core::NexusError::LocalOnlyPolicyBlocked(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());

    let output = runtime
        .run_generative_agent(RunGenerativeAgentInput {
            local_only: false,
            conversation_id: Some("e2e-story3".into()),
            agent_name: Some("pixel-gen-style".into()),
            prompt: "ช่วยสร้างตัวละครนักเวทสไตล์ Pixel Art สำหรับเกมให้หน่อย".into(),
            history: vec![],
            temporary: false,
            system_prompt: None,
            style_prompt: None,
            prompt_enhancer_model: None,
            image_model: None,
            brain: None,
            artifact_subdir: None,
            size: None,
        })
        .await
        .unwrap();

    assert_eq!(output.agent, "pixel-gen-style");
    assert!(output.enhanced_prompt.is_some());
    let artifact = output.artifact_path.as_deref().unwrap();
    assert!(
        Path::new(artifact).is_file(),
        "artifact should exist on disk"
    );
    assert!(output.cost_usd > 0.0);

    let budget = runtime.get_budget_status().unwrap();
    let openai_budget = budget.iter().find(|b| b.provider == "openai").unwrap();
    assert!(openai_budget.spent_usd > 0.0);
}

#[tokio::test]
async fn story1_my_subscription_reads_receipts_and_pauses_sheets_at_approval_gate() {
    // Verify synthetic Gmail receipt filtering + THB conversion + policy audit.
    let synth = run_native_synthetic_test(NativeSyntheticTestRequest {
        agent_name: "my-subscription".into(),
        prompt: "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?".into(),
        preferred_currency: Some("THB".into()),
        mcp_servers: vec!["gmail".into(), "google-sheets".into()],
        tool_permissions: BTreeMap::from([
            ("gmail:search_messages".into(), ToolPermission::Allow),
            ("gmail:read_message".into(), ToolPermission::Allow),
            ("google-sheets:append_rows".into(), ToolPermission::Ask),
        ]),
        max_tool_calls: Some(8),
        execution_budget_usd: Some(0.25),
    })
    .await;
    assert!(synth.passed);
    assert!(synth.total_monthly_thb > 0.0);
    assert_eq!(synth.currency, "THB");

    // Mock OpenAI tool-calling loop: Gmail read (allow) -> Google Sheets write (ask -> Approval Gate).
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_sheets_1",
                        "type": "function",
                        "function": {
                            "name": "google_sheets__append_rows",
                            "arguments": "{\"spreadsheetId\":\"Subscriptions Tracker\",\"range\":\"Sheet1!A1\",\"values\":[[\"Service\",\"Monthly THB\"],[\"ChatGPT Plus\",\"700.00\"]]}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 100, "completion_tokens": 40 }
        })))
        .mount(&server)
        .await;

    let dir2 = TempDir::new().unwrap();
    write_mock_openai_config(dir2.path(), &server.uri());
    let paths2 = NexusPaths::from_root(dir2.path());
    let runtime2 = NexusRuntime::at(paths2.clone(), Arc::new(NoopEvents)).unwrap();
    nexus_core::config::update_mcp_server_mode_in_file(
        &paths2.config_file(),
        "gmail",
        nexus_core::config::McpServerMode::Mock,
    )
    .unwrap();
    nexus_core::config::update_mcp_server_mode_in_file(
        &paths2.config_file(),
        "google-sheets",
        nexus_core::config::McpServerMode::Mock,
    )
    .unwrap();
    std::fs::write(
        paths2.agents_dir().join("my-subscription.md"),
        "---\nname: my-subscription\ndescription: Tracks recurring online subscriptions.\nkind: native\nmcp_servers:\n  - gmail\n  - google-sheets\ntool_permissions:\n  gmail:search_messages: allow\n  gmail:read_message: allow\n  google-sheets:append_rows: ask\n---\nTrack subscriptions.",
    )
    .unwrap();

    let run = runtime2
        .run_agent(RunAgentInput {
            conversation_id: "e2e-story1".into(),
            agent_name: "my-subscription".into(),
            prompt: "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่? แล้วบันทึกเข้า Google Sheets".into(),
            history: Vec::<ChatMessage>::new(),
            temporary: false,
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(run.pending_approvals.len(), 1);
    let approval = &run.pending_approvals[0];
    assert_eq!(approval.risk_level, RiskLevel::High);
    assert_eq!(approval.status, ApprovalStatus::Pending);

    // Resolve via approve_once and verify execution against synthetic Google Sheets MCP.
    let mcp = McpManager::from_config(&runtime2.current_config());
    let resolved = runtime2
        .resolve_approval(approval.id, "approve_once".into())
        .await
        .unwrap();
    assert!(resolved.executed);
    assert_eq!(resolved.approval.status, ApprovalStatus::ApprovedOnce);
    assert!(mcp.list_tools("google-sheets").await.is_ok());
}

#[tokio::test]
async fn story2_security_audit_parallel_readonly_deduplicates_and_queues_sheets_approval() {
    let dir = TempDir::new().unwrap();
    let repo_dir = dir.path().join("proovexa");
    fs::create_dir_all(repo_dir.join(".git")).unwrap();
    fs::write(repo_dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

    let runtime = NexusRuntime::at(
        NexusPaths::from_root(dir.path().join("nexus-cfg")),
        Arc::new(NoopEvents),
    )
    .unwrap();

    runtime
        .save_project(SaveProjectInput {
            id: Some("proovexa".into()),
            name: "Proovexa".into(),
            root_path: repo_dir.display().to_string(),
            default_access: Some(WorkspaceAccess::ReadOnly),
            permission_mode: None,
            description: Some("Proovexa core repo".into()),
            brain_doc: None,
            linked_agents: None,
            create_brain_doc: Some(true),
        })
        .unwrap();

    let result = runtime
        .plan_and_dispatch_goal(PlanAndDispatchInput {
            goal_prompt: "ช่วยทำ Security Audit ของ Proovexa แล้วส่งออกเป็น Google Sheets".into(),
            project_id: Some("proovexa".into()),
            priority: Some(TaskPriority::High),
            synthetic: Some(true),
        })
        .await
        .unwrap();

    assert_eq!(result.plan.workspace_access, WorkspaceAccess::ReadOnly);
    assert_eq!(result.runs.len(), 3);
    assert!(result.findings.iter().any(|f| f.reported_by.len() >= 2));
    assert_eq!(result.task.status, TaskStatus::Blocked);

    let approval = result.pending_approval.unwrap();
    assert_eq!(approval.risk_level, RiskLevel::High);
    assert_eq!(approval.server_id, "google-sheets");
    assert!(approval.payload_json.contains("previewRows"));
    assert!(approval.payload_json.contains("excludedSecrets"));
}

#[test]
fn save_agent_preserves_schedule_frontmatter() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let paths = NexusPaths::from_root(dir.path());
    let agent_path = paths.agents_dir().join("scheduled-briefing.md");
    let runtime = NexusRuntime::at(paths, Arc::new(NoopEvents))?;
    let schedule = "0 30 9 * * 1-5";
    fs::write(
        &agent_path,
        format!(
            "---\nname: scheduled-briefing\ndescription: Daily briefing\nschedule: '{schedule}'\n---\nPrepare the briefing.\n"
        ),
    )?;

    for (description, enabled, auto_route_enabled) in [
        ("Prepare a workday briefing", true, true),
        ("Prepare a workday briefing", false, true),
        ("Prepare a workday briefing", false, false),
    ] {
        let saved = runtime.save_agent(serde_json::from_value(json!({
            "name": "scheduled-briefing",
            "description": description,
            "enabled": enabled,
            "autoRouteEnabled": auto_route_enabled,
            "systemPrompt": "Prepare the briefing."
        }))?)?;

        assert_eq!(saved.description, description);
        assert_eq!(saved.enabled, enabled);
        assert_eq!(saved.auto_route_enabled, auto_route_enabled);
        let reloaded =
            nexus_core::agents::parse_agent(&fs::read_to_string(&agent_path)?, &agent_path)?;
        assert_eq!(reloaded.meta.schedule.as_deref(), Some(schedule));
    }

    Ok(())
}
