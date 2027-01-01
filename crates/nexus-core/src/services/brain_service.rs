use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Deserialize;

use crate::config::{EmbeddingProvider, MemoryConfig, update_memory_config_in_file};
use crate::domain::brain::{
    BrainCitation, BrainIndexStatus, BrainIndexSyncReport, BrainScope, BrainSearchHit,
};
use crate::redact::{redact, sanitize_brain_text};
use crate::scheduler::RuntimeEvent;
use crate::storage::brain_index::{
    brain_root_has_markdown, get_brain_index_status, has_brain_index_entries, reindex_all_brain,
    search_brain as index_search_brain, search_brain_with_contents, sync_brain_index,
    sync_brain_index_with_privacy,
};
use crate::storage::brain_watcher::BrainWatcherHandle;

use super::NexusRuntime;

const BRAIN_WATCHER_DEBOUNCE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchBrainInput {
    pub query: String,
    #[serde(default)]
    pub scopes: Option<Vec<BrainScope>>,
    #[serde(default)]
    pub top_k: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMemorySearchSettingsInput {
    pub semantic_search_enabled: Option<bool>,
    pub embedding_provider: Option<EmbeddingProvider>,
    pub embedding_model: Option<String>,
    pub clear_embedding_model: Option<bool>,
    pub top_k: Option<usize>,
    pub min_score: Option<f32>,
    pub max_context_tokens: Option<usize>,
    pub chunk_size_chars: Option<usize>,
    pub chunk_overlap_chars: Option<usize>,
}

impl NexusRuntime {
    /// Performs an initial incremental Personal Brain sync and starts the recursive
    /// debounced `notify` file watcher on `<config>/brain/`.
    pub async fn start_brain_watcher(self: &std::sync::Arc<Self>) -> Result<(), crate::NexusError> {
        let _ = self.sync_brain_index().await?;

        let weak = std::sync::Arc::downgrade(self);
        let root = self.brain.root().to_path_buf();
        let running_flag = self.brain_watcher_running.clone();
        let handle = BrainWatcherHandle::start(
            root,
            BRAIN_WATCHER_DEBOUNCE,
            running_flag,
            move || {
                let runtime = weak.upgrade();
                async move {
                    if let Some(rt) = runtime
                        && let Err(err) = rt.sync_brain_index().await
                    {
                        tracing::warn!(error = %redact(&err.to_string()), "brain watcher sync failed");
                    }
                }
            },
        )?;

        *self.brain_watcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        Ok(())
    }

    pub async fn sync_brain_index(&self) -> Result<BrainIndexSyncReport, crate::NexusError> {
        let cfg = self.reload();
        let router = self.router();
        let watcher_running = self.brain_watcher_running.load(Ordering::Relaxed);
        let report =
            sync_brain_index(&self.brain, &self.db, &router, &cfg.config, watcher_running).await?;
        self.events.emit(RuntimeEvent::BrainIndexUpdated(&report));
        Ok(report)
    }

    pub async fn reindex_brain(&self) -> Result<BrainIndexSyncReport, crate::NexusError> {
        let cfg = self.reload();
        let router = self.router();
        let watcher_running = self.brain_watcher_running.load(Ordering::Relaxed);
        let report =
            reindex_all_brain(&self.brain, &self.db, &router, &cfg.config, watcher_running).await?;
        self.events.emit(RuntimeEvent::BrainIndexUpdated(&report));
        Ok(report)
    }

    pub fn get_brain_index_status(&self) -> Result<BrainIndexStatus, crate::NexusError> {
        let cfg = self.reload();
        let watcher_running = self.brain_watcher_running.load(Ordering::Relaxed);
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        get_brain_index_status(&db, &cfg.config, watcher_running).map_err(Into::into)
    }

    pub async fn search_brain(
        &self,
        input: SearchBrainInput,
    ) -> Result<Vec<BrainSearchHit>, crate::NexusError> {
        self.ensure_brain_synced().await?;
        let cfg = self.reload();
        let router = self.router();
        let local_only = cfg.config.privacy.is_local_only_enforced();
        index_search_brain(
            &self.db,
            &router,
            &cfg.config,
            &input.query,
            input.scopes.as_deref(),
            input.top_k,
            local_only,
        )
        .await
    }

    pub fn update_memory_search_settings(
        &self,
        input: UpdateMemorySearchSettingsInput,
    ) -> Result<MemoryConfig, crate::NexusError> {
        let cfg = self.reload();
        let mut next = cfg.config.memory.clone();

        if let Some(enabled) = input.semantic_search_enabled {
            next.semantic_search_enabled = enabled;
        }
        if let Some(provider) = input.embedding_provider {
            next.embedding_provider = provider;
        }
        if input.clear_embedding_model.unwrap_or(false) {
            next.embedding_model = None;
        } else if let Some(model) = input.embedding_model {
            let trimmed = model.trim().to_string();
            next.embedding_model = (!trimmed.is_empty()).then_some(trimmed);
        }
        if let Some(top_k) = input.top_k {
            if top_k == 0 {
                return Err("topK must be at least 1".into());
            }
            next.top_k = top_k.min(50);
        }
        if let Some(min_score) = input.min_score {
            if !(0.0..=1.0).contains(&min_score) {
                return Err("minScore must be between 0.0 and 1.0".into());
            }
            next.min_score = min_score;
        }
        if let Some(max_tokens) = input.max_context_tokens {
            if max_tokens < 64 {
                return Err("maxContextTokens must be at least 64".into());
            }
            next.max_context_tokens = max_tokens;
        }
        if let Some(chunk_size) = input.chunk_size_chars {
            if chunk_size < 64 {
                return Err("chunkSizeChars must be at least 64".into());
            }
            next.chunk_size_chars = chunk_size;
        }
        if let Some(overlap) = input.chunk_overlap_chars {
            next.chunk_overlap_chars = overlap.min(next.chunk_size_chars / 2);
        }

        let updated = update_memory_config_in_file(&cfg.paths.config_file(), &next)?;
        self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::brain",
            &format!(
                "Updated memory search settings (semantic={}, provider={})",
                updated.memory.semantic_search_enabled,
                updated.memory.embedding_provider.as_str()
            ),
        );
        Ok(updated.memory)
    }

    pub(super) async fn ensure_brain_synced(&self) -> Result<(), crate::NexusError> {
        let cfg = self.reload();
        let router = self.router();
        let watcher_running = self.brain_watcher_running.load(Ordering::Relaxed);
        let report =
            sync_brain_index(&self.brain, &self.db, &router, &cfg.config, watcher_running).await?;
        if report.files_updated > 0 || report.files_removed > 0 || report.vector_rebuilt {
            self.events.emit(RuntimeEvent::BrainIndexUpdated(&report));
        }
        Ok(())
    }

    async fn ensure_brain_indexed(&self, local_only: bool) -> Result<(), crate::NexusError> {
        let already_indexed = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            has_brain_index_entries(&db)?
        };
        if !already_indexed && brain_root_has_markdown(self.brain.root()) {
            let cfg = self.reload();
            let router = self.router();
            let running = self.brain_watcher_running.load(Ordering::Relaxed);
            let report = sync_brain_index_with_privacy(
                &self.brain,
                &self.db,
                &router,
                &cfg.config,
                running,
                local_only,
            )
            .await?;
            self.events.emit(RuntimeEvent::BrainIndexUpdated(&report));
        }
        Ok(())
    }

    /// Retrieves targeted Personal Brain chunks for `query` using hybrid search,
    /// falling back gracefully to `pinned_docs` only if semantic search is disabled
    /// or yields no hits for explicitly pinned documents.
    pub(super) async fn retrieve_brain_context(
        &self,
        query: &str,
        scopes: Option<&[BrainScope]>,
        pinned_docs: &[String],
        local_only: bool,
        agent_brain_enabled: Option<bool>,
    ) -> (String, Vec<String>, Vec<BrainCitation>) {
        if agent_brain_enabled == Some(false)
            || agent_brain_enabled == Some(true) && pinned_docs.is_empty()
        {
            return (String::new(), Vec::new(), Vec::new());
        }
        let cfg = match crate::config::Config::load(self.paths().clone()) {
            Ok(loaded) => loaded,
            Err(_) => self.reload(),
        };
        let mut pinned_sections = Vec::new();
        let mut dynamic_sections = Vec::new();
        let mut sources = BTreeSet::new();
        let mut citations = Vec::new();

        // General Chat can use keyword retrieval even when vectors are disabled.
        if (agent_brain_enabled.is_none() || cfg.config.memory.semantic_search_enabled)
            && !query.trim().is_empty()
            && (agent_brain_enabled.is_some()
                || self.ensure_brain_indexed(local_only).await.is_ok())
        {
            let router = self.router();
            match search_brain_with_contents(
                &self.db,
                &router,
                &cfg.config,
                query,
                scopes,
                None,
                local_only,
            )
            .await
            {
                Ok(hits) => {
                    for item in hits {
                        if agent_brain_enabled.is_some()
                            && !pinned_docs.contains(&item.hit.file_path)
                        {
                            continue;
                        }
                        sources.insert(item.hit.file_path.clone());
                        let mode = match item.hit.match_mode {
                            crate::domain::brain::BrainMatchMode::Hybrid => "hybrid",
                            crate::domain::brain::BrainMatchMode::Vector => "vector",
                            crate::domain::brain::BrainMatchMode::Keyword => "keyword",
                        };
                        dynamic_sections.push(format!(
                            "<brain path=\"{}\" heading=\"{}\" match_mode=\"{mode}\" score=\"{:.3}\">\n{}\n</brain>",
                            item.hit.file_path,
                            item.hit.heading,
                            item.hit.score,
                            item.content.trim()
                        ));
                        citations.push(item.hit);
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        error = %redact(&err.to_string()),
                        "semantic brain retrieval failed; falling back to pinned docs"
                    );
                }
            }
        }

        // Emit stable pinned docs (especially profile.md) BEFORE dynamic per-turn hits
        // so provider Prompt Caching hits reliably on the static prefix.
        for doc in pinned_docs {
            if sources.contains(doc) {
                continue;
            }
            let should_pin = !cfg.config.memory.semantic_search_enabled
                || citations.is_empty()
                || doc == crate::domain::brain::PROFILE_DOC;
            if !should_pin {
                continue;
            }
            if let Ok(body) = self.brain.read(doc) {
                let safe_body = sanitize_brain_text(&body);
                let trimmed = safe_body.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if doc == crate::domain::brain::PROFILE_DOC
                    && !citations.is_empty()
                    && trimmed.chars().count() > 600
                {
                    continue;
                }
                sources.insert(doc.clone());
                pinned_sections.push(format!("<brain path=\"{doc}\">\n{trimmed}\n</brain>"));
            }
        }

        pinned_sections.extend(dynamic_sections);
        let (sources, citations) = super::chat_service::merge_brain_references(sources, citations);
        (pinned_sections.join("\n"), sources, citations)
    }
}
