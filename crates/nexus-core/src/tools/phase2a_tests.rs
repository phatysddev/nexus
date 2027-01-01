use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::config::{NexusConfig, NexusPaths, ProviderConfig, ToolPermission};
use crate::domain::approval::ApprovalStatus;
use crate::domain::task::{AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus};
use crate::providers::router::ChatMessage;
use crate::scheduler::{EventEmitter, RuntimeEvent};
use crate::services::NexusRuntime;
use crate::services::chat_service::ChatInput;
use crate::services::image_sanitizer::tests::minimal_png;
use crate::storage::artifact_repo::NewArtifact;
use crate::storage::sqlite::now_unix;
use crate::tools::{
    BuiltinToolContext, BuiltinToolError, builtin_fn_name, builtin_tool_specs,
    effective_builtin_permission_with_config, execute_builtin_tool, find_builtin_tool,
};

#[derive(Clone, Debug)]
struct RecordedToolProgress {
    thread_id: String,
    phase: String,
    tool_name: String,
    model: String,
    count: u32,
}

#[derive(Default)]
struct IndexEvents {
    chat_log: Mutex<Vec<String>>,
    brain_reports: Mutex<Vec<crate::domain::brain::BrainIndexSyncReport>>,
    tool_progress: Mutex<Vec<RecordedToolProgress>>,
}

impl EventEmitter for IndexEvents {
    fn emit(&self, event: RuntimeEvent<'_>) {
        match event {
            RuntimeEvent::ChatActivityStep(evt) => {
                let v = json!(evt);
                self.chat_log.lock().unwrap().push(format!(
                    "{}:{}",
                    v["kind"].as_str().unwrap(),
                    v["status"].as_str().unwrap()
                ));
            }
            RuntimeEvent::ChatDelta(evt) => self.chat_log.lock().unwrap().push(evt.delta.into()),
            RuntimeEvent::BrainIndexUpdated(report) => {
                self.brain_reports.lock().unwrap().push(report.clone());
            }
            RuntimeEvent::ChatToolProgress(evt) => {
                self.tool_progress
                    .lock()
                    .unwrap()
                    .push(RecordedToolProgress {
                        thread_id: evt.thread_id.to_string(),
                        phase: evt.phase.to_string(),
                        tool_name: evt.tool_name.to_string(),
                        model: evt.model.to_string(),
                        count: evt.count,
                    });
            }
            _ => {}
        }
    }
    fn notify(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn setup_runtime(
    server: &MockServer,
    image_gen: Option<&str>,
    local_only: bool,
) -> (TempDir, NexusRuntime) {
    setup_runtime_with_events(
        server,
        image_gen,
        local_only,
        Arc::new(IndexEvents::default()),
    )
}

fn setup_runtime_with_events(
    server: &MockServer,
    image_gen: Option<&str>,
    local_only: bool,
    events: Arc<IndexEvents>,
) -> (TempDir, NexusRuntime) {
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    std::fs::create_dir_all(paths.root()).unwrap();

    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("sk-test-phase2a-key-123456".into()),
            monthly_budget_usd: Some(25.0),
            ..Default::default()
        },
    );
    cfg.models.primary = Some("openai/gpt-4o-mini".into());
    cfg.routing.image_gen = image_gen.map(str::to_string);
    cfg.privacy.local_only_requests = local_only;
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
    let rt = NexusRuntime::at(paths, events).unwrap();
    (dir, rt)
}

#[tokio::test]
async fn general_chat_advertises_interactive_tools_only_in_persistent_threads() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);
    let cfg = crate::config::Config::load(rt.paths().clone()).unwrap();
    assert!(cfg.config.chat.enable_builtin_tools);
    assert!(!cfg.config.chat.enable_coding_tools);
    assert!(!rt.get_preferences().chat_expand_summary_by_default);

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "ok"}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        })))
        .expect(2)
        .mount(&server)
        .await;

    for temporary in [false, true] {
        rt.chat(ChatInput {
            conversation_id: format!("schema-mode-{temporary}"),
            messages: vec![ChatMessage::user("บันทึกโน้ตลง Personal Brain")],
            auto_route: Some(false),
            temporary,
            project_id: None,
            ..Default::default()
        })
        .await
        .unwrap();
    }

    let requests = server.received_requests().await.unwrap();
    for (request, temporary) in requests.iter().zip([false, true]) {
        let body: Value = request.body_json().unwrap();
        let names: Vec<_> = body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["function"]["name"].as_str())
            .collect();
        for tool in [
            "time_now",
            "brain_search",
            "tasks_list",
            "projects_list",
            "project_read_file",
            "project_search_files",
            "git_status_diff",
            "runtime_status",
            "usage_summary",
            "agents_list",
            "image_generate",
            "image_edit",
        ] {
            assert!(
                names.contains(&builtin_fn_name(tool).as_str()),
                "{tool} missing"
            );
        }
        for tool in ["brain_write", "tasks_create", "tasks_update"] {
            assert_eq!(
                names.contains(&builtin_fn_name(tool).as_str()),
                !temporary,
                "{tool}"
            );
        }
        assert!(!names.contains(&"builtin__project_write_file"));
        assert!(!names.contains(&"builtin__shell_run"));
        assert_eq!(
            body["messages"]
                .to_string()
                .contains("This session is in Temporary Chat."),
            temporary
        );
    }
    server.verify().await;
}

#[tokio::test]
async fn phase2a_schemas_append_deterministically_and_respect_deny() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);

    let specs = builtin_tool_specs();
    assert_eq!(specs.len(), 18);
    let tail: Vec<&str> = specs[12..16].iter().map(|s| s.name).collect();
    assert_eq!(
        tail,
        vec![
            "brain_write",
            "tasks_update",
            "image_generate",
            "image_edit"
        ]
    );

    // Default policies: brain_write/tasks_update/image_edit = ask, image_generate = allow.
    let cfg = crate::config::Config::load(rt.paths().clone()).unwrap();
    assert_eq!(
        effective_builtin_permission_with_config(
            find_builtin_tool("brain_write").unwrap(),
            &cfg.config,
            &cfg.config.chat.builtin_tool_policies
        ),
        ToolPermission::Ask
    );
    assert_eq!(
        effective_builtin_permission_with_config(
            find_builtin_tool("tasks_update").unwrap(),
            &cfg.config,
            &cfg.config.chat.builtin_tool_policies
        ),
        ToolPermission::Ask
    );
    assert_eq!(
        effective_builtin_permission_with_config(
            find_builtin_tool("image_generate").unwrap(),
            &cfg.config,
            &cfg.config.chat.builtin_tool_policies
        ),
        ToolPermission::Allow
    );
    assert_eq!(
        effective_builtin_permission_with_config(
            find_builtin_tool("image_edit").unwrap(),
            &cfg.config,
            &cfg.config.chat.builtin_tool_policies
        ),
        ToolPermission::Ask
    );

    // Verify transferPrivateReferenceImages = deny blocks image_edit even without explicit override.
    let mut denied_cfg = cfg.config.clone();
    denied_cfg.governance.action_matrix.insert(
        "transferPrivateReferenceImages".into(),
        ToolPermission::Deny,
    );
    assert_eq!(
        effective_builtin_permission_with_config(
            find_builtin_tool("image_edit").unwrap(),
            &denied_cfg,
            &denied_cfg.chat.builtin_tool_policies
        ),
        ToolPermission::Deny
    );

    // Verify deny excludes tool schemas from LLM payload while keeping remaining order exact.
    let mut disk_cfg = cfg.config.clone();
    disk_cfg
        .chat
        .builtin_tool_policies
        .insert("brain_write".into(), ToolPermission::Deny);
    disk_cfg
        .chat
        .builtin_tool_policies
        .insert("image_edit".into(), ToolPermission::Deny);
    std::fs::write(
        rt.paths().config_file(),
        serde_json::to_string_pretty(&disk_cfg).unwrap(),
    )
    .unwrap();

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "ok" } }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 4 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let _ = rt
        .chat(ChatInput {
            conversation_id: "conv-deny-check".into(),
            messages: vec![ChatMessage::user("hello")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();

    let reqs = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let names: Vec<&str> = body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&"builtin__brain_write"));
    assert!(!names.contains(&"builtin__image_edit"));
    assert!(names.contains(&"builtin__tasks_update"));
    assert!(names.contains(&"builtin__image_generate"));
    let expected: Vec<String> = specs
        .iter()
        .filter(|s| s.name != "brain_write" && s.name != "image_edit")
        .map(|s| builtin_fn_name(s.name))
        .collect();
    let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_eq!(names, expected_refs);
}

