use std::{fs, process::Command, sync::Arc};

use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::*;
use crate::{
    approvals::ApprovalStatus,
    config::{NexusConfig, NexusPaths, ProviderConfig},
    domain::project::SaveProjectInput,
    providers::router::ChatMessage,
    scheduler::{EventEmitter, RuntimeEvent},
    services::{
        NexusRuntime, chat_service::ChatInput, settings_service::UpdateBuiltinToolsSettingsInput,
    },
    tools::{builtin_fn_name, builtin_tool_specs},
};

struct Noop;
impl EventEmitter for Noop {
    fn emit(&self, _: RuntimeEvent<'_>) {}
    fn notify(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn fixture(server: Option<&MockServer>) -> (TempDir, NexusRuntime, PathBuf) {
    let dir = TempDir::new().unwrap();
    let paths = NexusPaths::from_root(dir.path().join("config"));
    fs::create_dir_all(paths.root()).unwrap();
    let mut cfg = NexusConfig::default();
    cfg.chat.auto_routing.enabled = false;
    if let Some(server) = server {
        cfg.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: Some("sk-test-phase2b-synthetic".into()),
                base_url: Some(server.uri()),
                ..Default::default()
            },
        );
        cfg.models.primary = Some("openai/gpt-4o-mini".into());
    }
    fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let runtime = NexusRuntime::at(paths, Arc::new(Noop)).unwrap();
    let root = dir.path().join("repo");
    fs::create_dir(&root).unwrap();
    (dir, runtime, root.canonicalize().unwrap())
}

fn enable(rt: &NexusRuntime) {
    assert!(
        rt.update_builtin_tools_settings(UpdateBuiltinToolsSettingsInput {
            enable_coding_tools: Some(true),
            ..Default::default()
        })
        .unwrap()
        .enable_coding_tools
    );
}

fn project(rt: &NexusRuntime, root: &Path, access: WorkspaceAccess) -> Project {
    rt.save_project(SaveProjectInput {
        id: None,
        name: "Coding fixture".into(),
        root_path: root.to_string_lossy().into_owned(),
        default_access: Some(access),
        permission_mode: None,
        description: None,
        brain_doc: None,
        linked_agents: None,
        create_brain_doc: None,
    })
    .unwrap()
}

fn enqueue(rt: &NexusRuntime, name: &str, args: Value) -> Result<ApprovalRecord, NexusError> {
    let config = crate::config::Config::load(rt.paths().clone()).unwrap();
    queue(
        &rt.db.lock().unwrap(),
        &config.config.chat,
        name,
        args,
        "test-run",
        0,
        false,
    )
}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn init_git(root: &Path) {
    git(root, &["init", "-q"]);
    fs::write(root.join("main.txt"), "first\nlast\n").unwrap();
    git(root, &["add", "main.txt"]);
    git(
        root,
        &[
            "-c",
            "user.name=NEXUS Test",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-qm",
            "initial",
        ],
    );
}

#[tokio::test]
async fn general_chat_schema_prefix_and_temporary_gate() {
    let server = MockServer::start().await;
    let (_dir, rt, root) = fixture(Some(&server));
    let project = project(&rt, &root, WorkspaceAccess::Direct);
    assert!(!rt.get_builtin_tools_settings().unwrap().enable_coding_tools);
    let args = [
        (
            PROJECT_WRITE,
            json!({"project_id": project.id, "path": "blocked.txt", "mode": "create", "content": "test"}),
        ),
        (
            SHELL_RUN,
            json!({"project_id": project.id, "program": "wc", "args": ["blocked.txt"]}),
        ),
    ];
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "ok"}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        })))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("POST")).and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "tool_calls": args.iter().enumerate().map(|(i,(name,args))| json!({
                "id": format!("call-{i}"), "type": "function",
                "function": {"name": builtin_fn_name(name), "arguments": args.to_string()}
            })).collect::<Vec<_>>()}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        })))
        .up_to_n_times(1).mount(&server).await;
    Mock::given(method("POST")).and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "Temporary Chat blocked both actions."}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        }))).mount(&server).await;

    let input = |temporary| ChatInput {
        conversation_id: "phase2b-tools".into(),
        messages: vec![ChatMessage::user("Check local tools.")],
        auto_route: Some(false),
        temporary,
        ..Default::default()
    };
    rt.chat(input(false)).await.unwrap();
    enable(&rt);
    rt.chat(input(false)).await.unwrap();
    let temp = rt.chat(input(true)).await.unwrap();
    assert!(temp.pending_approvals.is_empty());
    assert_eq!(rt.get_pending_approval_count().unwrap(), 0);
    assert_eq!(rt.get_pending_autonomous_count().unwrap(), 0);
    assert!(!root.join("blocked.txt").exists());
    let requests = server.received_requests().await.unwrap();
    let bodies: Vec<Value> = requests
        .iter()
        .filter(|req| req.url.path() == "/chat/completions")
        .map(|req| serde_json::from_slice(&req.body).unwrap())
        .collect();
    let names = |body: &Value| {
        body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let base: Vec<_> = builtin_tool_specs()
        .iter()
        .map(|spec| builtin_fn_name(spec.name))
        .collect();
    assert_eq!(names(&bodies[0]), base);
    assert_eq!(
        names(&bodies[1]),
        [
            base,
            vec![builtin_fn_name(PROJECT_WRITE), builtin_fn_name(SHELL_RUN)]
        ]
        .concat()
    );
    assert!(
        !names(&bodies[2])
            .iter()
            .any(|name| SPECS.iter().any(|spec| *name == builtin_fn_name(spec.name)))
    );
    assert_eq!(
        bodies[3]["messages"]
            .to_string()
            .matches("Exit Temporary Chat")
            .count(),
        2
    );
}

