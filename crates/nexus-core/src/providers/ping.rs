//! Minimal-cost provider model ping probes (`text`, `embedding`, `image`).
//!
//! Enforces `privacy.localOnlyRequests` / `privacy.cloudModelUsage`, validates
//! candidate endpoints through [`crate::config::locality`], uses redirect-safe
//! HTTP clients with a 15s request timeout, redacts all error details, and
//! records token-consuming probes into SQLite `api_usage`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::NexusError;
use crate::config::{Config, ModelCapability};
use crate::db::Database;
use crate::providers::anthropic::ANTHROPIC_VERSION;
use crate::redact::redact;

const PING_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const PING_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const ERROR_DETAIL_LIMIT: usize = 160;

/// Request payload for probing a single provider model.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PingProviderModelInput {
    pub provider: String,
    pub model_id: String,
    pub capability: ModelCapability,
    pub base_url: Option<String>,
    pub api_key_override: Option<String>,
}

/// Outcome of probing a single provider model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPingResult {
    pub ok: bool,
    pub model_id: String,
    pub capability: String,
    pub latency_ms: u64,
    pub probe_kind: String,
    pub http_status: Option<u16>,
    pub detail: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

fn capability_str(cap: ModelCapability) -> &'static str {
    match cap {
        ModelCapability::Text => "text",
        ModelCapability::Image => "image",
        ModelCapability::Embedding => "embedding",
    }
}

fn probe_kind_str(cap: ModelCapability) -> &'static str {
    match cap {
        ModelCapability::Text => "chat",
        ModelCapability::Image => "metadata",
        ModelCapability::Embedding => "embedding",
    }
}

fn provider_label(provider: &str) -> &'static str {
    match provider {
        "openai" => "OpenAI",
        "gemini" => "Google Gemini",
        "anthropic" => "Anthropic",
        "ollama" => "Ollama",
        _ => "this provider",
    }
}

fn truncate_redacted(raw: &str, limit: usize) -> String {
    let redacted = redact(raw);
    let trimmed = redacted.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out: String = trimmed.chars().take(limit).collect();
    if trimmed.chars().count() > limit {
        out.push('…');
    }
    out
}

fn extract_http_error_detail(status_code: u16, body: &str) -> String {
    let parsed_msg = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        v["error"]["message"]
            .as_str()
            .or_else(|| v["error"].as_str())
            .or_else(|| v["message"].as_str())
            .map(str::to_string)
    });
    let raw = parsed_msg.as_deref().unwrap_or(body);
    let cleaned = truncate_redacted(raw, ERROR_DETAIL_LIMIT);
    if cleaned.is_empty() {
        format!("HTTP {status_code}")
    } else {
        format!("HTTP {status_code}: {cleaned}")
    }
}

fn normalize_and_validate_model_id(provider: &str, raw: &str) -> Result<String, NexusError> {
    let mut id = raw.trim();
    let prefix = format!("{provider}/");
    while let Some(rest) = id.strip_prefix(&prefix) {
        id = rest;
    }
    id = id.trim();
    let lower = id.to_ascii_lowercase();
    if id.is_empty()
        || id.chars().any(|c| c.is_whitespace() || c.is_control())
        || id.contains("..")
        || id.contains(['/', '\\', '?', '#'])
        || lower.contains("%2f")
        || lower.contains("%2e")
        || redact(id) != id
    {
        return Err(NexusError::from("Invalid model ID"));
    }
    Ok(id.to_string())
}

fn build_probe_client(provider: &str) -> Result<reqwest::Client, NexusError> {
    let builder = if provider == "ollama" {
        crate::config::locality::client()
    } else {
        crate::config::locality::no_redirect_client()
    };
    builder
        .timeout(PING_REQUEST_TIMEOUT)
        .connect_timeout(PING_CONNECT_TIMEOUT)
        .build()
        .map_err(|err| NexusError::from(truncate_redacted(&err.to_string(), ERROR_DETAIL_LIMIT)))
}

