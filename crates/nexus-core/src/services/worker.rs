use super::NexusRuntime;
use crate::{
    NexusError,
    bridge::RemoteRunRequest,
    config::{Config, SandboxConfig},
    domain::{
        agent::{ExecutionRuntime, ExternalAdapterKind},
        project::WorkspaceAccess,
    },
    orchestrator::sandbox::SandboxRunSpec,
};
use std::path::PathBuf;

impl NexusRuntime {
    pub(crate) async fn finish_worker_tree(
        &self,
        run: &str,
        agent: &str,
        failed: bool,
    ) -> Result<(), NexusError> {
        let generation = self.stop_controller.current_generation();
        let tree = self
            .list_worktrees()?
            .into_iter()
            .find(|t| t.run_id == run && t.status == "active")
            .ok_or("Managed worktree unavailable")?;
        self.finish_worktree(
            &tree.manager,
            run,
            agent,
            &tree.project_id,
            failed,
            generation,
        )
        .await?;
        Ok(())
    }
    pub(crate) async fn worker_spec(
        &self,
        req: &RemoteRunRequest,
        run: &str,
    ) -> Result<Option<(SandboxConfig, SandboxRunSpec)>, NexusError> {
        if req.synthetic {
            return Ok(None);
        }
        let cfg = Config::load(self.paths().clone())?;
        let mut sandbox = cfg.config.runtime.sandbox.clone();
        let unavailable = || {
            NexusError::Unavailable("An enabled worker sandbox, linked container adapter and registered workspaceId are required".into())
        };
        if !sandbox.enabled
            || sandbox.default_image.trim().is_empty()
            || sandbox.default_image.starts_with('-')
        {
            return Err(unavailable());
        }
        let agent = self
            .list_agents()?
            .into_iter()
            .find(|a| {
                a.name == req.agent_id
                    && a.enabled
                    && a.execution_runtime == Some(ExecutionRuntime::DockerSandbox)
            })
            .ok_or_else(unavailable)?;
        if cfg
            .config
            .governance
            .autonomy_level
            .for_agent(agent.autonomy)
            == crate::config::AutonomyLevel::Manual
        {
            return Err("Manual autonomy blocks unattended worker launches.".into());
        }
        let project = self
            .list_projects()?
            .into_iter()
            .find(|p| {
                Some(&p.id) == req.workspace_id.as_ref() && p.linked_agents.contains(&agent.name)
            })
            .ok_or_else(unavailable)?;
        let root = PathBuf::from(&project.root_path);
        if !root.is_dir() || root.canonicalize()? != root {
            return Err(unavailable());
        }
        let command = match agent.adapter.ok_or_else(unavailable)? {
            ExternalAdapterKind::Codex => vec![
                "codex".into(),
                "exec".into(),
                "--".into(),
                req.prompt.clone(),
            ],
            ExternalAdapterKind::ClaudeCode => vec![
                "claude".into(),
                "-p".into(),
                "--".into(),
                req.prompt.clone(),
            ],
            ExternalAdapterKind::Antigravity => return Err(unavailable()),
        };
        let path = match req.workspace_access {
            WorkspaceAccess::ReadOnly => root,
            WorkspaceAccess::Worktree
                if agent.workspace_access == Some(WorkspaceAccess::Worktree)
                    && project.default_access == WorkspaceAccess::Worktree =>
            {
                self.start_worktree(&cfg, &project, run).await?.path
            }
            _ => return Err(unavailable()),
        };
        sandbox.memory_limit_mb = sandbox.memory_limit_mb.clamp(128, 8192);
        sandbox.cpu_limit = sandbox.cpu_limit.clamp(0.25, 4.0);
        Ok(Some((
            sandbox,
            SandboxRunSpec {
                run_id: run.into(),
                task_id: run.into(),
                workspace_path: path.clone(),
                allowed_root: Some(path),
                workspace_access: req.workspace_access,
                command,
                timeout_secs: req.timeout_secs.unwrap_or(300).clamp(1, 300),
                ..Default::default()
            },
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::NexusPaths,
        scheduler::{EventEmitter, RuntimeEvent},
    };
    use serde_json::json;
    struct Events;
    impl EventEmitter for Events {
        fn emit(&self, _: RuntimeEvent<'_>) {}
        fn notify(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    #[tokio::test]
    async fn worker_uses_only_registered_root_or_tracked_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(tmp.path().join("worker"));
        let rt = NexusRuntime::at(paths.clone(), std::sync::Arc::new(Events)).unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        for args in [
            vec!["init", "-q"],
            vec![
                "-c",
                "user.email=test@example.org",
                "-c",
                "user.name=test",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "base",
                "--allow-empty",
            ],
        ] {
            assert!(
                std::process::Command::new("git")
                    .current_dir(&root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let mut cfg = rt.current_config();
        cfg.runtime.sandbox.enabled = true;
        cfg.runtime.sandbox.cpu_limit = 99.0;
        cfg.runtime.sandbox.memory_limit_mb = 99999;
        std::fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
        rt.save_agent(serde_json::from_value(json!({"name":"worker","archetype":"external","adapter":"codex","executionRuntime":"docker_sandbox","workspaceAccess":"worktree","enabled":true})).unwrap()).unwrap();
        let save = |access: &str| {
            rt.save_project(serde_json::from_value(json!({"id":"repo","name":"repo","rootPath":root,"defaultAccess":access,"linkedAgents":["worker"]})).unwrap()).unwrap()
        };
        save("read_only");
        let mut req: RemoteRunRequest = serde_json::from_value(
            json!({"agentId":"worker","prompt":"--flag","workspaceId":"repo"}),
        )
        .unwrap();
        let (policy, spec) = rt.worker_spec(&req, "reader").await.unwrap().unwrap();
        assert_eq!(spec.workspace_path, root.canonicalize().unwrap());
        assert_eq!(spec.command, ["codex", "exec", "--", "--flag"]);
        assert_eq!((policy.cpu_limit, policy.memory_limit_mb), (4.0, 8192));
        req.workspace_access = WorkspaceAccess::Worktree;
        assert!(rt.worker_spec(&req, "denied").await.is_err());
        save("worktree");
        let (_, spec) = rt.worker_spec(&req, "writer").await.unwrap().unwrap();
        assert!(
            spec.workspace_path
                .starts_with(paths.root().canonicalize().unwrap().join("worktrees"))
        );
        assert_eq!(
            rt.list_worktrees().unwrap()[0].manager.path,
            spec.workspace_path
        );
        assert_ne!(root.canonicalize().unwrap(), spec.workspace_path);
        rt.finish_worker_tree("writer", "worker", false)
            .await
            .unwrap();
        assert!(rt.list_worktrees().unwrap().is_empty());
    }
}
