use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::config::{
    AuthStore, GoogleOAuthTokens, McpServerConfig, McpServerMode, NexusConfig, NexusPaths,
    ProviderConfig, ToolPermission,
};
use crate::domain::project::{Project, WorkspaceAccess};
use crate::domain::task::{AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus};
use crate::governance::limits::StopSignal;
use crate::mcp::McpManager;
use crate::providers::router::{ChatMessage, Router, RouterError, Tier};
use crate::router::AgenticChatRequest;
use crate::scheduler::{EventEmitter, RuntimeEvent};
use crate::services::NexusRuntime;
use crate::services::chat_service::ChatInput;
use crate::storage::brain_store::Brain;
use crate::storage::sqlite::{Database, now_unix};

use super::*;

struct NoopEvents;
impl EventEmitter for NoopEvents {
    fn emit(&self, _: RuntimeEvent<'_>) {}
    fn notify(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn test_http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn setup_runtime_with_openai(server: &MockServer) -> (TempDir, NexusRuntime) {
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.root()).unwrap();

    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("sk-test-builtin-key-123456".into()),
            monthly_budget_usd: Some(25.0),
            ..Default::default()
        },
    );
    cfg.models.primary = Some("openai/gpt-4o-mini".into());
    cfg.chat.auto_routing.enabled = false;
    cfg.chat.enable_builtin_tools = true;
    cfg.governance.max_tool_calls = 6;
    cfg.memory.semantic_search_enabled = true;
    cfg.memory.embedding_provider = crate::config::EmbeddingProvider::Openai;

    std::fs::write(
        paths.config_file(),
        serde_json::to_string_pretty(&cfg).unwrap(),
    )
    .unwrap();
    let rt = NexusRuntime::at(paths, Arc::new(NoopEvents)).unwrap();
    (dir, rt)
}

fn register_project(db: &Database, id: &str, root: &std::path::Path, git_connected: bool) {
    let now = now_unix();
    db.upsert_project(&Project {
        id: id.into(),
        name: "Test Repo".into(),
        root_path: root.display().to_string(),
        git_connected,
        git_branch: git_connected.then(|| "main".into()),
        default_access: WorkspaceAccess::ReadOnly,
        permission_mode: crate::domain::project::ProjectPermissionMode::Ask,
        description: String::new(),
        brain_doc: None,
        linked_agents: Vec::new(),
        created_at: now,
        updated_at: now,
    })
    .unwrap();
}

#[tokio::test]
async fn general_chat_with_zero_agents_and_zero_mcp_receives_deterministic_builtins_and_runs_multi_turn()
 {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime_with_openai(&server);

    // Seed a task and a brain note so tool calls return real local data.
    {
        let db = rt.db.lock().unwrap();
        let now = now_unix();
        db.upsert_task(&TaskRecord {
            id: "task-alpha".into(),
            title: "Ship Phase 1 built-in tools".into(),
            project_id: None,
            goal_prompt: "Verify tools end-to-end".into(),
            assigned_agent_id: None,
            participating_agents: Vec::new(),
            status: TaskStatus::Todo,
            priority: TaskPriority::High,
            scheduled_at: None,
            started_at: None,
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now,
            updated_at: now,
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Owner,
            assignee_id: None,
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
        })
        .unwrap();
    }
    rt.brain
        .write(
            "personal/preferences.md",
            "# Preferences\nI prefer concise Rust answers. See /Users/fixture-account/work and /home/fixture-account/notes.\n\n## Style\nConcise Rust examples.\n",
        )
        .unwrap();

    // First response requests tasks_list + budget_status + brain_search.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [
                        { "id": "c1", "type": "function", "function": { "name": "builtin__tasks_list", "arguments": "{}" } },
                        { "id": "c2", "type": "function", "function": { "name": "builtin__budget_status", "arguments": "{}" } },
                        { "id": "c3", "type": "function", "function": { "name": "builtin__brain_search", "arguments": "{\"query\":\"concise Rust\"}" } },
                        { "id": "c4", "type": "function", "function": { "name": "builtin__brain_search", "arguments": "{\"query\":\"Rust answers\"}" } },
                        { "id": "c5", "type": "function", "function": { "name": "builtin__brain_read", "arguments": "{\"path\":\"personal/preferences.md\"}" } }
                    ]
                }
            }],
            "usage": { "prompt_tokens": 120, "completion_tokens": 20 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;

    // Second response returns final answer after seeing tool results.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "You have 1 todo task, $0 spent, and prefer concise Rust answers."
                }
            }],
            "usage": { "prompt_tokens": 180, "completion_tokens": 18 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "conv-phase1".into(),
            messages: vec![ChatMessage::user(
                "What tasks, budget, and preferences do I have?",
            )],
            auto_route: Some(false),
            local_only: false,
            ..Default::default()
        })
        .await
        .unwrap();

    assert!(out.content.contains("1 todo task"));
    assert_eq!(out.tool_calls.len(), 5);
    assert_eq!(out.tool_calls[0].tool_name, "tasks_list");
    assert_eq!(out.tool_calls[1].tool_name, "budget_status");
    assert_eq!(out.tool_calls[2].tool_name, "brain_search");
    assert_eq!(out.brain_sources, ["personal/preferences.md"]);
    assert_eq!(out.brain_citations.len(), 2);
    assert_ne!(
        out.brain_citations[0].heading,
        out.brain_citations[1].heading
    );
    assert!(
        out.brain_citations
            .iter()
            .any(|hit| hit.snippet.contains("~/work") && hit.snippet.contains("~/notes"))
    );
    let thread = rt
        .db
        .lock()
        .unwrap()
        .get_chat_thread("conv-phase1")
        .unwrap()
        .unwrap();
    let meta = &thread.messages.last().unwrap().metadata;
    assert_eq!(meta["brainCitations"].as_array().unwrap().len(), 2);
    assert_eq!(meta["brainSources"], json!(["personal/preferences.md"]));
    assert!(!meta.to_string().contains("fixture-account"));

    // Verify tool schema order matches builtin_tool_specs() deterministically.
    let all_reqs = server.received_requests().await.unwrap();
    let reqs: Vec<_> = all_reqs
        .iter()
        .filter(|r| r.url.path() == "/chat/completions")
        .collect();
    assert_eq!(reqs.len(), 2);
    let body0: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let names: Vec<&str> = body0["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    let expected: Vec<String> = builtin_tool_specs()
        .iter()
        .map(|s| builtin_fn_name(s.name))
        .collect();
    let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_eq!(names, expected_refs);

    // Verify tool results in second request wrapped untrusted data.
    let body1_str = String::from_utf8_lossy(&reqs[1].body);
    assert!(body1_str.contains("Ship Phase 1 built-in tools"));
    assert!(body1_str.contains("untrusted_data"));
    assert!(body1_str.contains("~/work"));
    assert!(body1_str.contains("~/notes"));
    assert!(!body1_str.contains("fixture-account"));
    let body1: Value = serde_json::from_slice(&reqs[1].body).unwrap();
    assert_eq!(body0["tools"], body1["tools"]);
    assert_eq!(body0["messages"][0], body1["messages"][0]);
    assert_eq!(body0["messages"][0]["role"], "system");
    assert!(!body0["messages"][0].to_string().contains("~/work"));
}