#[tokio::test]
async fn brain_write_validates_redacts_indexes_approves_and_blocks_temporary_chat() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, None, true);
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
        local_only: true,
        temporary: false,
        thread_id: Some("conv-brain"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-brain"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    // 1. Create note with secret and home path -> redacted + collapsed + immediately searchable via FTS5.
    let created = execute_builtin_tool(
        &ctx,
        "brain_write",
        &json!({
            "path": "notes/phase2a.md",
            "content": "# Phase2A Launch\nUniqueTokenOmega with key sk-leak1234567890 at /Users/alice/project\n",
            "mode": "create",
            "scope": "personal"
        }),
    )
    .await
    .unwrap();
    assert_eq!(created.payload["path"], "personal/notes/phase2a.md");
    assert_eq!(created.payload["secretsRedacted"], true);
    let saved = rt.brain.read("personal/notes/phase2a.md").unwrap();
    assert!(!saved.contains("sk-leak1234567890"));
    assert!(saved.contains("[REDACTED]"));
    assert!(!saved.contains("/Users/alice/"));
    assert!(saved.contains("~/"));

    let found = execute_builtin_tool(
        &ctx,
        "brain_search",
        &json!({ "query": "UniqueTokenOmega" }),
    )
    .await
    .unwrap();
    assert!(found.payload["count"].as_u64().unwrap() >= 1);
    assert!(
        found
            .brain_sources
            .contains(&"personal/notes/phase2a.md".to_string())
    );

    // 2. Duplicate create fails cleanly suggesting append or overwrite.
    let dup = execute_builtin_tool(
        &ctx,
        "brain_write",
        &json!({ "path": "notes/phase2a.md", "content": "dup", "mode": "create" }),
    )
    .await
    .unwrap_err();
    assert!(dup.to_string().contains("append") && dup.to_string().contains("overwrite"));

    // 3. Append and overwrite work cleanly.
    execute_builtin_tool(
        &ctx,
        "brain_write",
        &json!({ "path": "notes/phase2a.md", "content": "AppendedLineBeta", "mode": "append" }),
    )
    .await
    .unwrap();
    assert!(
        rt.brain
            .read("personal/notes/phase2a.md")
            .unwrap()
            .contains("AppendedLineBeta")
    );
    execute_builtin_tool(
        &ctx,
        "brain_write",
        &json!({ "path": "notes/phase2a.md", "content": "# Replaced\nFreshBodyGamma", "mode": "overwrite" }),
    )
    .await
    .unwrap();
    let overwritten = rt.brain.read("personal/notes/phase2a.md").unwrap();
    assert!(overwritten.contains("FreshBodyGamma"));
    assert!(!overwritten.contains("AppendedLineBeta"));

    // 4. Reject traversal, absolute path, non-.md, secret names, and >32KB payloads.
    for bad in [
        "../escape.md",
        "/etc/passwd.md",
        "notes/file.txt",
        ".env",
        "auth.json",
        "personal/.env.md",
    ] {
        assert!(
            execute_builtin_tool(&ctx, "brain_write", &json!({ "path": bad, "content": "x" }))
                .await
                .is_err(),
            "expected `{bad}` to be rejected"
        );
    }
    let huge = "a".repeat(32 * 1024 + 1);
    assert!(
        execute_builtin_tool(
            &ctx,
            "brain_write",
            &json!({ "path": "big.md", "content": huge })
        )
        .await
        .is_err()
    );

    // 5. Reject symlink escape inside brain/.
    #[cfg(unix)]
    {
        let outside_dir = TempDir::new().unwrap();
        let target = outside_dir.path().join("outside.md");
        std::fs::write(&target, "outside").unwrap();
        std::fs::create_dir_all(rt.brain.root().join("personal")).unwrap();
        let link = rt.brain.root().join("personal/sym.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(
            execute_builtin_tool(
                &ctx,
                "brain_write",
                &json!({ "path": "personal/sym.md", "content": "hacked", "mode": "overwrite" })
            )
            .await
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "outside");
    }

    // 6. Temporary Chat blocks brain_write cleanly.
    let temp_ctx = BuiltinToolContext {
        temporary: true,
        ..ctx
    };
    let temp_err = execute_builtin_tool(
        &temp_ctx,
        "brain_write",
        &json!({ "path": "temp.md", "content": "should not save" }),
    )
    .await
    .unwrap_err();
    assert!(temp_err.to_string().contains("Temporary Chat"));
    assert!(!rt.brain.exists("personal/temp.md"));

    // 7. Approval Gate pause on `ask` and execution on `approve_once`.
    let events = Arc::new(IndexEvents::default());
    let (_dir2, rt2) = setup_runtime_with_events(&server, None, false, events.clone());
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_bw",
                        "type": "function",
                        "function": {
                            "name": "builtin__brain_write",
                            "arguments": "{\"path\":\"approved-note.md\",\"content\":\"# Approved\\nSaved via gate\",\"mode\":\"create\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 12 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let paused = rt2
        .chat(ChatInput {
            conversation_id: "conv-bw-ask".into(),
            messages: vec![ChatMessage::user("Save a note")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(paused.pending_approvals.len(), 1);
    assert!(!rt2.brain.exists("personal/approved-note.md"));
    assert_eq!(
        paused.pending_approvals[0].origin,
        crate::domain::approval::ApprovalOrigin::ChatInline
    );
    assert_eq!(paused.tool_calls[0].status, "approval_required");

    let approval_id = paused.pending_approvals[0].id;
    let resolved = rt2
        .resolve_approval(approval_id, "approve_once".into())
        .await
        .unwrap();
    assert!(resolved.executed);
    assert_eq!(resolved.approval.status, ApprovalStatus::ApprovedOnce);
    assert!(rt2.brain.exists("personal/approved-note.md"));
    {
        let db = rt2.db.lock().unwrap();
        let (files, chunks): (i64, i64) = db.conn().query_row(
            "SELECT (SELECT count(*) FROM brain_files WHERE file_path = ?1),
                    (SELECT count(*) FROM brain_chunks WHERE file_path = ?1 AND content LIKE '%Saved via gate%')",
            ["personal/approved-note.md"],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!((files, chunks), (1, 1));
    }
    let thread = rt2.get_chat_thread("conv-bw-ask".into()).unwrap().unwrap();
    let assistant = thread.messages.last().unwrap();
    assert_eq!(assistant.content, "Created personal/approved-note.md");
    assert_eq!(assistant.metadata["toolCalls"][0]["status"], "executed");
    assert_eq!(assistant.metadata["pendingApprovals"], json!([]));
    assert!(assistant.metadata["statusMessage"].is_null());
    let patch = resolved.delivery.unwrap().message_patch.unwrap();
    assert_eq!(patch["content"], assistant.content);
    assert_eq!(patch["toolCalls"], assistant.metadata["toolCalls"]);
    let emitted = events.brain_reports.lock().unwrap();
    assert_eq!(emitted.len(), 1);
    assert!(emitted[0].status.indexed_files > 0);
    assert!(emitted[0].status.indexed_chunks > 0);
    assert!(!emitted[0].status.watcher_running);
}

#[tokio::test]
async fn tasks_update_validates_redacts_and_blocks_temporary_chat() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, None, true);
    let now = now_unix();
    {
        let db = rt.db.lock().unwrap();
        db.upsert_task(&TaskRecord {
            id: "task-p2a".into(),
            title: "Original title".into(),
            project_id: None,
            goal_prompt: "Original description".into(),
            assigned_agent_id: None,
            participating_agents: Vec::new(),
            status: TaskStatus::Todo,
            priority: TaskPriority::Normal,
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
        local_only: true,
        temporary: false,
        thread_id: Some("conv-tasks"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-tasks"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };

    // Valid update + secret redaction.
    let updated = execute_builtin_tool(
        &ctx,
        "tasks_update",
        &json!({
            "task_id": "task-p2a",
            "status": "in_progress",
            "priority": "high",
            "title": "Updated with sk-secretkey987654",
            "description": "See /Users/bob/repo"
        }),
    )
    .await
    .unwrap();
    assert_eq!(updated.payload["status"], "in_progress");
    assert_eq!(updated.payload["priority"], "high");
    let row = rt.db.lock().unwrap().get_task("task-p2a").unwrap().unwrap();
    assert_eq!(row.status, TaskStatus::InProgress);
    assert_eq!(row.priority, TaskPriority::High);
    assert!(!row.title.contains("sk-secretkey987654"));
    assert!(row.title.contains("[REDACTED]"));
    assert!(row.goal_prompt.contains("~/"));

    // Reject unknown task_id (never silently insert).
    assert!(
        execute_builtin_tool(
            &ctx,
            "tasks_update",
            &json!({ "task_id": "task-does-not-exist", "status": "done" })
        )
        .await
        .is_err()
    );
    assert!(
        rt.db
            .lock()
            .unwrap()
            .get_task("task-does-not-exist")
            .unwrap()
            .is_none()
    );

    // Reject invalid status.
    assert!(
        execute_builtin_tool(
            &ctx,
            "tasks_update",
            &json!({ "task_id": "task-p2a", "status": "bogus_status" })
        )
        .await
        .is_err()
    );

    // Reject missing update fields.
    assert!(
        execute_builtin_tool(&ctx, "tasks_update", &json!({ "task_id": "task-p2a" }))
            .await
            .is_err()
    );

    // Blocked in Temporary Chat.
    let temp_ctx = BuiltinToolContext {
        temporary: true,
        ..ctx
    };
    let err = execute_builtin_tool(
        &temp_ctx,
        "tasks_update",
        &json!({ "task_id": "task-p2a", "status": "done" }),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("Temporary Chat"));
}

#[tokio::test]
async fn image_generate_checks_config_local_only_saves_metadata_and_caps_per_turn() {
    let server = MockServer::start().await;

    // 1. Actionable error when routing.imageGen is unset.
    let (_dir_unset, rt_unset) = setup_runtime(&server, None, false);
    let cfg_unset = crate::config::Config::load(rt_unset.paths().clone()).unwrap();
    let r_unset = rt_unset.router();
    let m_unset = rt_unset.mcp();
    let ctx_unset = BuiltinToolContext {
        db: &rt_unset.db,
        brain: &rt_unset.brain,
        brain_index_events: None,
        events: None,
        router: &r_unset,
        mcp: &m_unset,
        paths: rt_unset.paths(),
        config: &cfg_unset,
        local_only: false,
        temporary: false,
        thread_id: Some("conv-img-unset"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-img-unset"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };
    let unset_err = execute_builtin_tool(
        &ctx_unset,
        "image_generate",
        &json!({ "prompt": "a pixel lantern" }),
    )
    .await
    .unwrap_err();
    assert!(
        unset_err
            .to_string()
            .contains("Settings → Models & Providers")
    );

    // 2. Local-only blocks BEFORE any HTTP request (enhancer or image gen).
    let (_dir_local, rt_local) =
        setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), true);
    let cfg_local = crate::config::Config::load(rt_local.paths().clone()).unwrap();
    let r_local = rt_local.router();
    let m_local = rt_local.mcp();
    let ctx_local = BuiltinToolContext {
        db: &rt_local.db,
        brain: &rt_local.brain,
        brain_index_events: None,
        events: None,
        router: &r_local,
        mcp: &m_local,
        paths: rt_local.paths(),
        config: &cfg_local,
        local_only: true,
        temporary: false,
        thread_id: Some("conv-img-local"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-img-local"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };
    let local_err = execute_builtin_tool(
        &ctx_local,
        "image_generate",
        &json!({ "prompt": "a pixel lantern" }),
    )
    .await
    .unwrap_err();
    assert!(matches!(local_err, BuiltinToolError::LocalOnly(_)));
    assert!(server.received_requests().await.unwrap().is_empty());

    // 3. Success saves artifact, populates top-level metadata, and caps at 2 image calls per turn.
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);
    let png_b64 = base64::engine::general_purpose::STANDARD.encode(minimal_png(16, 16, false));

    // Turn 1: LLM calls image_generate 3 times (3rd must be blocked by per-turn cap).
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [
                        { "id": "img1", "type": "function", "function": { "name": "builtin__image_generate", "arguments": "{\"prompt\":\"lantern one\",\"aspect_ratio\":\"1:1\"}" } },
                        { "id": "img2", "type": "function", "function": { "name": "builtin__image_generate", "arguments": "{\"prompt\":\"lantern two\",\"aspect_ratio\":\"16:9\"}" } },
                        { "id": "img3", "type": "function", "function": { "name": "builtin__image_generate", "arguments": "{\"prompt\":\"lantern three\"}" } }
                    ]
                }
            }],
            "usage": { "prompt_tokens": 50, "completion_tokens": 20 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;

    // Enhancer & final turn responses.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Warm glowing lantern pixel art sprite on dark background" } }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 10 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "b64_json": png_b64 }]
        })))
        .expect(2)
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "conv-img-gen".into(),
            messages: vec![ChatMessage::user("Generate lanterns")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();

    assert!(out.artifact_id.is_some());
    assert!(out.image_data_url.is_some());
    assert_eq!(out.exif_stripped, Some(false));
    assert_eq!(
        out.image_model.as_deref(),
        Some("openai/gpt-image-2.5-sunburst")
    );
    assert!(
        out.tool_calls
            .iter()
            .any(|t| t.tool_name == "image_generate" && t.status == "denied")
    );

    let thread = rt
        .db
        .lock()
        .unwrap()
        .get_chat_thread("conv-img-gen")
        .unwrap()
        .unwrap();
    let meta = &thread.messages.last().unwrap().metadata;
    assert_eq!(meta["artifactId"], json!(out.artifact_id));
    assert_eq!(meta["runId"], json!(out.run_id));
    assert_eq!(meta["imageModel"], json!("openai/gpt-image-2.5-sunburst"));
    assert_eq!(meta["exifStripped"], json!(false));
    assert!(meta["costUsd"].as_f64().is_some());
}

#[tokio::test]
async fn image_edit_rejects_cross_thread_strips_exif_pauses_and_preserves_lineage() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);

    // Seed an artifact owned by thread-A (with EXIF bytes!) and another in thread-B.
    let general_dir = rt.paths().artifacts_dir().join("general");
    std::fs::create_dir_all(&general_dir).unwrap();
    let path_a = general_dir.join("seed-a.png");
    let path_b = general_dir.join("seed-b.png");
    std::fs::write(&path_a, minimal_png(16, 16, true)).unwrap();
    std::fs::write(&path_b, minimal_png(16, 16, true)).unwrap();

    {
        let db = rt.db.lock().unwrap();
        db.insert_artifact(NewArtifact {
            id: "art-thread-a".into(),
            run_id: "art-thread-a".into(),
            agent_id: "general-chat".into(),
            kind: "image".into(),
            parent_artifact_id: None,
            edited_from: None,
            variant_index: 0,
            file_path: path_a.display().to_string(),
            prompt_used: "seed a".into(),
            provider: "openai".into(),
            model: "openai/gpt-image-2.5-sunburst".into(),
            reference_ids_json: "[]".into(),
            cost_usd: 0.04,
        })
        .unwrap();
        db.insert_artifact(NewArtifact {
            id: "art-thread-b".into(),
            run_id: "art-thread-b".into(),
            agent_id: "general-chat".into(),
            kind: "image".into(),
            parent_artifact_id: None,
            edited_from: None,
            variant_index: 0,
            file_path: path_b.display().to_string(),
            prompt_used: "seed b".into(),
            provider: "openai".into(),
            model: "openai/gpt-image-2.5-sunburst".into(),
            reference_ids_json: "[]".into(),
            cost_usd: 0.04,
        })
        .unwrap();
    }

    {
        let db = rt.db.lock().unwrap();
        db.append_chat_message(&crate::storage::chat_repo::NewChatMessage {
            thread_id: "thread-a",
            role: "assistant",
            content: "",
            metadata: &json!({
                "artifactId": "art-thread-a",
                "artifactPath": path_a.display().to_string(),
                "imageModel": "openai/gpt-image-2.5-sunburst",
            }),
            agent_id: Some("general-chat"),
            model_id: Some("openai/gpt-image-2.5-sunburst"),
            title_hint: Some("Seed A"),
            project_id: None,
            now: now_unix(),
        })
        .unwrap();
        db.append_chat_message(&crate::storage::chat_repo::NewChatMessage {
            thread_id: "thread-b",
            role: "assistant",
            content: "",
            metadata: &json!({
                "artifactId": "art-thread-b",
                "artifactPath": path_b.display().to_string(),
                "imageModel": "openai/gpt-image-2.5-sunburst",
            }),
            agent_id: Some("general-chat"),
            model_id: Some("openai/gpt-image-2.5-sunburst"),
            title_hint: Some("Seed B"),
            project_id: None,
            now: now_unix(),
        })
        .unwrap();
    }

    // 1. Cross-thread artifact ID rejected cleanly.
    let cfg = crate::config::Config::load(rt.paths().clone()).unwrap();
    let router = rt.router();
    let mcp = rt.mcp();
    let ctx_a = BuiltinToolContext {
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
        thread_id: Some("thread-a"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-edit-check"),
        stop_generation: 0,
        scoped_project: None,
        stop_controller: None,
    };
    let cross_err = execute_builtin_tool(
        &ctx_a,
        "image_edit",
        &json!({ "prompt": "make it blue", "target_artifact_id": "art-thread-b" }),
    )
    .await
    .unwrap_err();
    assert!(cross_err.to_string().contains("does not belong"));

    // 2. Valid edit pauses at Cloud Image Transfer Approval Gate with EXIF stripped.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "edit_1",
                        "type": "function",
                        "function": {
                            "name": "builtin__image_edit",
                            "arguments": "{\"prompt\":\"make the sky blue\",\"target_artifact_id\":\"art-thread-a\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 40, "completion_tokens": 12 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;

    let paused = rt
        .chat(ChatInput {
            conversation_id: "thread-a".into(),
            messages: vec![ChatMessage::user("Change the sky to blue")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(paused.pending_approvals.len(), 1);
    let approval = &paused.pending_approvals[0];
    assert_eq!(approval.server_id, "cloud_image_transfer");
    assert_eq!(approval.tool_name, "transfer_reference_images");
    let preview: Value = serde_json::from_str(&approval.payload_json).unwrap();
    assert_eq!(preview["exifStripped"], json!(true));
    assert_eq!(preview["editedFrom"], json!("seed-a.png"));

    // 3. Approve once -> executes edit, preserves parentArtifactId / editedFrom / rolled-up costUsd.
    let edited_b64 = base64::engine::general_purpose::STANDARD.encode(minimal_png(16, 16, false));
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Change sky to crisp blue." } }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 8 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/images/edits"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "b64_json": edited_b64 }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let resolved = rt
        .resolve_approval(approval.id, "approve_once".into())
        .await
        .unwrap();
    assert!(resolved.executed);
    assert_eq!(resolved.approval.status, ApprovalStatus::ApprovedOnce);

    let thread = rt
        .db
        .lock()
        .unwrap()
        .get_chat_thread("thread-a")
        .unwrap()
        .unwrap();
    let msg_meta = &thread.messages.last().unwrap().metadata;
    assert_eq!(msg_meta["parentArtifactId"], json!("art-thread-a"));
    assert_eq!(msg_meta["editedFrom"], json!("seed-a.png"));
    assert_eq!(msg_meta["exifStripped"], json!(true));
    assert_eq!(
        msg_meta["approvalOutcomes"][0]["status"],
        json!("approved_once")
    );
    assert!(msg_meta["costUsd"].as_f64().is_some());
    assert!(msg_meta["artifactId"].as_str().is_some());

    let new_art_id = msg_meta["artifactId"].as_str().unwrap();
    let art_row = rt
        .db
        .lock()
        .unwrap()
        .get_artifact(new_art_id)
        .unwrap()
        .unwrap();
    assert_eq!(art_row.parent_artifact_id.as_deref(), Some("art-thread-a"));
    assert_eq!(art_row.edited_from.as_deref(), Some("seed-a.png"));

    // Verify no extraneous unused import warnings in test builds.
    let _ = BTreeMap::<String, String>::new();
}

#[tokio::test]
async fn image_generate_emits_generating_image_progress_before_completion() {
    let server = MockServer::start().await;
    let events = Arc::new(IndexEvents::default());
    let (_dir, rt) = setup_runtime_with_events(
        &server,
        Some("openai/gpt-image-2.5-sunburst"),
        false,
        events.clone(),
    );
    let png_b64 = base64::engine::general_purpose::STANDARD.encode(minimal_png(16, 16, false));

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "gen_prog_1",
                        "type": "function",
                        "function": {
                            "name": "builtin__image_generate",
                            "arguments": "{\"prompt\":\"minimal compass icon\",\"aspect_ratio\":\"1:1\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 12 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Minimal compass icon" } }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 6 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "b64_json": png_b64 }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "conv-progress".into(),
            messages: vec![ChatMessage::user("สร้างไอคอนเข็มทิศมินิมอล")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(out.artifact_id.is_some());

    let progress = events.tool_progress.lock().unwrap();
    assert_eq!(progress.len(), 1);
    assert_eq!(progress[0].thread_id, "conv-progress");
    assert_eq!(progress[0].phase, "generating_image");
    assert_eq!(progress[0].tool_name, "image_generate");
    assert_eq!(progress[0].model, "openai/gpt-image-2.5-sunburst");
    assert_eq!(progress[0].count, 1);
}

#[tokio::test]
async fn image_edit_emits_generating_image_progress_only_when_executing() {
    let server = MockServer::start().await;
    let events = Arc::new(IndexEvents::default());
    let (_dir, rt) = setup_runtime_with_events(
        &server,
        Some("openai/gpt-image-2.5-sunburst"),
        false,
        events.clone(),
    );
    let mut cfg: NexusConfig =
        serde_json::from_str(&std::fs::read_to_string(rt.paths().config_file()).unwrap()).unwrap();
    cfg.chat
        .builtin_tool_policies
        .insert("image_edit".into(), ToolPermission::Allow);
    std::fs::write(
        rt.paths().config_file(),
        serde_json::to_string_pretty(&cfg).unwrap(),
    )
    .unwrap();

    let general_dir = rt.paths().artifacts_dir().join("general");
    std::fs::create_dir_all(&general_dir).unwrap();
    let img_path = general_dir.join("seed-exec.png");
    std::fs::write(&img_path, minimal_png(16, 16, false)).unwrap();
    {
        let db = rt.db.lock().unwrap();
        db.insert_artifact(NewArtifact {
            id: "art-exec-1".into(),
            run_id: "art-exec-1".into(),
            agent_id: "general-chat".into(),
            kind: "image".into(),
            parent_artifact_id: None,
            edited_from: None,
            variant_index: 0,
            file_path: img_path.display().to_string(),
            prompt_used: "Minimal compass icon".into(),
            provider: "openai".into(),
            model: "openai/gpt-image-2.5-sunburst".into(),
            reference_ids_json: "[]".into(),
            cost_usd: 0.04,
        })
        .unwrap();
        db.append_chat_message(&crate::storage::chat_repo::NewChatMessage {
            thread_id: "thread-exec-prog",
            role: "assistant",
            content: "",
            metadata: &json!({
                "artifactId": "art-exec-1",
                "sourcePrompt": "Minimal compass icon",
            }),
            agent_id: Some("general-chat"),
            model_id: Some("openai/gpt-image-2.5-sunburst"),
            title_hint: Some("compass"),
            project_id: None,
            now: now_unix(),
        })
        .unwrap();
    }

    let edited_b64 = base64::engine::general_purpose::STANDARD.encode(minimal_png(16, 16, false));
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "edit_exec_1",
                        "type": "function",
                        "function": {
                            "name": "builtin__image_edit",
                            "arguments": "{\"prompt\":\"make compass mint\",\"target_artifact_id\":\"art-exec-1\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 12 }
        })))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "content": "Recolor compass to mint" } }],
            "usage": { "prompt_tokens": 16, "completion_tokens": 6 }
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/images/edits"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "b64_json": edited_b64 }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "thread-exec-prog".into(),
            messages: vec![ChatMessage::user("เปลี่ยนสีเข็มทิศเป็นสีเขียวมิ้นต์")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(out.artifact_id.is_some());

    let progress = events.tool_progress.lock().unwrap();
    assert_eq!(progress.len(), 1);
    assert_eq!(progress[0].thread_id, "thread-exec-prog");
    assert_eq!(progress[0].phase, "generating_image");
    assert_eq!(progress[0].tool_name, "image_edit");
    assert_eq!(progress[0].model, "openai/gpt-image-2.5-sunburst");
}

