use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::config::{
    DEFAULT_GEMINI_EMBEDDING_MODEL, DEFAULT_OLLAMA_EMBEDDING_MODEL, DEFAULT_OPENAI_EMBEDDING_MODEL,
    EmbeddingProvider,
};
use crate::db::BudgetLevel;
use crate::redact::redact;

use super::{ModelRef, Router, RouterError};

const EMBEDDING_CACHE_CAPACITY: usize = 128;

type CacheKey = (String, String, String);

#[derive(Debug, Default)]
struct EmbeddingLruCache {
    entries: VecDeque<(CacheKey, Vec<f32>)>,
}

impl EmbeddingLruCache {
    fn get(&mut self, key: &CacheKey) -> Option<Vec<f32>> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(pos)?;
        let vec = entry.1.clone();
        self.entries.push_back(entry);
        Some(vec)
    }

    fn insert(&mut self, key: CacheKey, vector: Vec<f32>) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        while self.entries.len() >= EMBEDDING_CACHE_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((key, vector));
    }
}

static EMBEDDING_CACHE: OnceLock<Mutex<EmbeddingLruCache>> = OnceLock::new();

fn embedding_cache() -> &'static Mutex<EmbeddingLruCache> {
    EMBEDDING_CACHE.get_or_init(|| Mutex::new(EmbeddingLruCache::default()))
}

fn cache_key(base_url: &str, model: &str, text: &str) -> CacheKey {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (
        base_url.trim_end_matches('/').to_string(),
        model.trim().to_string(),
        normalized,
    )
}

fn cached_embedding(base_url: &str, model: &str, text: &str) -> Option<Vec<f32>> {
    let key = cache_key(base_url, model, text);
    if key.2.is_empty() {
        return None;
    }
    embedding_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
}

fn cache_embedding(base_url: &str, model: &str, text: &str, vector: &[f32]) {
    let key = cache_key(base_url, model, text);
    if key.2.is_empty() || vector.is_empty() {
        return;
    }
    embedding_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, vector.to_vec());
}