fn append_model_segment_url(base_url: &str, model_segment: &str) -> Result<Url, NexusError> {
    let mut url =
        Url::parse(base_url).map_err(|_| NexusError::from("Invalid provider endpoint"))?;
    {
        let mut segments = url
            .path_segments_mut()
            .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
        segments.pop_if_empty();
        segments.push("models");
        segments.push(model_segment);
    }
    Ok(url)
}

fn prefers_max_completion_tokens(model_id: &str) -> bool {
    let lower = model_id.to_ascii_lowercase();
    lower.starts_with("gpt-5")
        || lower.starts_with("gpt-6")
        || lower.starts_with("o1")
        || lower.starts_with("o3")
        || lower.starts_with("o4")
}

fn is_token_param_error(status: u16, body: &str) -> bool {
    if status != 400 {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("max_tokens")
        || lower.contains("max_completion_tokens")
        || lower.contains("unsupported parameter")
}

fn record_ping_usage(
    db: &Arc<Mutex<Database>>,
    provider: &str,
    model_id: &str,
    kind: &str,
    input_tokens: u64,
    output_tokens: u64,
) {
    let full_model = format!("{provider}/{model_id}");
    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let _ = guard.record_usage(&full_model, "ping", kind, input_tokens, output_tokens, 0);
}

fn error_result(
    model_id: String,
    capability: ModelCapability,
    latency_ms: u64,
    http_status: Option<u16>,
    detail: impl Into<String>,
) -> ModelPingResult {
    ModelPingResult {
        ok: false,
        model_id,
        capability: capability_str(capability).to_string(),
        latency_ms,
        probe_kind: probe_kind_str(capability).to_string(),
        http_status,
        detail: Some(truncate_redacted(&detail.into(), ERROR_DETAIL_LIMIT)),
        input_tokens: None,
        output_tokens: None,
    }
}

/// Probes a single model with minimal cost and strict privacy/locality checks.
pub async fn ping_provider_model(
    cfg: &Config,
    db: &Arc<Mutex<Database>>,
    input: PingProviderModelInput,
) -> Result<ModelPingResult, NexusError> {
    let provider = input.provider.trim().to_ascii_lowercase();
    let http = build_probe_client(&provider)?;
    ping_provider_model_with_client(&http, cfg, db, input).await
}

pub(crate) async fn ping_provider_model_with_client(
    http: &reqwest::Client,
    cfg: &Config,
    db: &Arc<Mutex<Database>>,
    input: PingProviderModelInput,
) -> Result<ModelPingResult, NexusError> {
    let provider = input.provider.trim().to_ascii_lowercase();
    if !matches!(
        provider.as_str(),
        "openai" | "gemini" | "anthropic" | "ollama"
    ) {
        return Err(NexusError::from(format!(
            "Unsupported provider `{}`",
            truncate_redacted(&provider, 40)
        )));
    }

    if provider != "ollama" && cfg.config.privacy.is_local_only_enforced() {
        return Err(NexusError::LocalOnlyPolicyBlocked(
            "Cloud model ping blocked by Local-only mode".into(),
        ));
    }

    let model_id = normalize_and_validate_model_id(&provider, &input.model_id)?;

    let raw_base = input
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| cfg.config.provider_base_url(&provider))
        .ok_or_else(|| NexusError::from("Invalid provider endpoint"))?;
    let base_url = raw_base.trim_end_matches('/');

    if !crate::config::locality::permitted(base_url, provider == "ollama", false)
        || redact(base_url) != base_url
    {
        return if provider == "ollama" {
            Err(NexusError::LocalOnlyPolicyBlocked(
                "Ollama requires a loopback URL".into(),
            ))
        } else {
            Err(NexusError::from("Invalid provider endpoint"))
        };
    }

    let api_key: Option<String> = if provider == "ollama" {
        None
    } else if let Some(draft) = input
        .api_key_override
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        Some(draft.to_string())
    } else {
        cfg.resolve_api_key(&provider).map(|r| r.value)
    };

    if provider != "ollama" && api_key.is_none() {
        return Ok(error_result(
            model_id,
            input.capability,
            0,
            None,
            format!("No API key configured for {provider}"),
        ));
    }

    let started = Instant::now();
    let key = api_key.as_deref().unwrap_or_default();

    match input.capability {
        ModelCapability::Text => {
            probe_text(http, db, &provider, base_url, key, &model_id, started).await
        }
        ModelCapability::Embedding => {
            probe_embedding(http, db, &provider, base_url, key, &model_id, started).await
        }
        ModelCapability::Image => {
            probe_image_metadata(http, &provider, base_url, key, &model_id, started).await
        }
    }
}