#[tokio::test]
async fn general_chat_multi_image_ambiguity_blocks_router_and_direct_llm_tool_guesses() {
    let server = MockServer::start().await;
    let events = Arc::new(IndexEvents::default());
    let (_dir, rt) = setup_runtime_with_events(
        &server,
        Some("openai/gpt-image-2.5-sunburst"),
        false,
        events.clone(),
    );
    // Enable decision model so the router EditExistingVisualAsset path runs too.
    let mut cfg: NexusConfig =
        serde_json::from_str(&std::fs::read_to_string(rt.paths().config_file()).unwrap()).unwrap();
    cfg.models.triage = Some("openai/mock-decision".into());
    cfg.chat.auto_routing.enabled = true;
    cfg.memory.semantic_search_enabled = false;
    cfg.governance
        .action_matrix
        .insert("transferPrivateReferenceImages".into(), ToolPermission::Ask);
    std::fs::write(
        rt.paths().config_file(),
        serde_json::to_string_pretty(&cfg).unwrap(),
    )
    .unwrap();

    let general_dir = rt.paths().artifacts_dir().join("general");
    std::fs::create_dir_all(&general_dir).unwrap();
    let seed = |db: &crate::storage::sqlite::Database,
                id: &str,
                parent: Option<&str>,
                prompt_used: &str,
                thread_id: &str,
                source_prompt: &str| {
        let file = general_dir.join(format!("{id}.png"));
        std::fs::write(&file, minimal_png(16, 16, false)).unwrap();
        db.insert_artifact(NewArtifact {
            id: id.into(),
            run_id: id.into(),
            agent_id: "general-chat".into(),
            kind: if parent.is_some() { "variant" } else { "image" }.into(),
            parent_artifact_id: parent.map(str::to_owned),
            edited_from: parent.map(|p| format!("{p}.png")),
            variant_index: 0,
            file_path: file.display().to_string(),
            prompt_used: prompt_used.into(),
            provider: "openai".into(),
            model: "openai/gpt-image-2.5-sunburst".into(),
            reference_ids_json: "[]".into(),
            cost_usd: 0.04,
        })
        .unwrap();
        db.append_chat_message(&crate::storage::chat_repo::NewChatMessage {
            thread_id,
            role: "assistant",
            content: "",
            metadata: &json!({
                "artifactId": id,
                "parentArtifactId": parent,
                "sourcePrompt": source_prompt,
                "imageModel": "openai/gpt-image-2.5-sunburst",
            }),
            agent_id: Some("general-chat"),
            model_id: Some("openai/gpt-image-2.5-sunburst"),
            title_hint: Some(source_prompt),
            project_id: None,
            now: now_unix(),
        })
        .unwrap();
    };

    {
        let db = rt.db.lock().unwrap();
        seed(
            &db,
            "art-compass",
            None,
            "Minimal compass icon",
            "thread-single",
            "วาดไอคอนเข็มทิศมินิมอล",
        );
        seed(
            &db,
            "art-foreign",
            None,
            "Foreign icon",
            "thread-other",
            "วาดไอคอนต่างประเทศ",
        );
    }

    // 1. Thread with 1 image + edit prompt -> auto-selects without picker.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(
            json!({ "model": "mock-decision" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": json!({
                        "user_intent": "edit_existing_visual_asset",
                        "general_chat_score": 0.9,
                        "scores": [],
                        "selected_agent_id": null,
                        "use_recent_artifact": true,
                        "target_artifact_id": null
                    }).to_string()
                }
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let single = rt
        .chat(ChatInput {
            conversation_id: "thread-single".into(),
            messages: vec![ChatMessage::user("เปลี่ยนเข็มทิศในภาพนี้เป็นสีเขียวมิ้นต์")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(single.edit_source_choices.is_empty());
    assert_eq!(single.pending_approvals.len(), 1);
    assert_eq!(
        single
            .routing_decision
            .unwrap()
            .target_artifact_id
            .as_deref(),
        Some("art-compass")
    );
    server.reset().await;

    // Build the 2-subject thread: compass -> compass-mint (edit chain) + hourglass (new root).
    {
        let db = rt.db.lock().unwrap();
        seed(
            &db,
            "art-compass-2",
            None,
            "Minimal compass icon",
            "thread-two",
            "วาดไอคอนเข็มทิศมินิมอล",
        );
        seed(
            &db,
            "art-compass-mint",
            Some("art-compass-2"),
            "เปลี่ยนเข็มทิศในภาพนี้เป็นสีเขียวมิ้นต์",
            "thread-two",
            "เปลี่ยนเข็มทิศในภาพนี้เป็นสีเขียวมิ้นต์",
        );
        seed(
            &db,
            "art-hourglass",
            None,
            "Minimal hourglass icon",
            "thread-two",
            "วาดไอคอนนาฬิกาทรายมินิมอล",
        );
    }

    // 2a. Router path: ambiguous prompt + decision model guessing art-hourglass -> MUST return picker.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(
            json!({ "model": "mock-decision" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": json!({
                        "user_intent": "edit_existing_visual_asset",
                        "general_chat_score": 0.9,
                        "scores": [],
                        "selected_agent_id": null,
                        "use_recent_artifact": true,
                        "target_artifact_id": "art-hourglass"
                    }).to_string()
                }
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let router_picker = rt
        .chat(ChatInput {
            conversation_id: "thread-two".into(),
            messages: vec![ChatMessage::user("เปลี่ยนสีไอคอนเป็นสีทอง")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(router_picker.content, "เลือกรูปที่ต้องการแก้ไข");
    assert_eq!(
        router_picker.edit_source_choices,
        vec!["art-hourglass", "art-compass-mint"]
    );
    assert!(router_picker.pending_approvals.is_empty());
    server.reset().await;

    // 2b. Direct LLM tool call path: LLM guesses target_artifact_id=art-hourglass -> MUST return picker.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(
            json!({ "model": "mock-decision" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": json!({
                        "user_intent": "general_conversation",
                        "general_chat_score": 0.95,
                        "scores": [],
                        "selected_agent_id": null,
                        "use_recent_artifact": false,
                        "target_artifact_id": null
                    }).to_string()
                }
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(json!({ "model": "gpt-4o-mini" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": "llm_edit_guess",
                        "type": "function",
                        "function": {
                            "name": "builtin__image_edit",
                            "arguments": "{\"prompt\":\"make icon gold\",\"target_artifact_id\":\"art-hourglass\"}"
                        }
                    }]
                }
            }],
            "usage": { "prompt_tokens": 30, "completion_tokens": 12 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let direct_picker = rt
        .chat(ChatInput {
            conversation_id: "thread-two".into(),
            messages: vec![ChatMessage::user("เปลี่ยนสีไอคอนเป็นสีทอง")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(direct_picker.content, "เลือกรูปที่ต้องการแก้ไข");
    assert_eq!(
        direct_picker.edit_source_choices,
        vec!["art-hourglass", "art-compass-mint"]
    );
    assert!(direct_picker.pending_approvals.is_empty());
    assert!(events.tool_progress.lock().unwrap().is_empty());
    server.reset().await;

    // 3a. Explicit subject match ("เข็มทิศ") auto-selects compass-mint without picker.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(
            json!({ "model": "mock-decision" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": json!({
                        "user_intent": "edit_existing_visual_asset",
                        "general_chat_score": 0.9,
                        "scores": [],
                        "selected_agent_id": null,
                        "use_recent_artifact": true,
                        "target_artifact_id": null
                    }).to_string()
                }
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let by_subject = rt
        .chat(ChatInput {
            conversation_id: "thread-two".into(),
            messages: vec![ChatMessage::user("เปลี่ยนเข็มทิศเป็นสีทอง")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(by_subject.edit_source_choices.is_empty());
    assert_eq!(by_subject.pending_approvals.len(), 1);
    assert_eq!(
        by_subject
            .routing_decision
            .unwrap()
            .target_artifact_id
            .as_deref(),
        Some("art-compass-mint")
    );
    server.reset().await;

    // 3b. Explicit recency ("รูปล่าสุด") auto-selects hourglass without picker.
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(wiremock::matchers::body_partial_json(
            json!({ "model": "mock-decision" }),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {
                    "content": json!({
                        "user_intent": "edit_existing_visual_asset",
                        "general_chat_score": 0.9,
                        "scores": [],
                        "selected_agent_id": null,
                        "use_recent_artifact": true,
                        "target_artifact_id": null
                    }).to_string()
                }
            }],
            "usage": { "prompt_tokens": 12, "completion_tokens": 8 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    let by_recency = rt
        .chat(ChatInput {
            conversation_id: "thread-two".into(),
            messages: vec![ChatMessage::user("เปลี่ยนรูปล่าสุดเป็นสีทอง")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(by_recency.edit_source_choices.is_empty());
    assert_eq!(by_recency.pending_approvals.len(), 1);
    assert_eq!(
        by_recency
            .routing_decision
            .unwrap()
            .target_artifact_id
            .as_deref(),
        Some("art-hourglass")
    );
    server.reset().await;

    // 4. Explicit clicked sourceArtifactId bypasses picker straight to Cloud Image Transfer approval.
    let explicit = rt
        .chat(ChatInput {
            conversation_id: "thread-two".into(),
            source_artifact_id: Some("art-compass-mint".into()),
            messages: vec![ChatMessage::user("เปลี่ยนสีไอคอนเป็นสีทอง")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(explicit.edit_source_choices.is_empty());
    assert_eq!(explicit.pending_approvals.len(), 1);
    assert_eq!(
        explicit.pending_approvals[0].server_id,
        "cloud_image_transfer"
    );
    assert_eq!(
        explicit
            .routing_decision
            .unwrap()
            .target_artifact_id
            .as_deref(),
        Some("art-compass-mint")
    );
    assert!(server.received_requests().await.unwrap().is_empty());

    // 5. Forged and cross-thread IDs are rejected cleanly.
    for bad in ["art-forged", "art-foreign"] {
        let err = rt
            .chat(ChatInput {
                conversation_id: "thread-two".into(),
                source_artifact_id: Some(bad.into()),
                messages: vec![ChatMessage::user("เปลี่ยนสีไอคอนเป็นสีทอง")],
                auto_route: Some(false),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("unavailable"),
            "expected unavailable for {bad}, got {err}"
        );
    }
}

#[tokio::test]
async fn live_chat_plain_and_tool_synthesis_preserve_stream_order() {
    for with_tool in [false, true] {
        let server = MockServer::start().await;
        let events = Arc::new(IndexEvents::default());
        let (_dir, rt) = setup_runtime_with_events(&server, None, false, events.clone());
        let stream = |parts: Vec<Value>| {
            let body = parts
                .iter()
                .map(|d| format!("data: {}\n\n", json!({"choices":[{"delta":d}]})))
                .collect::<String>();
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body + "data: [DONE]\n\n")
        };
        if with_tool {
            Mock::given(method("POST")).and(path("/chat/completions")).respond_with(stream(vec![
                json!({"tool_calls":[{"index":0,"id":"call","function":{"name":"builtin__runtime_status","arguments":"{"}}]}),
                json!({"tool_calls":[{"index":0,"function":{"arguments":"}"}}]})
            ])).up_to_n_times(1).mount(&server).await;
        }
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(stream(vec![
                json!({"content":"Hello "}),
                json!({"content":"world!"}),
            ]))
            .mount(&server)
            .await;
        let out = rt
            .chat(ChatInput {
                conversation_id: "live".into(),
                auto_route: Some(false),
                messages: vec![ChatMessage::user("hello")],
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(out.content, "Hello world!");
        assert!(out.ttft_ms.is_some_and(|t| t <= out.total_ms.unwrap()));
        let mut expected = vec!["thinking:running", "thinking:done"];
        if with_tool {
            expected.extend(["tool_call:running", "tool_call:done"]);
        }
        expected.extend(["responding:running", "Hello ", "world!", "responding:done"]);
        assert_eq!(*events.chat_log.lock().unwrap(), expected);
        for req in server.received_requests().await.unwrap() {
            let body: Value = req.body_json().unwrap();
            assert_eq!(body["stream"], true);
            assert!(body["tools"].is_array());
        }
        let thread = rt.get_chat_thread("live".into()).unwrap().unwrap();
        assert_eq!(
            thread.messages.last().unwrap().metadata["steps"],
            json!(out.steps)
        );
    }
}

#[tokio::test]
async fn tool_streams_use_provider_framing_and_hide_arguments() {
    for (provider, model, endpoint, call, answer) in [
        (
            "gemini",
            "gemini-2.5-flash",
            "/models/gemini-2.5-flash:streamGenerateContent",
            vec![
                json!({"candidates":[{"content":{"parts":[{"functionCall":{"name":"builtin__time_now","args":{}},"thoughtSignature":"opaque"}]}}]}),
            ],
            vec![
                json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"hidden"},{"text":"Hello "}]}}]}),
                json!({"candidates":[{"content":{"parts":[{"text":"world!"}]}}]}),
            ],
        ),
        (
            "ollama",
            "mock-local",
            "/api/chat",
            vec![
                json!({"message":{"tool_calls":[{"function":{"name":"builtin__time_now","arguments":{}}}]},"done":true}),
            ],
            vec![
                json!({"message":{"content":"Hello "}}),
                json!({"message":{"content":"world!"},"done":true}),
            ],
        ),
        (
            "anthropic",
            "claude-test",
            "/messages",
            vec![
                json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"abc","name":"builtin__time_now","input":{}}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{}"}}),
            ],
            vec![
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello "}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"world!"}}),
            ],
        ),
    ] {
        let server = MockServer::start().await;
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let mut cfg = NexusConfig::default();
        cfg.providers.insert(
            provider.into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                enabled: Some(true),
                api_key: Some("fixture".into()),
                ..Default::default()
            },
        );
        cfg.models.primary = Some(format!("{provider}/{model}"));
        cfg.chat.enable_builtin_tools = true;
        std::fs::write(paths.config_file(), serde_json::to_string(&cfg).unwrap()).unwrap();
        let events = Arc::new(IndexEvents::default());
        let rt = NexusRuntime::at(paths, events.clone()).unwrap();
        for frames in [call, answer] {
            let body = frames
                .iter()
                .map(|v| {
                    if provider == "ollama" {
                        format!("{v}\n")
                    } else {
                        format!("data: {v}\n\n")
                    }
                })
                .collect::<String>();
            Mock::given(method("POST"))
                .and(path(endpoint))
                .respond_with(
                    ResponseTemplate::new(200)
                        .insert_header(
                            "content-type",
                            if provider == "ollama" {
                                "application/x-ndjson"
                            } else {
                                "text/event-stream"
                            },
                        )
                        .set_body_string(body),
                )
                .up_to_n_times(1)
                .expect(1)
                .mount(&server)
                .await;
        }
        let out = rt
            .chat(ChatInput {
                conversation_id: "ephemeral".into(),
                temporary: true,
                auto_route: Some(false),
                messages: vec![ChatMessage::user("hello")],
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(out.content, "Hello world!");
        assert!(out.ttft_ms.is_some());
        assert_eq!(
            *events.chat_log.lock().unwrap(),
            [
                "thinking:running",
                "thinking:done",
                "tool_call:running",
                "tool_call:done",
                "responding:running",
                "Hello ",
                "world!",
                "responding:done"
            ]
        );
        let db = rt.db.lock().unwrap();
        assert_eq!(db.chat_message_count().unwrap(), 0);
        assert_eq!(db.chat_thread_count().unwrap(), 0);
        assert!(db.recent_usage(1).unwrap().is_empty());
    }
}

#[tokio::test]
async fn fallback_synthesizes_after_tool_without_repeating_it() {
    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(server.uri()),
            api_key: Some("fixture".into()),
            ..Default::default()
        },
    );
    cfg.models.primary = Some("openai/gpt-4o-mini".into());
    cfg.models.fallback = Some("openai/gpt-4o".into());
    cfg.chat.enable_builtin_tools = true;
    std::fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let events = Arc::new(IndexEvents::default());
    let rt = NexusRuntime::at(paths, events.clone()).unwrap();
    let call = json!({"choices":[{"delta":{"tool_calls":[{
        "index":0,"id":"a","function":{"name":"builtin__time_now","arguments":"{}"}
    }]}}]});
    let reply = json!({"choices":[{"delta":{"content":"Fallback answer."}}]});
    let sse = |v: Value| {
        ResponseTemplate::new(200)
            .insert_header("content-type", "text/event-stream")
            .set_body_string(format!("data: {v}\n\ndata: [DONE]\n\n"))
    };
    for response in [sse(call), ResponseTemplate::new(503), sse(reply)] {
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
    }
    let out = rt
        .chat(ChatInput {
            conversation_id: "fallback".into(),
            auto_route: Some(false),
            messages: vec![ChatMessage::user("hello")],
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(out.fell_back);
    assert_eq!(out.content, "Fallback answer.");
    assert_eq!(out.tool_calls.len(), 1);
    let requests = server.received_requests().await.unwrap();
    let body: Value = requests.last().unwrap().body_json().unwrap();
    assert_eq!(body["model"], "gpt-4o");
    assert!(body.get("tools").is_none());
    assert!(body["messages"].to_string().contains("builtin__time_now"));
    assert!(
        out.steps
            .iter()
            .any(|step| json!(step)["label"] == "Switching to fallback model")
    );
}

fn compass_call(args: Value) -> ResponseTemplate {
    let tc = json!({"index":0,"id":"compass","function":{"name":"builtin__image_generate","arguments":args.to_string()}});
    let event = json!({"choices":[{"delta":{"tool_calls":[tc]}}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {event}\n\ndata: [DONE]\n\n"))
}

fn compass_prompt() -> ChatInput {
    ChatInput {
        conversation_id: "compass".into(),
        auto_route: Some(false),
        messages: vec![ChatMessage::user("สร้างรูปไอคอนเข็มทิศสไตล์มินิมอล 1 ภาพ")],
        ..Default::default()
    }
}

async fn compass_turns(server: &MockServer, turns: Vec<ResponseTemplate>) {
    for response in turns {
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(server)
            .await;
    }
}

fn compass_text(text: &str) -> ResponseTemplate {
    let event = json!({"choices":[{"delta":{"content":text}}]});
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(format!("data: {event}\n\ndata: [DONE]\n\n"))
}

#[tokio::test]
async fn missing_prompt_is_honest_in_stream_history_and_retry_budget() {
    for repeat in [false, true] {
        let server = MockServer::start().await;
        let events = Arc::new(IndexEvents::default());
        let (_dir, rt) = setup_runtime_with_events(
            &server,
            Some("openai/gpt-image-2.5-sunburst"),
            false,
            events.clone(),
        );
        let mut turns = vec![compass_call(json!({"prompt":"  "}))];
        if repeat {
            turns.push(compass_call(json!({})));
        }
        turns.push(compass_text("FAKE SUCCESS"));
        compass_turns(&server, turns).await;
        let out = rt.chat(compass_prompt()).await.unwrap();
        assert!(out.artifact_id.is_none());
        assert!(
            out.content
                .contains("No image was created. Invalid arguments: missing prompt")
        );
        assert!(!out.content.contains("FAKE"));
        assert!(
            !events
                .chat_log
                .lock()
                .unwrap()
                .iter()
                .any(|s| s.contains("FAKE"))
        );
        let history = rt.get_chat_thread("compass".into()).unwrap().unwrap();
        let saved = history.messages.last().unwrap();
        assert_eq!(saved.content, out.content);
        assert_eq!(saved.metadata["steps"], json!(out.steps));
        assert_eq!(saved.metadata["steps"][1]["status"], "error");
        assert_eq!(
            saved.metadata["steps"][1]["detail"],
            "Invalid arguments: missing prompt"
        );
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), if repeat { 3 } else { 2 });
        for (i, req) in requests.iter().enumerate().skip(1) {
            assert_eq!(req.url.path(), "/chat/completions");
            let body: Value = req.body_json().unwrap();
            let tool = body["messages"].as_array().unwrap().last().unwrap();
            let payload: Value = serde_json::from_str(tool["content"].as_str().unwrap()).unwrap();
            assert_eq!(payload["ok"], false);
            assert_eq!(payload["artifact_created"], false);
            assert_eq!(payload["retryable"], i == 1);
            assert_eq!(payload["error"], "Invalid arguments: missing prompt");
        }
    }
}

#[tokio::test]
async fn corrected_compass_args_generate_exactly_one_image() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);
    compass_turns(&server,vec![compass_call(json!({"prompt":"compass","aspect_ratio":"unknown"})),
        compass_call(json!({"image_prompt":"เข็มทิศ","aspectRatio":"square","count":"1","format":"image/png"})),
        compass_text("Minimal compass"),compass_text("Created")]).await;
    let png = base64::engine::general_purpose::STANDARD.encode(minimal_png(16, 16, false));
    Mock::given(method("POST"))
        .and(path("/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data":[{"b64_json":png}]})))
        .expect(1)
        .mount(&server)
        .await;
    let out = rt.chat(compass_prompt()).await.unwrap();
    assert!(out.artifact_id.is_some());
    assert_eq!(out.content, "Created");
    assert_eq!(out.tool_calls.len(), 2);
    assert_eq!(out.tool_calls[0].status, "error");
    assert_eq!(out.tool_calls[1].status, "ok");
}

#[tokio::test]
async fn paid_failure_is_redacted_and_never_retried() {
    let server = MockServer::start().await;
    let (_dir, rt) = setup_runtime(&server, Some("openai/gpt-image-2.5-sunburst"), false);
    compass_turns(
        &server,
        vec![
            compass_call(json!({"prompt":"compass"})),
            compass_text("Minimal compass"),
            compass_call(json!({"prompt":"retry"})),
        ],
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/images/generations"))
        .respond_with(
            ResponseTemplate::new(429).set_body_string("rate limited sk-testSecret012345"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let out = rt.chat(compass_prompt()).await.unwrap();
    assert!(out.content.contains("429"));
    assert!(!json!(out).to_string().contains("testSecret"));
    assert!(out.artifact_id.is_none());
    let steps = json!(out.steps);
    assert_eq!(steps[1]["status"], "error");
    assert!(steps[1]["detail"].as_str().unwrap().contains("429"));
    let requests = server.received_requests().await.unwrap();
    let last: Value = requests.last().unwrap().body_json().unwrap();
    let payload: Value = serde_json::from_str(
        last["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(payload["retryable"], false);
    assert_eq!(payload["artifact_created"], false);
    assert!(payload["error"].as_str().unwrap().contains("429"));
}
