use std::{fs, path::Path, process::Command, sync::Arc};

use serde_json::json;
use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::{
    approvals::ApprovalStatus,
    config::{NexusConfig, NexusPaths, ProviderConfig},
    domain::{
        approval::ApprovalOrigin,
        project::{Project, ProjectPermissionMode, SaveProjectInput, WorkspaceAccess},
    },
    providers::router::ChatMessage,
    scheduler::{EventEmitter, RuntimeEvent},
    services::{NexusRuntime, chat_service::ChatInput},
    tools::{
        BuiltinToolContext, builtin_fn_name,
        coding::{self, PROJECT_WRITE, SHELL_RUN},
        execute_builtin_tool,
    },
};

struct Noop;
impl EventEmitter for Noop {
    fn emit(&self, _: RuntimeEvent<'_>) {}
    fn notify(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn init_git_repo(root: &Path) {
    fs::write(root.join("README.md"), "# Hello\nline two\n").unwrap();
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init", "-q"]);
    run(&["add", "README.md"]);
    run(&[
        "-c",
        "user.name=NEXUS Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "init",
    ]);
}

fn setup(server: Option<&MockServer>) -> (TempDir, NexusRuntime, Project, Project) {
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path().join("config"));
    fs::create_dir_all(paths.root()).unwrap();
    fs::write(
        paths.auth_file(),
        r#"{"openai":{"apiKey":"sk-secret-auth-file"}}"#,
    )
    .unwrap();

    let mut cfg = NexusConfig::default();
    cfg.chat.auto_routing.enabled = false;
    cfg.chat.enable_coding_tools = false; // Explicitly disabled globally.
    if let Some(server) = server {
        cfg.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: Some("sk-test-project-scoping".into()),
                base_url: Some(server.uri()),
                ..Default::default()
            },
        );
        cfg.models.primary = Some("openai/gpt-4o-mini".into());
    }
    fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let rt = NexusRuntime::at(paths, Arc::new(Noop)).unwrap();

    let dir_a = dir.path().join("proj-a");
    let dir_b = dir.path().join("proj-b");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();
    init_git_repo(&dir_a);
    fs::write(dir_b.join("secret_b.txt"), "other project content").unwrap();

    let proj_a = rt
        .save_project(SaveProjectInput {
            id: Some("alpha".into()),
            name: "Alpha".into(),
            root_path: dir_a.display().to_string(),
            default_access: Some(WorkspaceAccess::ReadOnly),
            permission_mode: Some(ProjectPermissionMode::Ask),
            description: None,
            brain_doc: None,
            linked_agents: None,
            create_brain_doc: Some(false),
        })
        .unwrap();
    let proj_b = rt
        .save_project(SaveProjectInput {
            id: Some("beta".into()),
            name: "Beta".into(),
            root_path: dir_b.display().to_string(),
            default_access: Some(WorkspaceAccess::Direct),
            permission_mode: Some(ProjectPermissionMode::Ask),
            description: None,
            brain_doc: None,
            linked_agents: None,
            create_brain_doc: Some(false),
        })
        .unwrap();

    (dir, rt, proj_a, proj_b)
}

#[tokio::test]
async fn project_scoped_read_search_git_default_and_reject_other_project() {
    let (_dir, rt, proj_a, proj_b) = setup(None);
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
        thread_id: Some("t-alpha"),
        user_prompt: None,
        explicit_source_artifact_id: None,
        recent_artifacts: &[],
        run_id: Some("run-1"),
        stop_generation: 0,
        scoped_project: Some(proj_a.clone()),
        stop_controller: Some(rt.stop_controller()),
    };

    // Omitting project_id defaults to Alpha.
    let read_out = execute_builtin_tool(&ctx, "project_read_file", &json!({ "path": "README.md" }))
        .await
        .unwrap();
    assert_eq!(read_out.payload["projectId"], "alpha");
    assert!(
        read_out.payload["content"]
            .as_str()
            .unwrap()
            .contains("# Hello")
    );

    let search_out =
        execute_builtin_tool(&ctx, "project_search_files", &json!({ "query": "Hello" }))
            .await
            .unwrap();
    assert_eq!(search_out.payload["projectId"], "alpha");
    assert!(search_out.payload["matchCount"].as_u64().unwrap() >= 1);

    let git_out = execute_builtin_tool(&ctx, "git_status_diff", &json!({ "mode": "status" }))
        .await
        .unwrap();
    assert_eq!(git_out.payload["projectId"], "alpha");

    // Targeting Beta is strictly rejected.
    for (tool, args) in [
        (
            "project_read_file",
            json!({ "project_id": proj_b.id, "path": "secret_b.txt" }),
        ),
        (
            "project_search_files",
            json!({ "project_id": proj_b.id, "query": "other" }),
        ),
        (
            "git_status_diff",
            json!({ "project_id": proj_b.id, "mode": "status" }),
        ),
    ] {
        let err = execute_builtin_tool(&ctx, tool, &args).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "This chat is scoped to project 'Alpha' only"
        );
    }

    // Coding tools also reject Beta.
    let write_err = coding::execute_write_direct(
        &rt.db.lock().unwrap(),
        json!({ "project_id": proj_b.id, "path": "x.txt", "mode": "create", "content": "no" }),
        &proj_a,
        &rt.paths().auth_file(),
        "run-1",
        "general-chat",
    )
    .unwrap_err();
    assert_eq!(
        write_err.to_string(),
        "This chat is scoped to project 'Alpha' only"
    );
}