#[tokio::test]
async fn write_validates_preimage_and_preserves_raw_approved_content() {
    let (_dir, rt, root) = fixture(None);
    enable(&rt);
    let readonly = project(&rt, &root, WorkspaceAccess::ReadOnly);
    let write = |pid: &str, path: &str| json!({"project_id":pid,"path":path,"mode":"create","content":"hello"});
    assert!(
        enqueue(&rt, PROJECT_WRITE, write(&readonly.id, "main.txt"))
            .unwrap_err()
            .to_string()
            .contains("Isolated Worktree")
    );
    let project = project(&rt, &root, WorkspaceAccess::Direct);
    for blocked in [
        ".env",
        ".env.dev",
        "Auth.JSON",
        "keys/test.PEM",
        "../escape",
        ".GiT/hooks/a",
        "/absolute",
        "credentials.json",
        ".npmrc",
    ] {
        assert!(
            enqueue(&rt, PROJECT_WRITE, write(&project.id, blocked)).is_err(),
            "{blocked}"
        );
    }
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        fs::write(root.join(".env"), "secret").unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("escape")).unwrap();
        std::os::unix::fs::symlink(root.join(".env"), root.join("alias")).unwrap();
        assert!(enqueue(&rt, PROJECT_WRITE, write(&project.id, "escape/file")).is_err());
        assert!(enqueue(&rt, PROJECT_WRITE, write(&project.id, "alias")).is_err());
    }
    fs::write(root.join("main.txt"), "aaa\noriginal\n").unwrap();
    let replace = |old: &str| json!({"project_id":project.id,"path":"main.txt","mode":"replace_exact","old_text":old,"new_text":"sk-fixture-do-not-alter"});
    for old in ["", "missing", "aa", "a"] {
        assert!(enqueue(&rt, PROJECT_WRITE, replace(old)).is_err());
    }
    let queued = enqueue(&rt, PROJECT_WRITE, replace("original")).unwrap();
    assert!(queued.payload_json.contains("[REDACTED]"));
    assert!(!queued.payload_json.contains("sk-fixture"));
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "aaa\noriginal\n"
    );
    assert!(
        rt.resolve_approval(queued.id, "approve_scoped".into())
            .await
            .is_err()
    );
    fs::write(root.join("main.txt"), "edited externally").unwrap();
    let conflict = rt
        .resolve_approval(queued.id, "approve_once".into())
        .await
        .unwrap();
    assert!(!conflict.executed);
    assert_eq!(conflict.approval.status, ApprovalStatus::Failed);
    assert!(conflict.execution_outcome.contains("File conflict"));
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "edited externally"
    );

    let queued = enqueue(&rt, PROJECT_WRITE, replace("edited externally")).unwrap();
    let approved = rt
        .resolve_approval(queued.id, "approve_once".into())
        .await
        .unwrap();
    assert!(approved.executed);
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "sk-fixture-do-not-alter"
    );
    assert!(
        rt.resolve_approval(queued.id, "approve_once".into())
            .await
            .is_err()
    );

    let queued = enqueue(&rt, PROJECT_WRITE, write(&project.id, "deny.txt")).unwrap();
    let mut policies =
        std::collections::BTreeMap::from([(PROJECT_WRITE.into(), ToolPermission::Allow)]);
    assert!(
        rt.update_builtin_tools_settings(UpdateBuiltinToolsSettingsInput {
            policies: policies.clone(),
            ..Default::default()
        })
        .is_err()
    );
    policies.insert(PROJECT_WRITE.into(), ToolPermission::Deny);
    rt.update_builtin_tools_settings(UpdateBuiltinToolsSettingsInput {
        policies,
        ..Default::default()
    })
    .unwrap();
    assert!(
        !rt.resolve_approval(queued.id, "approve_once".into())
            .await
            .unwrap()
            .executed
    );
    assert!(!root.join("deny.txt").exists());
}