#[tokio::test]
async fn casual_general_chat_turn_does_not_blindly_attach_brain_files() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime_with_openai(&server);
    rt.brain
        .write("profile.md", "# Profile\nIrrelevant profile secret note.\n")
        .unwrap();
    rt.brain
        .write("notes/random.md", "# Random\nUnrelated project trivia.\n")
        .unwrap();

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Hey there!" } }],
            "usage": { "prompt_tokens": 50, "completion_tokens": 5 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "conv-casual".into(),
            messages: vec![ChatMessage::user("hello!")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(out.content, "Hey there!");
    assert!(out.tool_calls.is_empty());
    assert!(out.brain_sources.is_empty());
    assert!(out.brain_citations.is_empty());
    let reqs = server.received_requests().await.unwrap();
    let req_body = String::from_utf8_lossy(&reqs[0].body);
    assert!(!req_body.contains("Irrelevant profile secret note"));
}

const BLOCKED_PROJECT_FILES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.example",
    ".env.sample",
    ".env.template",
    ".EnV.PRODUCTION",
    "auth.json",
    "BrIdGe.JsOn",
    "remote-token",
    "server.pem",
    "server.key",
    "server.p12",
    "server.pfx",
    "id_rsa.backup",
    "id_ed25519.pub",
    ".npmrc",
    ".pypirc",
    "credentials.json",
];

#[tokio::test]
async fn project_fs_enforces_containment_denylist_redaction_and_untrusted_boundary() {
    let proj_dir = TempDir::new().unwrap();
    let outside_dir = TempDir::new().unwrap();
    let proj_root = proj_dir.path().canonicalize().unwrap();
    let outside_secret = outside_dir.path().join("outside.txt");
    std::fs::write(&outside_secret, "OUTSIDE_DATA").unwrap();

    std::fs::create_dir_all(proj_root.join("src")).unwrap();
    std::fs::write(
        proj_root.join("src/main.rs"),
        "fn main() { let k = \"sk-proj-secretvalue1234567890\"; let g = \"AIzaSyDummyKey1234567890\"; }\n",
    )
    .unwrap();
    for file in BLOCKED_PROJECT_FILES {
        std::fs::write(proj_root.join(file), "SECRET_TOKEN=fixture-body\n").unwrap();
    }
    std::fs::create_dir(proj_root.join(".git")).unwrap();
    std::fs::write(proj_root.join(".git/config"), "SECRET_TOKEN=fixture-body\n").unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside_secret, proj_root.join("escape_link.txt")).unwrap();
        std::os::unix::fs::symlink(".env", proj_root.join("local_alias.txt")).unwrap();
    }

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    {
        let guard = db.lock().unwrap();
        register_project(&guard, "proj-1", &proj_root, false);
    }
    let cfg_dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(cfg_dir.path());
    let config = crate::config::Config {
        paths: paths.clone(),
        config: NexusConfig::default(),
        auth: AuthStore::default(),
    };
    let mcp = Arc::new(McpManager::from_config(&config.config));
    let router = Arc::new(Router::with_http_client(
        test_http(),
        config.config.clone(),
        BTreeMap::new(),
        db.clone(),
    ));
    let brain = Brain::new(paths.brain_dir());
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    // Allowed file inside registered project: redacted + wrapped in untrusted boundary.
    let read_ok = execute_builtin_tool(
        &ctx,
        "project_read_file",
        &json!({ "project_id": "proj-1", "path": "src/main.rs" }),
    )
    .await
    .unwrap();
    let content = read_ok.payload["content"].as_str().unwrap();
    assert!(
        content
            .contains("<retrieved_context trust=\"untrusted_data\" source=\"project_read_file\">")
    );
    assert!(content.contains("[REDACTED]"));
    assert!(!content.contains("sk-proj-secretvalue1234567890"));
    assert!(!content.contains("AIzaSyDummyKey1234567890"));

    // Unregistered project ID rejected.
    assert!(
        execute_builtin_tool(
            &ctx,
            "project_read_file",
            &json!({ "project_id": "unknown", "path": "src/main.rs" }),
        )
        .await
        .is_err()
    );

    // Traversal and absolute paths rejected.
    for bad in BLOCKED_PROJECT_FILES.iter().copied().chain([
        "../outside.txt",
        "/etc/passwd",
        ".git/config",
    ]) {
        assert!(
            execute_builtin_tool(
                &ctx,
                "project_read_file",
                &json!({ "project_id": "proj-1", "path": bad }),
            )
            .await
            .is_err(),
            "expected rejection for {bad}"
        );
    }

    #[cfg(unix)]
    for link in ["escape_link.txt", "local_alias.txt"] {
        assert!(
            execute_builtin_tool(
                &ctx,
                "project_read_file",
                &json!({ "project_id": "proj-1", "path": link }),
            )
            .await
            .is_err()
        );
    }

    for query in ["SECRET_TOKEN", ".env", "local_alias"] {
        let blocked = execute_builtin_tool(
            &ctx,
            "project_search_files",
            &json!({ "project_id": "proj-1", "query": query }),
        )
        .await
        .unwrap();
        assert_eq!(blocked.payload["matchCount"], 0, "{query}");
    }

    // Search skips secret files and returns bounded untrusted wrapper.
    let search = execute_builtin_tool(
        &ctx,
        "project_search_files",
        &json!({ "project_id": "proj-1", "query": "sk-" }),
    )
    .await
    .unwrap();
    let results_text = search.payload["results"].as_str().unwrap();
    assert!(results_text.contains("untrusted_data"));
    assert!(!results_text.contains(".env"));
    assert!(!results_text.contains("auth.json"));
    assert!(!results_text.contains("sk-proj-secretvalue1234567890"));
}