#[tokio::test]
async fn project_scoped_chat_ask_queues_inline_approval_even_when_global_coding_disabled() {
    let server = MockServer::start().await;
    let (_dir, rt, proj_a, proj_b) = setup(Some(&server));
    assert!(!rt.get_builtin_tools_settings().unwrap().enable_coding_tools);

    let tool_calls = json!([
        {
            "id": "call-w",
            "type": "function",
            "function": {
                "name": builtin_fn_name(PROJECT_WRITE),
                "arguments": json!({ "path": "hello.txt", "mode": "create", "content": "created via ask" }).to_string()
            }
        },
        {
            "id": "call-s",
            "type": "function",
            "function": {
                "name": builtin_fn_name(SHELL_RUN),
                "arguments": json!({ "program": "wc", "args": ["-l", "README.md"] }).to_string()
            }
        },
        {
            "id": "call-cross",
            "type": "function",
            "function": {
                "name": builtin_fn_name(PROJECT_WRITE),
                "arguments": json!({ "project_id": proj_b.id, "path": "bad.txt", "mode": "create", "content": "nope" }).to_string()
            }
        }
    ]);
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "role": "assistant", "tool_calls": tool_calls } }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 8 }
        })))
        .mount(&server)
        .await;

    let out = rt
        .chat(ChatInput {
            conversation_id: "thread-ask-alpha".into(),
            project_id: Some(proj_a.id.clone()),
            messages: vec![ChatMessage::user("Create hello.txt and check README lines")],
            auto_route: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(out.pending_approvals.len(), 2);
    assert!(
        out.pending_approvals
            .iter()
            .all(|a| a.origin == ApprovalOrigin::ChatInline)
    );
    assert!(!Path::new(&proj_a.root_path).join("hello.txt").exists());
    assert!(!Path::new(&proj_b.root_path).join("bad.txt").exists());

    // Thread is stored strictly under Alpha.
    let alpha_threads = rt
        .list_chat_threads(None, None, Some(proj_a.id.clone()))
        .unwrap();
    assert_eq!(alpha_threads.len(), 1);
    assert!(rt.list_chat_threads(None, None, None).unwrap().is_empty());

    // Cross-project write attempt was denied in trace.
    assert!(out.tool_calls.iter().any(|t| {
        t.tool_name == PROJECT_WRITE
            && t.status == "denied"
            && t.summary
                .contains("This chat is scoped to project 'Alpha' only")
    }));

    // Approving the write executes cleanly even though global chat.enable_coding_tools is false.
    let write_approval = out
        .pending_approvals
        .iter()
        .find(|a| a.tool_name == PROJECT_WRITE)
        .unwrap();
    let res = rt
        .resolve_approval(write_approval.id, "approve_once".into())
        .await
        .unwrap();
    assert!(res.executed, "{}", res.execution_outcome);
    assert_eq!(res.approval.status, ApprovalStatus::ApprovedOnce);
    assert_eq!(
        fs::read_to_string(Path::new(&proj_a.root_path).join("hello.txt")).unwrap(),
        "created via ask"
    );
}

#[tokio::test]
async fn project_scoped_auto_workspace_executes_safe_ops_and_blocks_secrets_and_dangerous_commands()
{
    let (_dir, rt, proj_a, _) = setup(None);
    let auto_proj = rt
        .update_project_permission(proj_a.id.clone(), ProjectPermissionMode::AutoWorkspace)
        .unwrap();
    assert_eq!(
        auto_proj.permission_mode,
        ProjectPermissionMode::AutoWorkspace
    );

    // Safe write succeeds directly and logs audit_log.
    let (_, write_out) = coding::execute_write_direct(
        &rt.db.lock().unwrap(),
        json!({ "path": "notes.txt", "mode": "create", "content": "auto write ok" }),
        &auto_proj,
        &rt.paths().auth_file(),
        "run-auto",
        "general-chat",
    )
    .unwrap();
    assert_eq!(write_out["applied"], true);
    assert_eq!(
        fs::read_to_string(Path::new(&auto_proj.root_path).join("notes.txt")).unwrap(),
        "auto write ok"
    );

    // Blocked secret files and traversal.
    for blocked in [".env", "auth.json", "../outside.txt"] {
        assert!(
            coding::execute_write_direct(
                &rt.db.lock().unwrap(),
                json!({ "path": blocked, "mode": "create", "content": "bad" }),
                &auto_proj,
                &rt.paths().auth_file(),
                "run-auto",
                "general-chat",
            )
            .is_err(),
            "expected {blocked} to be rejected"
        );
    }

    // Allowlisted command runs without pausing.
    let (_, cmd_out) = coding::execute_command_direct(
        &rt.db,
        json!({ "program": "wc", "args": ["-l", "README.md"] }),
        &auto_proj,
        &rt.paths().auth_file(),
        "run-auto",
        "general-chat",
        false,
        rt.stop_controller(),
        0,
    )
    .await
    .unwrap();
    assert_eq!(cmd_out["exitCode"], 0);

    // Dangerous / non-allowlisted commands are blocked.
    for (program, args) in [
        ("rm", json!(["notes.txt"])),
        ("sudo", json!(["ls"])),
        ("curl", json!(["https://example.com"])),
        ("git", json!(["push", "origin", "main"])),
    ] {
        assert!(
            coding::execute_command_direct(
                &rt.db,
                json!({ "program": program, "args": args }),
                &auto_proj,
                &rt.paths().auth_file(),
                "run-auto",
                "general-chat",
                false,
                rt.stop_controller(),
                0,
            )
            .await
            .is_err(),
            "expected {program} to be blocked in auto_workspace"
        );
    }

    // Audit log recorded the executed actions.
    let audit_count: i64 = rt
        .db
        .lock()
        .unwrap()
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE project_id = 'alpha' AND outcome = 'auto_workspace'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(audit_count >= 2);
}

#[cfg(unix)]
#[tokio::test]
async fn project_scoped_full_access_strips_env_blocks_auth_json_redacts_and_enforces_local_only() {
    let (_dir, rt, proj_a, _) = setup(None);
    let full_proj = rt
        .update_project_permission(proj_a.id.clone(), ProjectPermissionMode::FullAccess)
        .unwrap();
    assert_eq!(full_proj.permission_mode, ProjectPermissionMode::FullAccess);

    let auth_path = rt.paths().auth_file();

    // auth.json references are strictly blocked even in full_access.
    for args in [
        json!({ "program": "cat", "args": [auth_path.display().to_string()] }),
        json!({ "program": "cat", "args": ["auth.json"] }),
        json!({ "program": "cat", "args": ["../proj-b/secret_b.txt"] }),
    ] {
        assert!(
            coding::execute_command_direct(
                &rt.db,
                args,
                &full_proj,
                &auth_path,
                "run-full",
                "general-chat",
                false,
                rt.stop_controller(),
                0,
            )
            .await
            .is_err()
        );
    }

    // localOnlyRequests blocks network commands and git push/fetch/clone.
    for (program, args) in [
        ("curl", json!(["https://example.com"])),
        ("git", json!(["push", "origin", "main"])),
        ("git", json!(["fetch"])),
    ] {
        let err = coding::execute_command_direct(
            &rt.db,
            json!({ "program": program, "args": args }),
            &full_proj,
            &auth_path,
            "run-full",
            "general-chat",
            true,
            rt.stop_controller(),
            0,
        )
        .await
        .unwrap_err();
        assert!(
            matches!(err, crate::NexusError::LocalOnlyPolicyBlocked(_)),
            "expected LocalOnlyPolicyBlocked for {program}, got {err}"
        );
    }

    // Secret environment variables are stripped and secret-looking stdout is redacted.
    // Mutating process env in a test is avoided by checking parent vars aren't leaked and
    // verifying `sh -c` prints empty values for credential names plus redacts literal secrets.
    let (_, out) = coding::execute_command_direct(
        &rt.db,
        json!({
            "program": "sh",
            "args": [
                "-c",
                "echo key=$OPENAI_API_KEY:$GEMINI_API_KEY:$ANTHROPIC_API_KEY:$TEST_TOKEN:$TEST_SECRET; echo sk-live-secretvalue12345678"
            ]
        }),
        &full_proj,
        &auth_path,
        "run-full",
        "general-chat",
        true,
        rt.stop_controller(),
        0,
    )
    .await
    .unwrap();
    let stdout = out["stdout"].as_str().unwrap();
    assert_eq!(out["exitCode"], 0);
    assert!(stdout.contains("key=::::"), "unexpected stdout: {stdout}");
    assert!(!stdout.contains("sk-live-secretvalue"));
    assert!(stdout.contains("[REDACTED]"));

    let audit_count: i64 = rt
        .db
        .lock()
        .unwrap()
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE project_id = 'alpha' AND outcome = 'full_access'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(audit_count >= 1);

    let _: serde_json::Value = out;
}
