#[cfg(unix)]
mod dispatch_tests {
    use crate::{
        NexusRuntime,
        agents::AgentRegistry,
        config::NexusPaths,
        domain::{agent::*, project::*, task::*},
        scheduler::{EventEmitter, RuntimeEvent},
    };
    use std::{fs, os::unix::fs::PermissionsExt, process::Command, sync::Arc};
    struct Events;
    impl EventEmitter for Events {
        fn emit(&self, _: RuntimeEvent<'_>) {}
        fn notify(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    #[tokio::test]
    async fn writer_runs_only_in_worktree_and_stop_preserves_orphan() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("cfg"));
        let rt = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        for args in [
            vec!["init", "-b", "main"],
            vec![
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "--allow-empty",
                "-m",
                "base",
            ],
        ] {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(&repo)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
        rt.save_project(SaveProjectInput {
            id: Some("demo".into()),
            name: "Demo".into(),
            root_path: repo.display().to_string(),
            default_access: Some(WorkspaceAccess::Worktree),
            permission_mode: None,
            description: None,
            brain_doc: None,
            linked_agents: None,
            create_brain_doc: Some(false),
        })
        .unwrap();
        let exe = dir.path().join("writer");
        fs::write(&exe,"#!/bin/sh\nset -eu\ntest \"$NEXUS_WORKSPACE_ACCESS\" = worktree\ntest -f .git\necho reviewed > result\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
        AgentRegistry::save_agent(
            &paths.agents_dir(),
            &Agent {
                name: "writer".into(),
                meta: AgentFrontmatter {
                    name: Some("writer".into()),
                    description: "Writer".into(),
                    archetype: Some(AgentArchetype::External),
                    enabled: Some(true),
                    adapter: Some(ExternalAdapterKind::Codex),
                    project_id: Some("demo".into()),
                    workspace_access: Some(WorkspaceAccess::Worktree),
                    executable_path: Some(exe.display().to_string()),
                    ..Default::default()
                },
                system_prompt: "Edit files.".into(),
                source: paths.agents_dir().join("writer.md"),
            },
        )
        .unwrap();
        let input = || PlanAndDispatchInput {
            goal_prompt: "/fix demo".into(),
            project_id: Some("demo".into()),
            priority: None,
            synthetic: Some(false),
        };
        let res = rt.plan_and_dispatch_goal(input()).await.unwrap();
        assert_eq!(res.task.status, TaskStatus::Blocked);
        assert!(!repo.join("result").exists());
        let a = res.pending_approval.unwrap();
        assert!(a.payload_json.contains("reviewed"));
        rt.resolve_approval(a.id, "deny".into()).await.unwrap();
        fs::write(
            &exe,
            "#!/bin/sh\necho interrupted > result\nexec sleep 30\n",
        )
        .unwrap();
        let stop = async {
            for _ in 0..200 {
                if rt.stop_controller.active_pid_count() > 0
                    && rt
                        .list_worktrees()
                        .unwrap()
                        .iter()
                        .any(|r| r.manager.path.join("result").exists())
                {
                    rt.emergency_stop_all().unwrap();
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            panic!("agent never started")
        };
        let (res, _) = tokio::join!(rt.plan_and_dispatch_goal(input()), stop);
        assert_eq!(res.unwrap().task.status, TaskStatus::Cancelled);
        drop(rt);
        let rt = NexusRuntime::at(paths, Arc::new(Events)).unwrap();
        let orphan = rt.list_worktrees().unwrap().remove(0);
        assert_eq!(orphan.status, "orphaned");
        assert!(
            rt.get_worktree_diff(&orphan.run_id)
                .await
                .unwrap()
                .preview
                .contains("interrupted")
        );
        rt.cleanup_worktree(&orphan.run_id).await.unwrap();
        assert!(!repo.join("result").exists());
    }
}