#[tokio::test]
async fn isolated_write_leaves_primary_checkout_for_review() {
    let (_dir, rt, root) = fixture(None);
    init_git(&root);
    enable(&rt);
    let project = project(&rt, &root, WorkspaceAccess::Worktree);
    let queued = enqueue(&rt, PROJECT_WRITE, json!({
        "project_id":project.id,"path":"main.txt","mode":"replace_exact","old_text":"first","new_text":"isolated",
    })).unwrap();
    assert!(rt.list_worktrees().unwrap().is_empty());
    let result = rt
        .resolve_approval(queued.id, "approve_once".into())
        .await
        .unwrap();
    assert!(result.executed, "{}", result.execution_outcome);
    let record = rt.list_worktrees().unwrap().pop().unwrap();
    assert!(record.branch_name.starts_with("nexus/run-"));
    assert_eq!(record.status, "awaiting_approval");
    assert_eq!(
        fs::read_to_string(Path::new(&record.worktree_path).join("main.txt")).unwrap(),
        "isolated\nlast\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "first\nlast\n"
    );
    fs::write(root.join("main.txt"), "external change\n").unwrap();
    let conflict = rt
        .resolve_approval_with_strategy(
            record.approval_id.unwrap(),
            "approve_once".into(),
            Some(crate::orchestrator::worktree::Strategy::ApplyPatch),
        )
        .await
        .unwrap_err();
    assert!(conflict.to_string().contains("File conflict"));
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "external change\n"
    );
    fs::write(root.join("main.txt"), "first\nlast\n").unwrap();
    let reviewed = rt
        .resolve_approval_with_strategy(
            record.approval_id.unwrap(),
            "approve_once".into(),
            Some(crate::orchestrator::worktree::Strategy::ApplyPatch),
        )
        .await
        .unwrap();
    assert!(reviewed.executed);
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "isolated\nlast\n"
    );
}

#[tokio::test]
async fn shell_denies_unsafe_commands_and_executes_approved_command_only() {
    let (_dir, rt, root) = fixture(None);
    init_git(&root);
    enable(&rt);
    let project = project(&rt, &root, WorkspaceAccess::ReadOnly);
    let shell = |program: &str, args: &[&str]| json!({"project_id":project.id,"program":program,"args":args});
    for program in ["/bin/sh", "rm", "sudo", "curl", "npm", "python3"] {
        assert!(enqueue(&rt, SHELL_RUN, shell(program, &[])).is_err());
    }
    for args in [
        &["push"][..],
        &["reset", "--hard"],
        &["ls-files", "--", ".env"],
        &["ls-files", "--", "../other"],
    ] {
        assert!(enqueue(&rt, SHELL_RUN, shell("git", args)).is_err());
    }
    let queued = enqueue(
        &rt,
        SHELL_RUN,
        shell("git", &["rev-parse", "--show-toplevel"]),
    )
    .unwrap();
    assert_eq!(queued.status, ApprovalStatus::Pending);
    assert_eq!(rt.get_approval_deliveries(&[queued.id]).unwrap().len(), 0);
    let result = rt
        .resolve_approval(queued.id, "approve_once".into())
        .await
        .unwrap();
    assert!(result.executed, "{}", result.execution_outcome);
    let output = result.tool_result.unwrap().structured.unwrap();
    assert_eq!(output["exitCode"], 0);
    assert!(
        output["stdout"]
            .as_str()
            .unwrap()
            .starts_with("<untrusted_data>\n")
    );
    let stdout = output["stdout"].as_str().unwrap();
    let reported_root = stdout.lines().nth(1).unwrap();
    assert_eq!(Path::new(reported_root).canonicalize().unwrap(), root);

    #[cfg(unix)]
    {
        let queued = enqueue(&rt, SHELL_RUN, shell("wc", &["-l", "main.txt"])).unwrap();
        let result = rt
            .resolve_approval(queued.id, "approve_once".into())
            .await
            .unwrap();
        let out = result.tool_result.unwrap().structured.unwrap();
        assert_eq!(out["exitCode"], 0);
        assert!(out["stdout"].as_str().unwrap().contains("2 main.txt"));
    }
}

