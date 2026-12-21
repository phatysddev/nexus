//! Recursive, debounced `notify` watcher on `<config>/brain/` that triggers
//! incremental Personal Brain re-indexing when Markdown files change.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::NexusError;
use crate::redact::redact;

/// Returns `true` for OS metadata, editor swap/temp files, and non-Markdown artifacts.
pub fn should_ignore_brain_path(path: &Path) -> bool {
    for component in path.components() {
        let name = component.as_os_str().to_string_lossy();
        if name == ".DS_Store" || name == ".git" || name.starts_with("._") {
            return true;
        }
    }
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if file_name.starts_with('.') || file_name.ends_with('~') {
        return true;
    }
    let lower = file_name.to_ascii_lowercase();
    for suffix in [".tmp", ".swp", ".swo", ".swx", ".bak", ".part", ".crdownload"] {
        if lower.ends_with(suffix) {
            return true;
        }
    }
    if path.extension().is_some() {
        return path.extension().and_then(|e| e.to_str()) != Some("md");
    }
    false
}

fn event_relevant(ev: &Event) -> bool {
    match ev.kind {
        EventKind::Access(_) => false,
        _ => ev.paths.iter().any(|p| !should_ignore_brain_path(p)),
    }
}

pub struct BrainWatcherHandle {
    _watcher: RecommendedWatcher,
    cancel: CancellationToken,
    running: Arc<AtomicBool>,
}

impl std::fmt::Debug for BrainWatcherHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrainWatcherHandle")
            .field("running", &self.running.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Drop for BrainWatcherHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        self.cancel.cancel();
    }
}

impl BrainWatcherHandle {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// Starts a recursive watcher on `root` with `debounce` coalescing, invoking
    /// `on_change()` whenever relevant `.md` files are created, modified, or deleted.
    pub fn start<F, Fut>(
        root: PathBuf,
        debounce: Duration,
        running: Arc<AtomicBool>,
        mut on_change: F,
    ) -> Result<Self, NexusError>
    where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        super::safe_fs::mkdir(&root)?;

        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(event) = res
                    && event_relevant(&event)
                {
                    let _ = tx.send(());
                }
            },
            notify::Config::default().with_follow_symlinks(false),
        )
        .map_err(|e| {
            NexusError::Message(format!(
                "failed to start brain watcher: {}",
                redact(&e.to_string())
            ))
        })?;

        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| {
                NexusError::Message(format!(
                    "failed to watch brain dir: {}",
                    redact(&e.to_string())
                ))
            })?;

        let cancel = CancellationToken::new();
        let cancel_task = cancel.clone();
        let running_task = running.clone();
        running.store(true, Ordering::Relaxed);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = cancel_task.cancelled() => break,
                    maybe = rx.recv() => {
                        if maybe.is_none() {
                            break;
                        }
                        // Debounce window: coalesce rapid bursts of editor writes/renames.
                        loop {
                            let sleep = tokio::time::sleep(debounce);
                            tokio::pin!(sleep);
                            tokio::select! {
                                _ = cancel_task.cancelled() => {
                                    running_task.store(false, Ordering::Relaxed);
                                    return;
                                }
                                more = rx.recv() => {
                                    if more.is_none() {
                                        running_task.store(false, Ordering::Relaxed);
                                        return;
                                    }
                                    continue;
                                }
                                _ = &mut sleep => break,
                            }
                        }
                        on_change().await;
                    }
                }
            }
            running_task.store(false, Ordering::Relaxed);
        });

        Ok(Self {
            _watcher: watcher,
            cancel,
            running,
        })
    }
}