async fn send_json_post(
    http: &reqwest::Client,
    url: Url,
    headers: &[(&'static str, String)],
    body: &Value,
) -> Result<(u16, String), String> {
    let req = headers
        .iter()
        .fold(http.post(url).json(body), |r, (k, v)| r.header(*k, v));
    let resp = req
        .send()
        .await
        .map_err(|err| truncate_redacted(&err.to_string(), ERROR_DETAIL_LIMIT))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    Ok((status, text))
}

async fn probe_text(
    http: &reqwest::Client,
    db: &Arc<Mutex<Database>>,
    provider: &str,
    base_url: &str,
    key: &str,
    model_id: &str,
    started: Instant,
) -> Result<ModelPingResult, NexusError> {
    let (status, text) = match provider {
        "openai" => {
            if crate::providers::openai::is_openai_decision_model(model_id) {
                let url = Url::parse(&format!("{base_url}/decisions"))
                    .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
                let headers = [("authorization", format!("Bearer {key}"))];
                let body = json!({
                    "model": model_id,
                    "input": "ping",
                    "questions": [{
                        "type": "predicate",
                        "name": "reachable",
                        "instructions": "Respond to health check."
                    }]
                });
                let (status, text) = match send_json_post(http, url, &headers, &body).await {
                    Ok(res) => res,
                    Err(msg) => {
                        return Ok(error_result(
                            model_id.to_string(),
                            ModelCapability::Text,
                            started.elapsed().as_millis() as u64,
                            None,
                            msg,
                        ));
                    }
                };
                let latency_ms = started.elapsed().as_millis() as u64;
                if !(200..300).contains(&status) {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        latency_ms,
                        Some(status),
                        extract_http_error_detail(status, &text),
                    ));
                }
                let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                let input_tokens = v["usage"]["input_tokens"].as_u64().unwrap_or(0);
                let output_tokens = v["usage"]["output_tokens"].as_u64().unwrap_or(0);
                record_ping_usage(db, provider, model_id, "ping", input_tokens, output_tokens);
                return Ok(ModelPingResult {
                    ok: true,
                    model_id: model_id.to_string(),
                    capability: "text".to_string(),
                    latency_ms,
                    probe_kind: "decision".to_string(),
                    http_status: Some(status),
                    detail: Some(format!("Decision API · {latency_ms} ms")),
                    input_tokens: Some(input_tokens),
                    output_tokens: Some(output_tokens),
                });
            }
            let url = Url::parse(&format!("{base_url}/chat/completions"))
                .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
            let headers = [("authorization", format!("Bearer {key}"))];
            let use_completion_cap = prefers_max_completion_tokens(model_id);
            let build_body = |use_new: bool| {
                if use_new {
                    json!({
                        "model": model_id,
                        "messages": [{"role": "user", "content": "ping"}],
                        "max_completion_tokens": 16,
                    })
                } else {
                    json!({
                        "model": model_id,
                        "messages": [{"role": "user", "content": "ping"}],
                        "max_tokens": 16,
                    })
                }
            };
            let first =
                send_json_post(http, url.clone(), &headers, &build_body(use_completion_cap)).await;
            match first {
                Ok((code, body)) if is_token_param_error(code, &body) => {
                    match send_json_post(http, url, &headers, &build_body(!use_completion_cap))
                        .await
                    {
                        Ok(res) => res,
                        Err(msg) => {
                            return Ok(error_result(
                                model_id.to_string(),
                                ModelCapability::Text,
                                started.elapsed().as_millis() as u64,
                                None,
                                msg,
                            ));
                        }
                    }
                }
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        "anthropic" => {
            let url = Url::parse(&format!("{base_url}/messages"))
                .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
            let headers = [
                ("x-api-key", key.to_string()),
                ("anthropic-version", ANTHROPIC_VERSION.to_string()),
            ];
            let body = json!({
                "model": model_id,
                "max_tokens": 8,
                "messages": [{"role": "user", "content": "ping"}],
            });
            match send_json_post(http, url, &headers, &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        "gemini" => {
            if crate::providers::gemini::is_gemini_decision_model(model_id) {
                let url = Url::parse(&format!("{base_url}/decisions"))
                    .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
                let headers = [("x-goog-api-key", key.to_string())];
                let body = json!({
                    "model": model_id,
                    "input": "ping",
                    "questions": {
                        "reachable": {
                            "type": "noul",
                            "instructions": "Respond to health check."
                        }
                    }
                });
                let (status, text) = match send_json_post(http, url, &headers, &body).await {
                    Ok(res) => res,
                    Err(msg) => {
                        return Ok(error_result(
                            model_id.to_string(),
                            ModelCapability::Text,
                            started.elapsed().as_millis() as u64,
                            None,
                            msg,
                        ));
                    }
                };
                let latency_ms = started.elapsed().as_millis() as u64;
                if !(200..300).contains(&status) {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        latency_ms,
                        Some(status),
                        extract_http_error_detail(status, &text),
                    ));
                }
                let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
                let input_tokens = v["usage"]["total_input_tokens"]
                    .as_u64()
                    .or_else(|| v["usage"]["prompt_tokens"].as_u64())
                    .or_else(|| v["usageMetadata"]["promptTokenCount"].as_u64())
                    .unwrap_or(0);
                record_ping_usage(db, provider, model_id, "ping", input_tokens, 0);
                return Ok(ModelPingResult {
                    ok: true,
                    model_id: model_id.to_string(),
                    capability: "text".to_string(),
                    latency_ms,
                    probe_kind: "decision".to_string(),
                    http_status: Some(status),
                    detail: Some(format!("Decision API · {latency_ms} ms")),
                    input_tokens: Some(input_tokens),
                    output_tokens: Some(0),
                });
            }
            let url = append_model_segment_url(base_url, &format!("{model_id}:generateContent"))?;
            let headers = [("x-goog-api-key", key.to_string())];
            let body = json!({
                "contents": [{"role": "user", "parts": [{"text": "ping"}]}],
                "generationConfig": {"maxOutputTokens": 8},
            });
            match send_json_post(http, url, &headers, &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        "ollama" => {
            let url = Url::parse(&format!("{base_url}/api/chat"))
                .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
            let body = json!({
                "model": model_id,
                "messages": [{"role": "user", "content": "ping"}],
                "stream": false,
                "options": {"num_predict": 8},
            });
            match send_json_post(http, url, &[], &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Text,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        _ => return Err(NexusError::from("Unsupported provider")),
    };

    let latency_ms = started.elapsed().as_millis() as u64;
    if !(200..300).contains(&status) {
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Text,
            latency_ms,
            Some(status),
            extract_http_error_detail(status, &text),
        ));
    }

    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let (input_tokens, output_tokens) = match provider {
        "openai" => (
            v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        ),
        "anthropic" => (
            v["usage"]["input_tokens"].as_u64().unwrap_or(0),
            v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        ),
        "gemini" => (
            v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        ),
        "ollama" => (
            v["prompt_eval_count"].as_u64().unwrap_or(0),
            v["eval_count"].as_u64().unwrap_or(0),
        ),
        _ => (0, 0),
    };

    record_ping_usage(db, provider, model_id, "ping", input_tokens, output_tokens);

    Ok(ModelPingResult {
        ok: true,
        model_id: model_id.to_string(),
        capability: "text".to_string(),
        latency_ms,
        probe_kind: "chat".to_string(),
        http_status: Some(status),
        detail: Some(format!("OK · {latency_ms} ms")),
        input_tokens: Some(input_tokens),
        output_tokens: Some(output_tokens),
    })
}

async fn probe_embedding(
    http: &reqwest::Client,
    db: &Arc<Mutex<Database>>,
    provider: &str,
    base_url: &str,
    key: &str,
    model_id: &str,
    started: Instant,
) -> Result<ModelPingResult, NexusError> {
    if provider == "anthropic" {
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Embedding,
            0,
            None,
            "Embeddings not supported by Anthropic",
        ));
    }

    let (status, text) = match provider {
        "openai" => {
            let url = Url::parse(&format!("{base_url}/embeddings"))
                .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
            let headers = [("authorization", format!("Bearer {key}"))];
            let body = json!({ "model": model_id, "input": "ping" });
            match send_json_post(http, url, &headers, &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Embedding,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        "gemini" => {
            let url = append_model_segment_url(base_url, &format!("{model_id}:embedContent"))?;
            let headers = [("x-goog-api-key", key.to_string())];
            let body = json!({
                "model": format!("models/{model_id}"),
                "content": { "parts": [{ "text": "ping" }] },
            });
            match send_json_post(http, url, &headers, &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Embedding,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        "ollama" => {
            let url = Url::parse(&format!("{base_url}/api/embeddings"))
                .map_err(|_| NexusError::from("Invalid provider endpoint"))?;
            let body = json!({ "model": model_id, "prompt": "ping" });
            match send_json_post(http, url, &[], &body).await {
                Ok(res) => res,
                Err(msg) => {
                    return Ok(error_result(
                        model_id.to_string(),
                        ModelCapability::Embedding,
                        started.elapsed().as_millis() as u64,
                        None,
                        msg,
                    ));
                }
            }
        }
        _ => return Err(NexusError::from("Unsupported provider")),
    };

    let latency_ms = started.elapsed().as_millis() as u64;
    if !(200..300).contains(&status) {
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Embedding,
            latency_ms,
            Some(status),
            extract_http_error_detail(status, &text),
        ));
    }

    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let dim = match provider {
        "openai" => v["data"][0]["embedding"].as_array().map(Vec::len),
        "gemini" => v["embedding"]["values"]
            .as_array()
            .or_else(|| v["embeddings"][0]["values"].as_array())
            .map(Vec::len),
        "ollama" => v["embedding"]
            .as_array()
            .or_else(|| {
                v["embeddings"]
                    .as_array()
                    .and_then(|e| e.first()?.as_array())
            })
            .map(Vec::len),
        _ => None,
    };
    let Some(dim) = dim.filter(|n| *n > 0) else {
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Embedding,
            latency_ms,
            Some(status),
            "Missing embedding vector in response",
        ));
    };

    let input_tokens = match provider {
        "openai" => v["usage"]["prompt_tokens"]
            .as_u64()
            .or_else(|| v["usage"]["total_tokens"].as_u64())
            .unwrap_or(1),
        "gemini" => v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(1),
        "ollama" => v["prompt_eval_count"].as_u64().unwrap_or(0),
        _ => 0,
    };

    record_ping_usage(db, provider, model_id, "embedding", input_tokens, 0);

    Ok(ModelPingResult {
        ok: true,
        model_id: model_id.to_string(),
        capability: "embedding".to_string(),
        latency_ms,
        probe_kind: "embedding".to_string(),
        http_status: Some(status),
        detail: Some(format!("{dim} dim")),
        input_tokens: Some(input_tokens),
        output_tokens: Some(0),
    })
}

async fn probe_image_metadata(
    http: &reqwest::Client,
    provider: &str,
    base_url: &str,
    key: &str,
    model_id: &str,
    started: Instant,
) -> Result<ModelPingResult, NexusError> {
    if !matches!(provider, "openai" | "gemini") {
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Image,
            0,
            None,
            format!(
                "Image generation not supported by {}",
                provider_label(provider)
            ),
        ));
    }

    let url = append_model_segment_url(base_url, model_id)?;
    let req = match provider {
        "openai" => http
            .get(url)
            .header("authorization", format!("Bearer {key}")),
        "gemini" => http.get(url).header("x-goog-api-key", key),
        _ => return Err(NexusError::from("Unsupported provider")),
    };

    let resp = match req.send().await {
        Ok(r) => r,
        Err(err) => {
            return Ok(error_result(
                model_id.to_string(),
                ModelCapability::Image,
                started.elapsed().as_millis() as u64,
                None,
                err.to_string(),
            ));
        }
    };

    let latency_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let body = resp.text().await.unwrap_or_default();
        return Ok(error_result(
            model_id.to_string(),
            ModelCapability::Image,
            latency_ms,
            Some(status),
            extract_http_error_detail(status, &body),
        ));
    }

    Ok(ModelPingResult {
        ok: true,
        model_id: model_id.to_string(),
        capability: "image".to_string(),
        latency_ms,
        probe_kind: "metadata".to_string(),
        http_status: Some(status),
        detail: Some("Reachable (metadata · $0)".into()),
        input_tokens: None,
        output_tokens: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AuthStore, NexusConfig, NexusPaths, ProviderConfig};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn make_cfg(
        dir: &tempfile::TempDir,
        provider: &str,
        base_url: String,
        api_key: Option<&str>,
        local_only: bool,
    ) -> Config {
        let mut config = NexusConfig::default();
        config.privacy.local_only_requests = local_only;
        config.providers.insert(
            provider.to_string(),
            ProviderConfig {
                base_url: Some(base_url),
                enabled: Some(true),
                ..Default::default()
            },
        );
        let mut auth = AuthStore::default();
        if let Some(k) = api_key {
            auth.set_api_key(provider, k);
        }
        Config {
            paths: NexusPaths::from_root(dir.path()),
            config,
            auth,
        }
    }

    fn mem_db() -> Arc<Mutex<Database>> {
        Arc::new(Mutex::new(Database::open_in_memory().unwrap()))
    }

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
    }

    #[tokio::test]
    async fn text_embedding_image_pings_and_secret_redaction() {
        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let db = mem_db();
        let http = test_http();
        let secret_key = "sk-proj-TestSecretKey123456789";
        let cfg = make_cfg(&dir, "openai", server.uri(), Some(secret_key), false);

        // 1. OpenAI text ping with max_completion_tokens -> max_tokens 400 fallback
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(400).set_body_json(
                json!({"error": {"message": "Unsupported parameter: 'max_completion_tokens'"}}),
            ))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{"message": {"content": "pong"}}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 2}
            })))
            .mount(&server)
            .await;

        let text_res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "openai/gpt-5-mini".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(text_res.ok, "{text_res:?}");
        assert_eq!(text_res.model_id, "gpt-5-mini");
        assert_eq!(text_res.probe_kind, "chat");
        assert_eq!(text_res.input_tokens, Some(5));
        assert_eq!(text_res.output_tokens, Some(2));
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 2);
        let b1: Value = serde_json::from_slice(&reqs[0].body).unwrap();
        let b2: Value = serde_json::from_slice(&reqs[1].body).unwrap();
        assert_eq!(b1["max_completion_tokens"], 16);
        assert_eq!(b2["max_tokens"], 16);

        // 2. OpenAI embedding ping reports dimension and logs usage
        Mock::given(method("POST"))
            .and(path("/embeddings"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"embedding": [0.1, 0.2, 0.3, 0.4]}],
                "usage": {"prompt_tokens": 3}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let embed_res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "text-embedding-3-small".into(),
                capability: ModelCapability::Embedding,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(embed_res.ok, "{embed_res:?}");
        assert_eq!(embed_res.probe_kind, "embedding");
        assert_eq!(embed_res.detail.as_deref(), Some("4 dim"));
        assert_eq!(embed_res.input_tokens, Some(3));

        // 3. Image ping uses zero-cost GET /models/{id} and records NO usage row
        Mock::given(method("GET"))
            .and(path("/models/gpt-image-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "gpt-image-1"})))
            .expect(1)
            .mount(&server)
            .await;

        let img_res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "gpt-image-1".into(),
                capability: ModelCapability::Image,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(img_res.ok, "{img_res:?}");
        assert_eq!(img_res.probe_kind, "metadata");
        assert_eq!(img_res.detail.as_deref(), Some("Reachable (metadata · $0)"));
        assert_eq!(img_res.input_tokens, None);

        // Verify SQLite api_usage recorded ONLY text + embedding (2 rows, not image)
        let usage_rows = db.lock().unwrap().recent_usage(10).unwrap();
        assert_eq!(usage_rows.len(), 2);
        assert!(
            usage_rows
                .iter()
                .any(|r| r.kind == "embedding" && r.input_tokens == 3)
        );
        assert!(
            usage_rows
                .iter()
                .any(|r| r.kind == "ping" && r.input_tokens == 5 && r.output_tokens == 2)
        );

        // 4. Error redaction hides leaked secret keys
        server.reset().await;
        Mock::given(method("GET"))
            .and(path("/models/bad-img"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_json(json!({"error": {"message": format!("bad key {secret_key}")}})),
            )
            .mount(&server)
            .await;

        let err_res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "bad-img".into(),
                capability: ModelCapability::Image,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(!err_res.ok);
        assert_eq!(err_res.http_status, Some(401));
        let detail = err_res.detail.unwrap();
        assert!(!detail.contains(secret_key), "{detail}");
        assert!(detail.contains("[REDACTED]"), "{detail}");
    }

    #[tokio::test]
    async fn rejects_traversal_and_invalid_model_ids() {
        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let db = mem_db();
        let cfg = make_cfg(
            &dir,
            "openai",
            server.uri(),
            Some("sk-test-1234567890"),
            false,
        );

        for bad_id in [
            "",
            "   ",
            "../secret",
            "a/b",
            "gpt\n4o",
            "gpt 4o",
            "foo%2fbar",
            "foo%2ebar",
        ] {
            let err = ping_provider_model(
                &cfg,
                &db,
                PingProviderModelInput {
                    provider: "openai".into(),
                    model_id: bad_id.into(),
                    capability: ModelCapability::Text,
                    base_url: None,
                    api_key_override: None,
                },
            )
            .await
            .unwrap_err();
            assert!(
                err.to_string().contains("Invalid model ID"),
                "expected invalid model error for {bad_id:?}, got {err}"
            );
        }
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn local_only_blocks_cloud_and_ollama_blocks_external_and_redirects() {
        let cloud_server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&cloud_server)
            .await;

        let dir = tempfile::TempDir::new().unwrap();
        let db = mem_db();
        let cloud_cfg = make_cfg(
            &dir,
            "openai",
            cloud_server.uri(),
            Some("sk-test-1234567890"),
            true,
        );

        let err = ping_provider_model(
            &cloud_cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "gpt-4o-mini".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap_err();
        assert!(
            matches!(err, NexusError::LocalOnlyPolicyBlocked(_)),
            "expected LocalOnlyPolicyBlocked, got {err:?}"
        );
        assert!(cloud_server.received_requests().await.unwrap().is_empty());

        // Non-loopback Ollama endpoint rejected
        let ollama_cfg = make_cfg(&dir, "ollama", "https://example.org".into(), None, false);
        let err = ping_provider_model(
            &ollama_cfg,
            &db,
            PingProviderModelInput {
                provider: "ollama".into(),
                model_id: "llama3.2".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(err, NexusError::LocalOnlyPolicyBlocked(_)));

        // Ollama loopback redirecting to external host is refused
        let redirect_server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(
                ResponseTemplate::new(302).insert_header("Location", "https://example.org/steal"),
            )
            .mount(&redirect_server)
            .await;
        let local_cfg = make_cfg(&dir, "ollama", redirect_server.uri(), None, false);
        let res = ping_provider_model(
            &local_cfg,
            &db,
            PingProviderModelInput {
                provider: "ollama".into(),
                model_id: "llama3.2".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(!res.ok);
        assert!(res.detail.is_some());
    }

    #[tokio::test]
    async fn gemini_decision_model_pings_decisions_endpoint_and_logs_usage() {
        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let db = mem_db();
        let http = test_http();
        let cfg = make_cfg(
            &dir,
            "gemini",
            server.uri(),
            Some("AIzaTestKey123456"),
            false,
        );

        Mock::given(method("POST"))
            .and(path("/decisions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "answers": {
                    "reachable": { "type": "noul", "noul": 0.99 }
                },
                "usage": { "prompt_tokens": 12, "output_tokens": 0 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "gemini".into(),
                model_id: "gemini/gemini-decision-2".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(res.ok, "{res:?}");
        assert_eq!(res.probe_kind, "decision");
        assert_eq!(res.model_id, "gemini-decision-2");
        assert_eq!(res.input_tokens, Some(12));
        assert_eq!(res.output_tokens, Some(0));

        let usage_rows = db.lock().unwrap().recent_usage(5).unwrap();
        assert_eq!(usage_rows.len(), 1);
        assert_eq!(usage_rows[0].model, "gemini/gemini-decision-2");
        assert_eq!(usage_rows[0].input_tokens, 12);
        assert_eq!(usage_rows[0].output_tokens, 0);
    }

    #[tokio::test]
    async fn openai_gpt_6_luna_pings_decisions_endpoint_and_logs_usage() {
        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let db = mem_db();
        let http = test_http();
        let cfg = make_cfg(
            &dir,
            "openai",
            server.uri(),
            Some("sk-proj-TestLuna123456"),
            false,
        );

        Mock::given(method("POST"))
            .and(path("/decisions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "model": "gpt-6-luna",
                "answers": [
                    { "type": "predicate", "name": "reachable", "probability": 0.99 }
                ],
                "usage": { "input_tokens": 18, "output_tokens": 0, "total_tokens": 18 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let res = ping_provider_model_with_client(
            &http,
            &cfg,
            &db,
            PingProviderModelInput {
                provider: "openai".into(),
                model_id: "openai/gpt-6-luna".into(),
                capability: ModelCapability::Text,
                base_url: None,
                api_key_override: None,
            },
        )
        .await
        .unwrap();
        assert!(res.ok, "{res:?}");
        assert_eq!(res.probe_kind, "decision");
        assert_eq!(res.model_id, "gpt-6-luna");
        assert_eq!(res.input_tokens, Some(18));
        assert_eq!(res.output_tokens, Some(0));

        let usage_rows = db.lock().unwrap().recent_usage(5).unwrap();
        assert_eq!(usage_rows.len(), 1);
        assert_eq!(usage_rows[0].model, "openai/gpt-6-luna");
        assert_eq!(usage_rows[0].input_tokens, 18);
        assert_eq!(usage_rows[0].output_tokens, 0);
    }
}