#[tokio::test]
async fn command_approval_output_is_fenced_in_the_next_general_chat_turn() {
    let server = MockServer::start().await;
    let (_dir, rt, root) = fixture(Some(&server));
    init_git(&root);
    enable(&rt);
    let project = project(&rt, &root, WorkspaceAccess::ReadOnly);
    Mock::given(method("POST")).and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "tool_calls": [{
                "id": "command-1", "type": "function",
                "function": { "name": "builtin__shell_run", "arguments": json!({
                    "project_id": project.id, "program": "git", "args": ["rev-parse", "--is-inside-work-tree"]
                }).to_string() }
            }]}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        }))).up_to_n_times(1).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "ok"}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 4}
        })))
        .mount(&server)
        .await;
    let input = |prompt: &str| ChatInput {
        conversation_id: "coding-output-thread".into(),
        messages: vec![ChatMessage::user(prompt)],
        auto_route: Some(false),
        ..Default::default()
    };
    let pending = rt.chat(input("Inspect the repository.")).await.unwrap();
    let approval = &pending.pending_approvals[0];
    let receipt = rt
        .resolve_approval(approval.id, "approve_once".into())
        .await
        .unwrap();
    assert!(receipt.executed, "{}", receipt.execution_outcome);
    rt.chat(input("What was the result?")).await.unwrap();
    let requests = server.received_requests().await.unwrap();
    let followup = requests
        .iter()
        .rfind(|req| req.url.path() == "/chat/completions")
        .unwrap();
    let body: Value = serde_json::from_slice(&followup.body).unwrap();
    assert!(body["messages"].as_array().unwrap().iter().any(|message| {
        message["content"].as_str().is_some_and(|content| {
            content.starts_with("<untrusted_data>\n")
                && content.contains("stdout")
                && content.contains("true")
        })
    }));
}

#[tokio::test]
async fn emergency_stop_revokes_pending_create_and_command() {
    let (_dir, rt, root) = fixture(None);
    init_git(&root);
    enable(&rt);
    let project = project(&rt, &root, WorkspaceAccess::Direct);
    let write = enqueue(
        &rt,
        PROJECT_WRITE,
        json!({
            "project_id": project.id, "path": "new.txt", "mode": "create", "content": "pending"
        }),
    )
    .unwrap();
    let command = enqueue(
        &rt,
        SHELL_RUN,
        json!({
            "project_id": project.id, "program": "git", "args": ["rev-parse", "HEAD"]
        }),
    )
    .unwrap();
    rt.emergency_stop_all().unwrap();
    for id in [write.id, command.id] {
        let result = rt
            .resolve_approval(id, "approve_once".into())
            .await
            .unwrap();
        assert!(!result.executed);
        assert_eq!(result.approval.status, ApprovalStatus::EmergencyStopped);
    }
    assert!(!root.join("new.txt").exists());
}

#[tokio::test]
async fn repository_filters_still_block_governed_writes() {
    let (_dir, _rt, root) = fixture(None);
    init_git(&root);
    assert!(
        std::process::Command::new("git")
            .current_dir(&root)
            .args(["config", "--local", "filter.fixture.clean", "cat"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        crate::orchestrator::worktree::WorktreeManager::check_coding_filters(&root)
            .await
            .is_err()
    );
}