#[cfg(test)]
pub(crate) fn clear_embedding_cache() {
    embedding_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entries
        .clear();
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddingTarget {
    pub provider: String,
    pub model: ModelRef,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingOutput {
    pub vector: Vec<f32>,
    pub model: String,
    pub provider: String,
    pub input_tokens: u64,
    pub cost_usd: f64,
}

fn is_likely_embedding_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("embed")
        || lower.contains("minilm")
        || lower.contains("bge")
        || lower.contains("e5")
        || lower.contains("snowflake-arctic")
}

impl Router {
    pub(crate) fn ollama_is_enabled(&self) -> bool {
        self.config
            .providers
            .get("ollama")
            .map(|p| p.is_enabled())
            .unwrap_or(true)
    }

    /// Probes Ollama `/api/tags` using the router's HTTP client with a short timeout
    /// and returns the first installed embedding model name (preferring `nomic-embed-text`).
    pub async fn probe_ollama_embedding_model(&self) -> Option<String> {
        if !self.ollama_is_enabled() {
            return None;
        }
        let base_url = self.base_url("ollama").ok()?;
        let url = format!("{base_url}/api/tags");
        let resp = self
            .local_http_client()
            .ok()?
            .get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let payload: Value = resp.json().await.ok()?;
        let models = payload["models"].as_array()?;
        let names: Vec<String> = models
            .iter()
            .filter_map(|item| {
                item["name"]
                    .as_str()
                    .or_else(|| item["model"].as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .collect();

        const MULTILINGUAL_OLLAMA_PREFIXES: &[&str] = &[
            "bge-m3",
            "nomic-embed-text-v2-moe",
            "multilingual-e5",
            "snowflake-arctic-embed2",
            "qwen3-embedding",
            "paraphrase-multilingual",
        ];
        if let Some(multi) = names.iter().find(|n| {
            let l = n.to_ascii_lowercase();
            MULTILINGUAL_OLLAMA_PREFIXES
                .iter()
                .any(|p| l == *p || l.starts_with(&format!("{p}:")))
        }) {
            return Some(multi.clone());
        }
        if let Some(nomic) = names.iter().find(|n| {
            let l = n.to_ascii_lowercase();
            l == DEFAULT_OLLAMA_EMBEDDING_MODEL
                || l.starts_with(&format!("{DEFAULT_OLLAMA_EMBEDDING_MODEL}:"))
        }) {
            return Some(nomic.clone());
        }
        names.into_iter().find(|n| is_likely_embedding_model(n))
    }

    fn configured_embedding_override(&self) -> Option<(Option<String>, String)> {
        let raw = self
            .config
            .memory
            .embedding_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?;
        if let Some((provider, model)) = raw.split_once('/')
            && !provider.trim().is_empty()
            && !model.trim().is_empty()
        {
            return Some((
                Some(provider.trim().to_ascii_lowercase()),
                model.trim().to_string(),
            ));
        }
        Some((None, raw.to_string()))
    }

    fn cloud_provider_ready(&self, provider: &str) -> bool {
        let enabled = self
            .config
            .providers
            .get(provider)
            .map(|p| p.is_enabled())
            .unwrap_or(true);
        if !enabled {
            return false;
        }
        if self.key(provider).is_err() {
            return false;
        }
        self.db()
            .budget_status(provider, &self.config.budget)
            .map(|s| s.level < BudgetLevel::Exhausted)
            .unwrap_or(false)
    }

    /// Resolves the synchronous embedding target without network probing.
    /// Respects `privacy.localOnlyRequests` and `privacy.cloudModelUsage`.
    pub fn resolve_embedding_target(&self, local_only_override: bool) -> Option<EmbeddingTarget> {
        let mem = &self.config.memory;
        if !mem.semantic_search_enabled || mem.embedding_provider == EmbeddingProvider::Disabled {
            return None;
        }
        let local_only = self.is_local_only(local_only_override);
        let override_model = self.configured_embedding_override();

        let ollama_target = |model_name: String| EmbeddingTarget {
            provider: "ollama".into(),
            model: ModelRef {
                provider: "ollama".into(),
                model: model_name,
            },
        };
        let cloud_target = |provider: &str, default_model: &str| {
            let model_name = match &override_model {
                Some((Some(p), m)) if p == provider => m.clone(),
                Some((None, m)) => m.clone(),
                _ => default_model.to_string(),
            };
            EmbeddingTarget {
                provider: provider.to_string(),
                model: ModelRef {
                    provider: provider.to_string(),
                    model: model_name,
                },
            }
        };

        if local_only {
            if !self.ollama_is_enabled() {
                return None;
            }
            let model_name = match override_model {
                Some((Some(ref p), ref m)) if p == "ollama" => m.clone(),
                Some((None, ref m)) => m.clone(),
                _ => DEFAULT_OLLAMA_EMBEDDING_MODEL.to_string(),
            };
            return Some(ollama_target(model_name));
        }

        match mem.embedding_provider {
            EmbeddingProvider::Disabled => None,
            EmbeddingProvider::Ollama => {
                if !self.ollama_is_enabled() {
                    return None;
                }
                let model_name = match override_model {
                    Some((Some(ref p), ref m)) if p == "ollama" => m.clone(),
                    Some((None, ref m)) => m.clone(),
                    _ => DEFAULT_OLLAMA_EMBEDDING_MODEL.to_string(),
                };
                Some(ollama_target(model_name))
            }
            EmbeddingProvider::Openai => self
                .cloud_provider_ready("openai")
                .then(|| cloud_target("openai", DEFAULT_OPENAI_EMBEDDING_MODEL)),
            EmbeddingProvider::Gemini => self
                .cloud_provider_ready("gemini")
                .then(|| cloud_target("gemini", DEFAULT_GEMINI_EMBEDDING_MODEL)),
            EmbeddingProvider::Auto => {
                if let Some((Some(ref p), ref m)) = override_model {
                    return match p.as_str() {
                        "ollama" if self.ollama_is_enabled() => Some(ollama_target(m.clone())),
                        "openai" if self.cloud_provider_ready("openai") => {
                            Some(cloud_target("openai", m))
                        }
                        "gemini" if self.cloud_provider_ready("gemini") => {
                            Some(cloud_target("gemini", m))
                        }
                        _ => None,
                    };
                }
                if self.ollama_is_enabled() {
                    let model_name = override_model
                        .map(|(_, m)| m)
                        .unwrap_or_else(|| DEFAULT_OLLAMA_EMBEDDING_MODEL.to_string());
                    return Some(ollama_target(model_name));
                }
                if self.cloud_provider_ready("openai") {
                    return Some(cloud_target("openai", DEFAULT_OPENAI_EMBEDDING_MODEL));
                }
                if self.cloud_provider_ready("gemini") {
                    return Some(cloud_target("gemini", DEFAULT_GEMINI_EMBEDDING_MODEL));
                }
                None
            }
        }
    }

    /// Looks up a cached query embedding scoped to the configured provider base URL
    /// while strictly enforcing `local_only` policy.
    pub(crate) fn cached_embedding_for(
        &self,
        model: &str,
        text: &str,
        local_only_override: bool,
    ) -> Option<Vec<f32>> {
        let (provider, _) = model.split_once('/')?;
        if self.is_local_only(local_only_override) && provider != "ollama" {
            return None;
        }
        let base_url = self.base_url(provider).ok()?;
        cached_embedding(&base_url, model, text)
    }

    async fn embed_once(
        &self,
        target: &EmbeddingTarget,
        text: &str,
        local_only: bool,
        record_usage: bool,
        use_cache: bool,
    ) -> Result<EmbeddingOutput, RouterError> {
        if local_only && target.provider != "ollama" {
            return Err(RouterError::LocalOnlyPolicyBlocked(format!(
                "Outbound embedding call to `{}` blocked by Local-only privacy mode.",
                target.model
            )));
        }

        let model_id = target.model.to_string();
        let base_url = self.base_url(&target.provider).ok().unwrap_or_default();
        if use_cache && let Some(vector) = cached_embedding(&base_url, &model_id, text) {
            return Ok(EmbeddingOutput {
                vector,
                model: model_id,
                provider: target.provider.clone(),
                input_tokens: 0,
                cost_usd: 0.0,
            });
        }

        let validate = |vector: &[f32]| {
            if vector.iter().all(|value| value.is_finite())
                && vector.iter().any(|value| *value != 0.0)
            {
                Ok(())
            } else {
                Err(Self::invalid(
                    &target.model,
                    "invalid cosine embedding vector",
                ))
            }
        };

        match target.provider.as_str() {
            "ollama" => {
                let vector = self.ollama_embed(&target.model, text).await?;
                validate(&vector)?;
                if use_cache {
                    cache_embedding(&base_url, &model_id, text, &vector);
                }
                let input_tokens = (text.chars().count().div_ceil(4)).max(1) as u64;
                Ok(EmbeddingOutput {
                    vector,
                    model: model_id,
                    provider: "ollama".into(),
                    input_tokens,
                    cost_usd: 0.0,
                })
            }
            "openai" => {
                let (vector, input_tokens) = self.openai_embed(&target.model, text).await?;
                validate(&vector)?;
                if use_cache {
                    cache_embedding(&base_url, &model_id, text, &vector);
                }
                let cost_usd = if record_usage {
                    self.db()
                        .record_usage(
                            &model_id,
                            "embedding",
                            "embedding",
                            input_tokens,
                            0,
                            0,
                        )?
                        .cost_usd
                } else {
                    0.0
                };
                Ok(EmbeddingOutput {
                    vector,
                    model: model_id,
                    provider: "openai".into(),
                    input_tokens,
                    cost_usd,
                })
            }
            "gemini" => {
                let (vector, input_tokens) = self.gemini_embed(&target.model, text).await?;
                validate(&vector)?;
                if use_cache {
                    cache_embedding(&base_url, &model_id, text, &vector);
                }
                let cost_usd = if record_usage {
                    self.db()
                        .record_usage(
                            &model_id,
                            "embedding",
                            "embedding",
                            input_tokens,
                            0,
                            0,
                        )?
                        .cost_usd
                } else {
                    0.0
                };
                Ok(EmbeddingOutput {
                    vector,
                    model: model_id,
                    provider: "gemini".into(),
                    input_tokens,
                    cost_usd,
                })
            }
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    async fn resolve_async_candidates(
        &self,
        preferred_model: Option<&str>,
        local_only: bool,
    ) -> Vec<EmbeddingTarget> {
        let mem = &self.config.memory;
        if !mem.semantic_search_enabled || mem.embedding_provider == EmbeddingProvider::Disabled {
            return Vec::new();
        }

        let mut candidates = Vec::new();
        let mut push_unique = |target: EmbeddingTarget| {
            if !candidates.contains(&target) {
                candidates.push(target);
            }
        };

        if let Some(pref) = preferred_model.map(str::trim).filter(|s| !s.is_empty())
            && let Ok(model_ref) = ModelRef::parse(pref)
            && (!local_only || model_ref.provider == "ollama")
        {
            let ready = match model_ref.provider.as_str() {
                "ollama" => self.ollama_is_enabled(),
                "openai" => !local_only && self.cloud_provider_ready("openai"),
                "gemini" => !local_only && self.cloud_provider_ready("gemini"),
                _ => false,
            };
            if ready {
                push_unique(EmbeddingTarget {
                    provider: model_ref.provider.clone(),
                    model: model_ref,
                });
            }
        }

        let override_model = self.configured_embedding_override();

        if local_only {
            if !self.ollama_is_enabled() {
                return candidates;
            }
            match &override_model {
                Some((Some(p), m)) if p == "ollama" => {
                    push_unique(EmbeddingTarget {
                        provider: "ollama".into(),
                        model: ModelRef {
                            provider: "ollama".into(),
                            model: m.clone(),
                        },
                    });
                }
                Some((None, m)) => {
                    push_unique(EmbeddingTarget {
                        provider: "ollama".into(),
                        model: ModelRef {
                            provider: "ollama".into(),
                            model: m.clone(),
                        },
                    });
                }
                _ => {
                    if let Some(probed) = self.probe_ollama_embedding_model().await {
                        push_unique(EmbeddingTarget {
                            provider: "ollama".into(),
                            model: ModelRef {
                                provider: "ollama".into(),
                                model: probed,
                            },
                        });
                    }
                    push_unique(EmbeddingTarget {
                        provider: "ollama".into(),
                        model: ModelRef {
                            provider: "ollama".into(),
                            model: DEFAULT_OLLAMA_EMBEDDING_MODEL.into(),
                        },
                    });
                }
            }
            return candidates;
        }

        match mem.embedding_provider {
            EmbeddingProvider::Disabled => {}
            EmbeddingProvider::Ollama => {
                if self.ollama_is_enabled() {
                    let model_name = match &override_model {
                        Some((Some(p), m)) if p == "ollama" => Some(m.clone()),
                        Some((None, m)) => Some(m.clone()),
                        _ => self.probe_ollama_embedding_model().await,
                    }
                    .unwrap_or_else(|| DEFAULT_OLLAMA_EMBEDDING_MODEL.into());
                    push_unique(EmbeddingTarget {
                        provider: "ollama".into(),
                        model: ModelRef {
                            provider: "ollama".into(),
                            model: model_name,
                        },
                    });
                }
            }
            EmbeddingProvider::Openai => {
                if self.cloud_provider_ready("openai") {
                    let model_name = match &override_model {
                        Some((Some(p), m)) if p == "openai" => m.clone(),
                        Some((None, m)) => m.clone(),
                        _ => DEFAULT_OPENAI_EMBEDDING_MODEL.into(),
                    };
                    push_unique(EmbeddingTarget {
                        provider: "openai".into(),
                        model: ModelRef {
                            provider: "openai".into(),
                            model: model_name,
                        },
                    });
                }
            }
            EmbeddingProvider::Gemini => {
                if self.cloud_provider_ready("gemini") {
                    let model_name = match &override_model {
                        Some((Some(p), m)) if p == "gemini" => m.clone(),
                        Some((None, m)) => m.clone(),
                        _ => DEFAULT_GEMINI_EMBEDDING_MODEL.into(),
                    };
                    push_unique(EmbeddingTarget {
                        provider: "gemini".into(),
                        model: ModelRef {
                            provider: "gemini".into(),
                            model: model_name,
                        },
                    });
                }
            }
            EmbeddingProvider::Auto => {
                if let Some((Some(p), m)) = &override_model {
                    match p.as_str() {
                        "ollama" if self.ollama_is_enabled() => push_unique(EmbeddingTarget {
                            provider: "ollama".into(),
                            model: ModelRef {
                                provider: "ollama".into(),
                                model: m.clone(),
                            },
                        }),
                        "openai" if self.cloud_provider_ready("openai") => {
                            push_unique(EmbeddingTarget {
                                provider: "openai".into(),
                                model: ModelRef {
                                    provider: "openai".into(),
                                    model: m.clone(),
                                },
                            })
                        }
                        "gemini" if self.cloud_provider_ready("gemini") => {
                            push_unique(EmbeddingTarget {
                                provider: "gemini".into(),
                                model: ModelRef {
                                    provider: "gemini".into(),
                                    model: m.clone(),
                                },
                            })
                        }
                        _ => {}
                    }
                } else if self.ollama_is_enabled() {
                    if let Some((None, m)) = &override_model {
                        push_unique(EmbeddingTarget {
                            provider: "ollama".into(),
                            model: ModelRef {
                                provider: "ollama".into(),
                                model: m.clone(),
                            },
                        });
                    } else if let Some(probed) = self.probe_ollama_embedding_model().await {
                        push_unique(EmbeddingTarget {
                            provider: "ollama".into(),
                            model: ModelRef {
                                provider: "ollama".into(),
                                model: probed,
                            },
                        });
                    }
                }

                if self.cloud_provider_ready("openai") {
                    push_unique(EmbeddingTarget {
                        provider: "openai".into(),
                        model: ModelRef {
                            provider: "openai".into(),
                            model: DEFAULT_OPENAI_EMBEDDING_MODEL.into(),
                        },
                    });
                }
                if self.cloud_provider_ready("gemini") {
                    push_unique(EmbeddingTarget {
                        provider: "gemini".into(),
                        model: ModelRef {
                            provider: "gemini".into(),
                            model: DEFAULT_GEMINI_EMBEDDING_MODEL.into(),
                        },
                    });
                }
            }
        }

        candidates
    }

    /// Generates an embedding vector while enforcing `privacy.localOnlyRequests` and
    /// `privacy.cloudModelUsage`. Returns `Ok(None)` when embeddings are disabled or no
    /// permitted embedding provider is reachable so callers can fall back to SQLite FTS5.
    pub async fn embed_text(
        &self,
        text: &str,
        preferred_model: Option<&str>,
        local_only_override: bool,
    ) -> Result<Option<EmbeddingOutput>, RouterError> {
        let (out, _reason) = self
            .embed_text_inner(text, preferred_model, local_only_override)
            .await;
        Ok(out)
    }

    /// Generates an embedding vector and returns a concise redacted diagnostic reason
    /// when embeddings are disabled, unavailable, or rejected by every candidate provider.
    pub(crate) async fn embed_text_with_reason(
        &self,
        text: &str,
        preferred_model: Option<&str>,
        local_only_override: bool,
    ) -> (Option<EmbeddingOutput>, Option<String>) {
        self.embed_text_inner(text, preferred_model, local_only_override)
            .await
    }

    /// Embed Brain queries in the same vector space as the stored chunks.
    pub(crate) async fn embed_brain_query(
        &self,
        text: &str,
        model: &str,
        local_only_override: bool,
    ) -> Option<Vec<f32>> {
        let local_only = self.is_local_only(local_only_override);
        let model = ModelRef::parse(model).ok()?;
        let ready = match model.provider.as_str() {
            "ollama" => self.ollama_is_enabled(),
            "openai" | "gemini" => !local_only && self.cloud_provider_ready(&model.provider),
            _ => false,
        };
        if !ready {
            return None;
        }
        let target = EmbeddingTarget {
            provider: model.provider.clone(),
            model,
        };
        match self.embed_once(&target, text, local_only, true, true).await {
            Ok(out) => Some(out.vector),
            Err(err) => {
                tracing::warn!(
                    error = %redact(&err.to_string()),
                    "query embedding unavailable; using FTS5"
                );
                None
            }
        }
    }

    async fn embed_text_inner(
        &self,
        text: &str,
        preferred_model: Option<&str>,
        local_only_override: bool,
    ) -> (Option<EmbeddingOutput>, Option<String>) {
        if text.trim().is_empty() {
            return (None, None);
        }
        let local_only = self.is_local_only(local_only_override);
        let candidates = self
            .resolve_async_candidates(preferred_model, local_only)
            .await;
        if candidates.is_empty() {
            let reason = if !self.config.memory.semantic_search_enabled
                || self.config.memory.embedding_provider == EmbeddingProvider::Disabled
            {
                None
            } else if local_only {
                Some("Local-only mode: Ollama embedding model unavailable".to_string())
            } else {
                Some("No embedding provider configured".to_string())
            };
            return (None, reason);
        }

        let mut last_error: Option<String> = None;
        for target in candidates {
            match self
                .embed_once(&target, text, local_only, true, false)
                .await
            {
                Ok(out) => return (Some(out), None),
                Err(err) => {
                    let safe_err = redact(&err.to_string()).into_owned();
                    let safe_model = redact(&target.model.to_string()).into_owned();
                    tracing::warn!(
                        provider = %target.provider,
                        model = %safe_model,
                        error = %safe_err,
                        "embedding request unavailable; trying fallback or FTS5"
                    );
                    last_error = Some(if local_only && target.provider == "ollama" {
                        format!("Local-only mode: Ollama embedding unavailable ({safe_err})")
                    } else {
                        format!("{safe_model}: {safe_err}")
                    });
                }
            }
        }

        let reason = last_error.map(|s| s.chars().take(180).collect());
        (None, reason)
    }

    pub(crate) async fn embed_routing_text(
        &self,
        target: &EmbeddingTarget,
        text: &str,
        local_only: bool,
        record_usage: bool,
    ) -> Result<EmbeddingOutput, RouterError> {
        if target.provider != "ollama" && !self.cloud_provider_ready(&target.provider) {
            return Err(Self::invalid(
                &target.model,
                "Embedding provider unavailable",
            ));
        }
        self.embed_once(
            target,
            text,
            self.is_local_only(local_only),
            record_usage,
            false,
        )
        .await
    }

    pub(crate) async fn routing_index_target(&self, local_only: bool) -> Option<EmbeddingTarget> {
        let local_only = self.is_local_only(local_only);
        let target = self.resolve_embedding_target(local_only)?;
        if target.provider == "ollama"
            && self
                .configured_embedding_override()
                .is_none_or(|(provider, _)| provider.as_deref().is_some_and(|p| p != "ollama"))
        {
            // The routing index only uses a configured or discovered local model.
            let discovered = self.probe_ollama_embedding_model().await;
            return if let Some(model) = discovered {
                Some(EmbeddingTarget {
                    provider: "ollama".into(),
                    model: ModelRef {
                        provider: "ollama".into(),
                        model,
                    },
                })
            } else if !local_only
                && self.config.memory.embedding_provider == EmbeddingProvider::Auto
            {
                self.resolve_async_candidates(None, false)
                    .await
                    .into_iter()
                    .find(|candidate| candidate.provider != "ollama")
            } else {
                None
            };
        }
        Some(target)
    }
}