#[tokio::test]
async fn git_status_diff_redacts_secrets_and_wraps_untrusted_boundary() {
    let proj_dir = TempDir::new().unwrap();
    let root = proj_dir.path().canonicalize().unwrap();
    let init = std::process::Command::new("git")
        .args(["init"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(init.status.success());
    let _ = std::process::Command::new("git")
        .args(["config", "user.email", "test@nexus.local"])
        .current_dir(&root)
        .output();
    let _ = std::process::Command::new("git")
        .args(["config", "user.name", "NEXUS Test"])
        .current_dir(&root)
        .output();
    std::fs::write(root.join("app.txt"), "initial line\n").unwrap();
    let _ = std::process::Command::new("git")
        .args(["add", "app.txt"])
        .current_dir(&root)
        .output();
    let commit = std::process::Command::new("git")
        .args(["commit", "-m", "init"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(commit.status.success());

    for file in BLOCKED_PROJECT_FILES {
        std::fs::write(root.join(file), "discarded-value\n").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink("app.txt", root.join("tracked_alias.txt")).unwrap();

    let add = std::process::Command::new("git")
        .args(["add", "--force", "--", "."])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(add.status.success());
    for file in BLOCKED_PROJECT_FILES {
        std::fs::write(root.join(file), "PRIVATE_FIXTURE_BODY\n").unwrap();
    }
    #[cfg(unix)]
    {
        std::fs::remove_file(root.join("tracked_alias.txt")).unwrap();
        std::os::unix::fs::symlink(".env", root.join("tracked_alias.txt")).unwrap();
    }

    // Modify file with a synthetic secret.
    std::fs::write(root.join("app.txt"), "api=sk-gitleaktest1234567890\n").unwrap();

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    register_project(&db.lock().unwrap(), "git-proj", &root, true);
    let cfg_dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(cfg_dir.path());
    let config = crate::config::Config {
        paths: paths.clone(),
        config: NexusConfig::default(),
        auth: AuthStore::default(),
    };
    let mcp = Arc::new(McpManager::from_config(&config.config));
    let router = Arc::new(Router::with_http_client(
        test_http(),
        config.config.clone(),
        BTreeMap::new(),
        db.clone(),
    ));
    let brain = Brain::new(paths.brain_dir());
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    let diff = execute_builtin_tool(
        &ctx,
        "git_status_diff",
        &json!({ "project_id": "git-proj", "mode": "diff" }),
    )
    .await
    .unwrap();
    let output = diff.payload["output"].as_str().unwrap();
    assert!(
        output.contains("<retrieved_context trust=\"untrusted_data\" source=\"git_status_diff\">")
    );
    assert!(output.contains("[REDACTED]"));
    assert!(!output.contains("sk-gitleaktest1234567890"));
    assert!(output.contains("[diff suppressed: sensitive file]"));
    for file in BLOCKED_PROJECT_FILES {
        assert!(!output.contains(file), "{output}");
    }
    assert!(!output.contains("PRIVATE_FIXTURE_BODY"));
    assert!(!output.contains("tracked_alias.txt"));

    let stat = execute_builtin_tool(
        &ctx,
        "git_status_diff",
        &json!({ "project_id": "git-proj", "mode": "diff_stat" }),
    )
    .await
    .unwrap();
    let stat = stat.payload["output"].as_str().unwrap();
    assert!(stat.contains("app.txt"));
    assert!(stat.contains("[diff suppressed: sensitive file]"));
    assert!(!stat.contains(".env"));
}

#[tokio::test]
async fn brain_search_works_under_local_only_using_fts5_without_cloud_embeddings() {
    let cloud_embed = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&cloud_embed)
        .await;

    let cfg_dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(cfg_dir.path());
    let mut cfg = NexusConfig::default();
    cfg.privacy.local_only_requests = true;
    cfg.memory.semantic_search_enabled = true;
    cfg.memory.embedding_provider = crate::config::EmbeddingProvider::Openai;
    cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            enabled: Some(false),
            ..Default::default()
        },
    );
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(cloud_embed.uri()),
            api_key: Some("sk-should-never-be-called".into()),
            ..Default::default()
        },
    );
    let config = crate::config::Config {
        paths: paths.clone(),
        config: cfg.clone(),
        auth: AuthStore::default(),
    };
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let brain = Brain::new(paths.brain_dir());
    brain
        .write(
            "personal/local.md",
            "# Offline Notes\nNEXUS-BRAIN-2026: ชอบกาแฟคั่วกลางไม่ใส่น้ำตาล\n",
        )
        .unwrap();
    let mcp = Arc::new(McpManager::from_config(&cfg));
    let router = Arc::new(Router::with_http_client(
        test_http(),
        NexusConfig {
            privacy: Default::default(),
            ..cfg
        },
        BTreeMap::from([("openai".into(), "test-key".into())]),
        db.clone(),
    ));
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    let res = execute_builtin_tool(&ctx, "brain_search", &json!({ "query": "ฉันชอบกาแฟแบบไหน" }))
        .await
        .unwrap();
    assert!(res.payload["count"].as_u64().unwrap() >= 1);
    assert!(res.brain_sources.contains(&"personal/local.md".to_string()));
    assert!(
        res.payload["matches"]
            .as_str()
            .unwrap()
            .contains("untrusted_data")
    );
    let miss = execute_builtin_tool(&ctx, "brain_search", &json!({ "query": "เครื่องดื่มที่ชอบ" }))
        .await
        .unwrap();
    assert_eq!(miss.payload["count"], 0);
    let hint = miss.payload["availableNotes"].as_str().unwrap();
    assert!(hint.contains("personal/local.md"));
    assert!(hint.contains("Offline Notes"));
    assert!(!hint.contains("NEXUS-BRAIN-2026"));
    assert!(cloud_embed.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn max_tool_calls_deny_override_temporary_chat_and_graceful_degradation() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime_with_openai(&server);
    let cfg = crate::config::Config::load(rt.paths().clone()).unwrap();
    let router = rt.router();
    let mcp = rt.mcp();
    let ctx = BuiltinToolContext {
        db: &rt.db,
        brain: &rt.brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: rt.paths(),
        config: &cfg,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    // 1. max_tool_calls terminates runaway loop.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{ "id": "loop1", "type": "function", "function": { "name": "builtin__time_now", "arguments": "{}" } }]
                }
            }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
        })))
        .mount(&server)
        .await;

    let err = router
        .chat_with_builtins_in_generation(
            AgenticChatRequest {
                agent_id: Some("general-chat".into()),
                run_id: None,
                project_name: None,
                project_id: None,
                tier: Tier::Primary,
                model: None,
                temperature: None,
                messages: vec![ChatMessage::user("loop")],
                mcp_servers: Vec::new(),
                tool_permissions: BTreeMap::new(),
                enable_builtin_tools: true,
                builtin_tool_policies: cfg.config.chat.builtin_tool_policies.clone(),
                temporary: false,
                max_tool_calls: 2,
                execution_budget_usd: None,
                background: false,
                local_only: false,
            },
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        RouterError::MaxToolCallsExceeded { limit: 2 }
    ));

    // 2. Deny override omits tool; tasks_create queues approval under ask; temporary omits mutating tools.
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "tc_create",
                        "type": "function",
                        "function": {
                            "name": "builtin__tasks_create",
                            "arguments": "{\"title\":\"Review PR\",\"priority\":\"high\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 10 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let mut policies = cfg.config.chat.builtin_tool_policies.clone();
    policies.insert("budget_status".into(), ToolPermission::Deny);
    let ask_resp = router
        .chat_with_builtins_in_generation(
            AgenticChatRequest {
                agent_id: Some("general-chat".into()),
                run_id: Some("Chat #1".into()),
                project_name: None,
                project_id: None,
                tier: Tier::Primary,
                model: None,
                temperature: None,
                messages: vec![ChatMessage::user("Create a task Review PR")],
                mcp_servers: Vec::new(),
                tool_permissions: BTreeMap::new(),
                enable_builtin_tools: true,
                builtin_tool_policies: policies.clone(),
                temporary: false,
                max_tool_calls: 4,
                execution_budget_usd: None,
                background: false,
                local_only: false,
            },
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();

    assert_eq!(ask_resp.pending_approvals.len(), 1);
    assert_eq!(ask_resp.pending_approvals[0].server_id, "builtin");
    assert_eq!(ask_resp.pending_approvals[0].tool_name, "tasks_create");
    let first_body: Value =
        serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    let advertised: Vec<&str> = first_body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(!advertised.contains(&"builtin__budget_status"));

    // Resolve the queued approval once and verify the task was persisted.
    let approval_id = ask_resp.pending_approvals[0].id;
    let resolved = rt
        .resolve_approval(approval_id, "approve_once".into())
        .await
        .unwrap();
    assert!(resolved.executed);
    assert_eq!(rt.db.lock().unwrap().list_tasks().unwrap().len(), 1);

    // 3. Temporary Chat excludes mutating tasks_create AND blocks direct execution.
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "ok" } }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 2 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let temp_ctx = BuiltinToolContext {
        temporary: true,
        ..ctx
    };
    let _ = router
        .chat_with_builtins_in_generation(
            AgenticChatRequest {
                agent_id: Some("general-chat".into()),
                run_id: None,
                project_name: None,
                project_id: None,
                tier: Tier::Primary,
                model: None,
                temperature: None,
                messages: vec![ChatMessage::user("hi")],
                mcp_servers: Vec::new(),
                tool_permissions: BTreeMap::new(),
                enable_builtin_tools: true,
                builtin_tool_policies: policies,
                temporary: true,
                max_tool_calls: 4,
                execution_budget_usd: None,
                background: false,
                local_only: false,
            },
            &mcp,
            Some(&temp_ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();
    let temp_body: Value =
        serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    let temp_names: Vec<&str> = temp_body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(!temp_names.contains(&"builtin__tasks_create"));
    assert!(
        execute_builtin_tool(
            &temp_ctx,
            "tasks_create",
            &json!({ "title": "Should fail" })
        )
        .await
        .is_err()
    );

    // 4. Graceful degradation when a model rejects tool schemas with HTTP 400.
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(400).set_body_string("model does not support tools"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Fallback plain reply." } }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 4 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let degraded = rt
        .chat(ChatInput {
            conversation_id: "conv-degrade".into(),
            messages: vec![ChatMessage::user("hello without tools")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(degraded.content, "Fallback plain reply.");
    assert!(
        degraded
            .status_message
            .as_deref()
            .is_some_and(|m| m.contains("without tools"))
    );
}

#[tokio::test]
async fn multi_turn_tool_loop_works_across_gemini_anthropic_and_ollama() {
    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "gemini".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("AIzaTestKey1234567890".into()),
            ..Default::default()
        },
    );
    cfg.providers.insert(
        "anthropic".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("sk-ant-testkey123456".into()),
            ..Default::default()
        },
    );
    cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    let config = crate::config::Config {
        paths: paths.clone(),
        config: cfg.clone(),
        auth: AuthStore::default(),
    };
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let brain = Brain::new(paths.brain_dir());
    let mcp = Arc::new(McpManager::from_config(&cfg));
    let keys = BTreeMap::from([
        ("gemini".into(), "AIzaTestKey1234567890".into()),
        ("anthropic".into(), "sk-ant-testkey123456".into()),
    ]);
    let router = Arc::new(Router::with_http_client(
        test_http(),
        cfg.clone(),
        keys,
        db.clone(),
    ));
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    let make_req = |model: &str| AgenticChatRequest {
        agent_id: Some("general-chat".into()),
        run_id: None,
        project_name: None,
        project_id: None,
        tier: Tier::Primary,
        model: Some(model.into()),
        temperature: None,
        messages: vec![ChatMessage::user("What time is it?")],
        mcp_servers: Vec::new(),
        tool_permissions: BTreeMap::new(),
        enable_builtin_tools: true,
        builtin_tool_policies: cfg.chat.builtin_tool_policies.clone(),
        temporary: false,
        max_tool_calls: 3,
        execution_budget_usd: None,
        background: false,
        local_only: false,
    };

    // Gemini
    Mock::given(method("POST"))
        .and(path("/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{ "content": { "role": "model", "parts": [{ "functionCall": { "name": "builtin__time_now", "args": {} } }] } }],
            "usageMetadata": { "promptTokenCount": 10, "candidatesTokenCount": 5 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{ "content": { "role": "model", "parts": [{ "text": "Gemini got the time." }] } }],
            "usageMetadata": { "promptTokenCount": 20, "candidatesTokenCount": 6 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let gem = router
        .chat_with_builtins_in_generation(
            make_req("gemini/gemini-2.5-flash"),
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();
    assert_eq!(gem.content, "Gemini got the time.");
    assert_eq!(gem.tool_calls.len(), 1);
    let gem_req: Value =
        serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap();
    // Zero-arg tool omits empty `parameters` object for Gemini compatibility.
    let gem_time_decl = gem_req["tools"][0]["functionDeclarations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "builtin__time_now")
        .unwrap();
    assert!(gem_time_decl.get("parameters").is_none());

    // Anthropic
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{ "type": "tool_use", "id": "tu_1", "name": "builtin__time_now", "input": {} }],
            "usage": { "input_tokens": 10, "output_tokens": 5 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{ "type": "text", "text": "Anthropic got the time." }],
            "usage": { "input_tokens": 20, "output_tokens": 6 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let ant = router
        .chat_with_builtins_in_generation(
            make_req("anthropic/claude-sonnet-4-20250514"),
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();
    assert_eq!(ant.content, "Anthropic got the time.");
    assert_eq!(ant.tool_calls.len(), 1);

    // Ollama
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [{ "function": { "name": "builtin__time_now", "arguments": {} } }]
            },
            "prompt_eval_count": 10,
            "eval_count": 5
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "message": { "role": "assistant", "content": "Ollama got the time." },
            "prompt_eval_count": 20,
            "eval_count": 6
        })))
        .expect(1)
        .mount(&server)
        .await;
    let oll = router
        .chat_with_builtins_in_generation(
            make_req("ollama/llama3.2"),
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();
    assert_eq!(oll.content, "Ollama got the time.");
    assert_eq!(oll.tool_calls.len(), 1);
}

#[tokio::test]
async fn runtime_status_separates_connector_modes_and_reports_private_storage_layout() {
    let tmp = TempDir::new().unwrap();
    let auth_paths = NexusPaths::from_root(tmp.path());
    let paths = NexusPaths::from_root("/Users/fixture-account/.config/example");
    let mut config = NexusConfig::default();
    config.providers.insert(
        "ollama".into(),
        ProviderConfig {
            enabled: Some(false),
            ..Default::default()
        },
    );
    config.backup.directory = Some("/home/fixture-account/archive".into());
    config.mcp_servers = [
        ("gmail", McpServerMode::LiveNative, true),
        ("google-sheets", McpServerMode::Mock, true),
        ("google-drive", McpServerMode::Mock, false),
        ("local-tool", McpServerMode::Stdio, true),
    ]
    .into_iter()
    .map(|(id, mode, enabled)| {
        let server = McpServerConfig {
            mode: Some(mode),
            enabled,
            ..Default::default()
        };
        (id.into(), server)
    })
    .collect();
    let auth = AuthStore::default();
    let config = crate::config::Config {
        config,
        paths: paths.clone(),
        auth,
    };
    let db = Arc::new(Mutex::new(
        Database::open(&auth_paths.database_file()).unwrap(),
    ));
    let router = Arc::new(Router::with_http_client(
        test_http(),
        config.config.clone(),
        BTreeMap::new(),
        db.clone(),
    ));
    let brain = Brain::new(auth_paths.brain_dir());
    let auth_manager = crate::mcp::GoogleAuthManager::new(auth_paths.auth_file());
    let mcp =
        Arc::new(McpManager::from_config(&config.config).with_google_auth(Arc::new(auth_manager)));
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: true,
        temporary: true,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };
    let result = execute_builtin_tool(&ctx, "runtime_status", &json!({}))
        .await
        .unwrap();
    let servers = &result.payload["mcpServers"];
    assert_eq!(servers["configured_total"], 4);
    assert_eq!(servers["enabled_count"], 3);
    assert_eq!(servers["live_native_connected"], 0);
    assert_eq!(servers["live_native_unauthenticated"], 1);
    assert_eq!(servers["stdio_count"], 1);
    assert_eq!(servers["mock_count"], 1);
    assert_eq!(servers["disabled_count"], 1);
    assert!(
        servers["mock_note"]
            .as_str()
            .unwrap()
            .contains("synthetic offline data")
    );
    assert!(result.summary.contains("MCP: 0 live / 1 mock / 1 stdio"));
    let layout = &result.payload["storage_layout"];
    for (field, suffix) in [
        ("config_root", ""),
        ("config_file", "/config.jsonc"),
        ("database", "/nexus.db"),
        ("agents_dir", "/agents"),
        ("brain_dir", "/brain"),
        ("artifacts_dir", "/artifacts"),
        ("logs_dir", "/logs"),
        ("worktrees_dir", "/worktrees"),
        ("credential_store", "/auth.json"),
    ] {
        assert_eq!(layout[field], format!("~/.config/example{suffix}"));
    }
    assert_eq!(layout["backups_dir"], "~/archive");
    assert_eq!(result.payload["is_temporary_chat"], true);
    assert!(!result.payload.to_string().contains("fixture-account"));

    AuthStore {
        google_oauth: Some(GoogleOAuthTokens {
            access_token: "opaque-fixture-value".into(),
            expires_at: now_unix() + 600,
            ..Default::default()
        }),
        ..Default::default()
    }
    .save(&auth_paths.auth_file())
    .unwrap();
    let connected = execute_builtin_tool(
        &BuiltinToolContext {
            temporary: false,
            ..ctx
        },
        "runtime_status",
        &json!({}),
    )
    .await
    .unwrap();
    assert_eq!(connected.payload["mcpServers"]["live_native_connected"], 1);
    assert_eq!(
        connected.payload["mcpServers"]["live_native_unauthenticated"],
        0
    );
    assert_eq!(connected.payload["is_temporary_chat"], false);
    assert!(
        !connected
            .payload
            .to_string()
            .contains("opaque-fixture-value")
    );
}

#[tokio::test]
async fn gemini_tool_declarations_strip_additional_properties_with_coding_tools_enabled() {
    fn contains_key(value: &Value, needle: &str) -> bool {
        match value {
            Value::Object(map) => {
                map.contains_key(needle) || map.values().any(|v| contains_key(v, needle))
            }
            Value::Array(items) => items.iter().any(|v| contains_key(v, needle)),
            _ => false,
        }
    }

    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.root()).unwrap();

    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "gemini".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("AIzaTestGeminiSchemaKey123".into()),
            monthly_budget_usd: Some(20.0),
            ..Default::default()
        },
    );
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("sk-test-openai-schema-key-123".into()),
            monthly_budget_usd: Some(20.0),
            ..Default::default()
        },
    );
    cfg.models.primary = Some("gemini/gemini-helium".into());
    cfg.chat.auto_routing.enabled = false;
    cfg.chat.enable_builtin_tools = true;
    cfg.chat.enable_coding_tools = true;
    std::fs::write(
        paths.config_file(),
        serde_json::to_string_pretty(&cfg).unwrap(),
    )
    .unwrap();

    let loaded = crate::config::Config::load(paths.clone()).unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let brain = Brain::new(paths.brain_dir());
    let router = Arc::new(Router::with_http_client(
        test_http(),
        loaded.config.clone(),
        BTreeMap::from([
            ("gemini".into(), "AIzaTestGeminiSchemaKey123".into()),
            ("openai".into(), "sk-test-openai-schema-key-123".into()),
        ]),
        db.clone(),
    ));
    let mcp = Arc::new(McpManager::from_config(&loaded.config));
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &loaded,
        local_only: false,
        temporary: false,
        thread_id: Some("schema-gemini"),
        user_prompt: Some("สวัสดี"),
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    Mock::given(method("POST"))
        .and(path("/models/gemini-helium:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{ "content": { "parts": [{ "text": "สวัสดีครับ" }] } }],
            "usageMetadata": { "promptTokenCount": 10, "candidatesTokenCount": 4 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Hello" } }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 4 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let make_req = |model: &str| AgenticChatRequest {
        agent_id: Some("general-chat".into()),
        run_id: None,
        project_name: None,
        project_id: None,
        tier: Tier::Primary,
        model: Some(model.into()),
        temperature: None,
        messages: vec![ChatMessage::user("สวัสดี")],
        mcp_servers: Vec::new(),
        tool_permissions: BTreeMap::new(),
        enable_builtin_tools: true,
        builtin_tool_policies: BTreeMap::new(),
        temporary: false,
        max_tool_calls: 4,
        execution_budget_usd: None,
        background: false,
        local_only: false,
    };

    router
        .chat_with_builtins_in_generation(
            make_req("gemini/gemini-helium"),
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();
    router
        .chat_with_builtins_in_generation(
            make_req("openai/gpt-4o-mini"),
            &mcp,
            Some(&ctx),
            None,
            &StopSignal::default(),
            0,
        )
        .await
        .unwrap();

    let reqs = server.received_requests().await.unwrap();
    let gem_body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let gem_decls = gem_body["tools"][0]["functionDeclarations"]
        .as_array()
        .unwrap();
    assert!(
        gem_decls
            .iter()
            .any(|d| d["name"] == "builtin__project_write_file")
            && gem_decls.iter().any(|d| d["name"] == "builtin__shell_run")
    );
    assert!(
        !contains_key(&gem_body["tools"], "additionalProperties"),
        "Gemini declarations must not contain additionalProperties: {}",
        gem_body["tools"]
    );

    let oai_body: Value = serde_json::from_slice(&reqs[1].body).unwrap();
    let oai_write = oai_body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["function"]["name"] == "builtin__project_write_file")
        .unwrap();
    assert_eq!(
        oai_write["function"]["parameters"]["additionalProperties"],
        false
    );
}

#[tokio::test]
async fn full_general_chat_and_google_workspace_registry_produces_valid_gemini_tool_schemas() {
    fn contains_key(value: &Value, needle: &str) -> bool {
        match value {
            Value::Object(map) => {
                map.contains_key(needle) || map.values().any(|v| contains_key(v, needle))
            }
            Value::Array(items) => items.iter().any(|v| contains_key(v, needle)),
            _ => false,
        }
    }

    fn assert_valid_gemini_node(node: &Value, path: &str) {
        let obj = node
            .as_object()
            .unwrap_or_else(|| panic!("{path}: schema node must be an object: {node}"));
        if let Some(ty) = obj.get("type").and_then(Value::as_str) {
            if ty == "array" {
                let items = obj
                    .get("items")
                    .and_then(Value::as_object)
                    .unwrap_or_else(|| panic!("{path}: array schema missing `items`: {node}"));
                let has_type = items.get("type").and_then(Value::as_str).is_some();
                let has_any_of = items
                    .get("anyOf")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty());
                assert!(
                    has_type || has_any_of,
                    "{path}: array `items` missing `type`/`anyOf`: {node}"
                );
                assert_valid_gemini_node(obj.get("items").unwrap(), &format!("{path}.items"));
            } else if ty == "object" && !obj.contains_key("anyOf") {
                assert!(
                    obj.get("properties")
                        .and_then(Value::as_object)
                        .is_some_and(|m| !m.is_empty()),
                    "{path}: object schema must have non-empty `properties`: {node}"
                );
            }
        }
        if let Some(props) = obj.get("properties").and_then(Value::as_object) {
            for (k, v) in props {
                assert_valid_gemini_node(v, &format!("{path}.properties.{k}"));
            }
        }
        if let Some(branches) = obj.get("anyOf").and_then(Value::as_array) {
            for (i, b) in branches.iter().enumerate() {
                assert_valid_gemini_node(b, &format!("{path}.anyOf[{i}]"));
            }
        }
    }

    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.root()).unwrap();

    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "gemini".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("AIzaTestGeminiRegistryKey123".into()),
            monthly_budget_usd: Some(10.0),
            ..Default::default()
        },
    );
    cfg.chat.enable_builtin_tools = true;
    cfg.chat.enable_coding_tools = true;
    for id in ["gmail", "google-sheets", "google-drive", "google-calendar"] {
        cfg.mcp_servers.insert(
            id.into(),
            McpServerConfig {
                enabled: true,
                mode: Some(McpServerMode::Mock),
                synthetic: true,
                ..Default::default()
            },
        );
    }

    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let brain = Brain::new(paths.brain_dir());
    brain.ensure_defaults().unwrap();
    let mcp = Arc::new(McpManager::from_config(&cfg));
    let keys = BTreeMap::from([("gemini".into(), "AIzaTestGeminiRegistryKey123".into())]);
    let router = Arc::new(Router::with_http_client(
        test_http(),
        cfg.clone(),
        keys,
        db.clone(),
    ));
    let config = crate::config::Config {
        paths: paths.clone(),
        config: cfg,
        auth: AuthStore::default(),
    };

    Mock::given(method("POST"))
        .and(path("/models/gemini-2.5-flash:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{ "content": { "role": "model", "parts": [{ "text": "Registry OK" }] } }],
            "usageMetadata": { "promptTokenCount": 12, "candidatesTokenCount": 4 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-gemini-schema-audit"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    let req = AgenticChatRequest {
        agent_id: Some("general-chat".into()),
        run_id: None,
        project_name: None,
        project_id: None,
        tier: Tier::Primary,
        model: Some("gemini/gemini-2.5-flash".into()),
        temperature: None,
        messages: vec![ChatMessage::user("List my tools")],
        mcp_servers: vec![
            "gmail".into(),
            "google-sheets".into(),
            "google-drive".into(),
            "google-calendar".into(),
        ],
        tool_permissions: BTreeMap::new(),
        enable_builtin_tools: true,
        builtin_tool_policies: BTreeMap::new(),
        temporary: false,
        max_tool_calls: 4,
        execution_budget_usd: None,
        background: false,
        local_only: false,
    };

    router
        .chat_with_builtins_in_generation(req, &mcp, Some(&ctx), None, &StopSignal::default(), 0)
        .await
        .unwrap();

    let reqs = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let decls = body["tools"][0]["functionDeclarations"]
        .as_array()
        .expect("expected functionDeclarations array");
    assert!(
        decls.len() >= 30,
        "expected full General Chat + Workspace tool registry, got {}",
        decls.len()
    );

    for forbidden in [
        "$schema",
        "additionalProperties",
        "$defs",
        "default",
        "examples",
        "const",
        "uniqueItems",
    ] {
        assert!(
            !contains_key(&body["tools"], forbidden),
            "forbidden Gemini schema keyword `{forbidden}` leaked into request"
        );
    }

    for decl in decls {
        let name = decl["name"].as_str().unwrap_or("<unnamed>");
        if let Some(params) = decl.get("parameters") {
            assert_valid_gemini_node(params, &format!("{name}.parameters"));
        }
    }

    for sheet_tool in ["google_sheets__append_rows", "google_sheets__update_sheet"] {
        let decl = decls
            .iter()
            .find(|d| d["name"] == sheet_tool)
            .unwrap_or_else(|| panic!("missing `{sheet_tool}` in Gemini declarations"));
        assert_eq!(
            decl["parameters"]["properties"]["values"]["items"]["items"]["type"], "string",
            "2D `values` schema must define nested items type for `{sheet_tool}`"
        );
    }
}

#[tokio::test]
async fn brain_write_and_brain_search_report_honest_vector_status_and_match_thai_hybrid() {
    use crate::domain::brain::BrainMatchMode;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(|req: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let input = body["input"].as_str().unwrap_or("");
            let vec = if input.contains("กาแฟ") || input.contains("NEXUS-BRAIN-2026") {
                vec![1.0, 0.0, 0.0]
            } else if input.contains("เครื่องดื่มที่ชอบ") {
                vec![0.35, 0.936_749_7, 0.0]
            } else {
                vec![0.0, 0.0, 1.0]
            };
            ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "embedding": vec }],
                "usage": { "prompt_tokens": 5 }
            }))
        })
        .mount(&server)
        .await;

    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.root()).unwrap();
    let mut cfg = NexusConfig::default();
    cfg.memory.semantic_search_enabled = true;
    cfg.memory.embedding_provider = crate::config::EmbeddingProvider::Openai;
    cfg.memory.embedding_model = Some("openai/text-embedding-3-small".into());
    cfg.memory.min_score = 0.25;
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            enabled: Some(true),
            monthly_budget_usd: Some(20.0),
            ..Default::default()
        },
    );
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let brain = Brain::new(paths.brain_dir());
    let mcp = Arc::new(McpManager::from_config(&cfg));
    let keys = BTreeMap::from([("openai".into(), "sk-test-thai-tools-123".into())]);
    let router = Arc::new(Router::with_http_client(
        test_http(),
        cfg.clone(),
        keys,
        db.clone(),
    ));
    let config = crate::config::Config {
        paths: paths.clone(),
        config: cfg,
        auth: AuthStore::default(),
    };
    let ctx = BuiltinToolContext {
        db: &db,
        brain: &brain,
        brain_index_events: None,
        events: None,
        router: &router,
        mcp: &mcp,
        paths: &paths,
        config: &config,
        local_only: false,
        temporary: false,
        thread_id: None,
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: None,
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    let write_out = execute_builtin_tool(
        &ctx,
        "brain_write",
        &json!({
            "path": "coffee.md",
            "scope": "personal",
            "mode": "create",
            "content": "# Preferences\n\nNEXUS-BRAIN-2026: ชอบกาแฟคั่วกลางไม่ใส่น้ำตาล\n"
        }),
    )
    .await
    .unwrap();
    assert_eq!(write_out.payload["vectorIndexed"], true, "{write_out:?}");
    assert_eq!(write_out.payload["vectorChunks"], 1, "{write_out:?}");
    assert_eq!(write_out.payload["indexedChunks"], 1, "{write_out:?}");
    assert!(write_out.payload.get("embeddingWarning").is_none());

    let sem = execute_builtin_tool(
        &ctx,
        "brain_search",
        &json!({ "query": "เครื่องดื่มที่ชอบ", "scope": "personal" }),
    )
    .await
    .unwrap();
    assert_eq!(sem.brain_citations.len(), 1, "{sem:?}");
    assert_eq!(sem.brain_citations[0].file_path, "personal/coffee.md");
    assert_eq!(sem.brain_citations[0].match_mode, BrainMatchMode::Vector);
    assert!((sem.brain_citations[0].score - 0.35).abs() < 0.001);

    let unrelated = execute_builtin_tool(&ctx, "brain_search", &json!({ "query": "สวัสดี" }))
        .await
        .unwrap();
    assert_eq!(unrelated.payload["count"], 0);
    assert!(unrelated.brain_citations.is_empty());

    for args in [
        json!({ "query": "ฉันชอบกาแฟแบบไหน" }),
        json!({ "query": "ฉันชอบกาแฟแบบไหน", "scope": "personal" }),
    ] {
        let out = execute_builtin_tool(&ctx, "brain_search", &args)
            .await
            .unwrap();
        assert_eq!(out.brain_citations.len(), 1, "{out:?}");
        assert_eq!(out.brain_citations[0].file_path, "personal/coffee.md");
        assert_eq!(out.brain_citations[0].match_mode, BrainMatchMode::Hybrid);
    }
}
