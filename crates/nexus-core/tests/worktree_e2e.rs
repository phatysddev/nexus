
use nexus_core::{
    NexusRuntime, approvals::queue_diff, db::Database, orchestrator::worktree::Strategy,
    scheduler::RuntimeEvent,
};
use nexus_core::{
    config::NexusPaths, orchestrator::worktree::WorktreeManager, scheduler::EventEmitter,
};
use std::{fs, path::Path, process::Command, sync::Arc};
struct Events;
impl EventEmitter for Events {
    fn emit(&self, _: RuntimeEvent<'_>) {}
    fn notify(&self, _: &str, _: &str) -> std::result::Result<(), String> {
        Ok(())
    }
}
fn git(p: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{:?}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
#[tokio::test]
async fn real_git_approval_lifecycle() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("trees");
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    let rt = NexusRuntime::at(
        NexusPaths::from_root(tmp.path().join("cfg")),
        Arc::new(Events),
    )
    .unwrap();
    let db =
        Database::open(&NexusPaths::from_root(tmp.path().join("cfg")).database_file()).unwrap();
    assert!(
        WorktreeManager::create_worktree(&root, "project", &repo, "bad", "HEAD")
            .await
            .is_err()
    );
    git(&repo, &["init", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.org"]);
    git(&repo, &["config", "commit.gpgSign", "false"]);
    fs::write(repo.join("file"), "old\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "initial"]);
    assert!(
        WorktreeManager::create_worktree(&root, "project", &repo, "../escape", "HEAD")
            .await
            .is_err()
    );
    for run in ["deny", "keep", "conflict", "changed", "delete", "patch"] {
        let m = WorktreeManager::create_worktree(&root, "project", &repo, run, "HEAD")
            .await
            .unwrap();
        db.track_tree(run, "project", &m).unwrap();
        fs::write(m.path.join("file"), "sk-secret AIzaPRIVATE sk-ant-secret\n").unwrap();
        fs::write(m.path.join(".env.test"), "TOKEN=private-value\n").unwrap();
        if run == "delete" {
            fs::remove_file(m.path.join("file")).unwrap()
        }
        assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "old\n");
        let d = rt.get_worktree_diff(run).await;
        assert!(d.is_err());
        let d = m.inspect_diff().await.unwrap();
        assert_eq!(d.files.len(), 2);
        assert!(
            d.preview.contains("[REDACTED]")
                && !d.preview.contains("private-value")
                && !d.preview.contains("secret")
                && !d.preview.contains("PRIVATE")
        );
        assert_eq!(d.deletions, 1);
        assert_eq!(d.insertions, if run == "delete" { 1 } else { 2 });
        let item = queue_diff(&db, run, "writer", "project", &d).unwrap();
        assert!(
            rt.resolve_approval(item.id, "approve_scoped".into())
                .await
                .is_err()
        );
        if run == "conflict" {
            fs::write(repo.join("file"), "local\n").unwrap();
        }
        if run == "changed" {
            fs::write(m.path.join("file"), "unreviewed").unwrap();
        }
        if run != "deny" {
            let strategy = if run == "keep" {
                Strategy::KeepBranch
            } else {
                Strategy::ApplyPatch
            };
            let result = rt
                .resolve_approval_with_strategy(item.id, "approve_once".into(), Some(strategy))
                .await;
            if matches!(run, "conflict" | "changed" | "delete") {
                assert!(result.is_err());
                if run == "conflict" {
                    assert!(matches!(
                        result,
                        Err(nexus_core::NexusError::WorktreeConflict)
                    ));
                    assert_eq!(fs::read_to_string(repo.join("file")).unwrap(), "local\n");
                    fs::write(repo.join("file"), "old\n").unwrap();
                }
                assert!(!repo.join(".env.test").exists());
            } else {
                assert!(result.unwrap().executed)
            }
        }
        if !matches!(run, "keep" | "patch") {
            rt.resolve_approval(item.id, "deny".into()).await.unwrap();
        }
        assert!(rt.resolve_approval(item.id, "deny".into()).await.is_err());
        assert!(!m.path.exists());
        assert!(rt.list_worktrees().unwrap().is_empty());
        assert_eq!(
            git(&repo, &["branch", "--list", &m.branch]).contains(&m.branch),
            run == "keep"
        );
        assert_eq!(git(&repo, &["branch", "--show-current"]).trim(), "main");
        if run == "keep" {
            assert!(git(&repo, &["show", "nexus/run-keep:file"]).contains("sk-secret"))
        }
        assert_eq!(
            fs::read_to_string(repo.join("file"))
                .unwrap()
                .contains("sk-secret"),
            run == "patch"
        );
    }
}

#[tokio::test]
async fn startup_recovers_interrupted_worktree_and_caps_preview() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    git(
        &repo,
        &[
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
    );
    let paths = NexusPaths::from_root(dir.path().join("cfg"));
    let root = paths.root().join("worktrees");
    #[cfg(unix)]
    {
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(dir.path(), root.join("escape")).unwrap();
        assert!(
            WorktreeManager::create_worktree(&root, "escape", &repo, "unsafe", "HEAD")
                .await
                .is_err()
        );
        assert!(!dir.path().join("unsafe").exists());
    }
    let m = WorktreeManager::create_worktree(&root, "demo", &repo, "interrupted", "HEAD")
        .await
        .unwrap();
    fs::write(m.path.join("large file.txt"), "a".repeat(200000)).unwrap();
    Database::open(&paths.database_file())
        .unwrap()
        .track_tree("interrupted", "demo", &m)
        .unwrap();
    let rt = NexusRuntime::at(paths, Arc::new(Events)).unwrap();
    assert_eq!(rt.list_worktrees().unwrap()[0].status, "orphaned");
    let d = rt.get_worktree_diff("interrupted").await.unwrap();
    assert!(d.truncated && d.preview.len() <= 128 * 1024);
    rt.cleanup_worktree("interrupted").await.unwrap();
    assert!(!m.path.exists());
}
