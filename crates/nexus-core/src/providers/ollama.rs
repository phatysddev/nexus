//! Ollama local LLM provider client (`/api/tags`, `/api/chat`, `/api/embeddings`).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{router::StructuredOptions, *};
use crate::config::{Config, DEFAULT_OLLAMA_BASE_URL};
use crate::redact::redact;

pub(super) struct Ollama<'a>(pub &'a Router);

impl ChatProvider for Ollama<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0
            .ollama_chat(model, messages, None, StructuredOptions::default())
            .await
    }
}

/// Discovered model entry returned by Ollama `/api/tags`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaModelInfo {
    /// Raw model tag from Ollama (e.g. `llama3.2:latest`).
    pub name: String,
    /// Normalized NEXUS model ID (`ollama/<name>`).
    pub model_id: String,
    pub size_bytes: Option<u64>,
    pub modified_at: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization_level: Option<String>,
    pub family: Option<String>,
}

/// Result of querying Ollama `/api/tags` for installed local models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaModelsResult {
    pub available: bool,
    pub base_url: String,
    pub models: Vec<OllamaModelInfo>,
    pub message: String,
}

fn ollama_base_url_from_config(cfg: &Config) -> String {
    cfg.config
        .provider_base_url("ollama")
        .unwrap_or(DEFAULT_OLLAMA_BASE_URL)
        .trim_end_matches('/')
        .to_string()
}

fn ollama_enabled_in_config(cfg: &Config) -> bool {
    cfg.config
        .providers
        .get("ollama")
        .map(|p| p.is_enabled())
        .unwrap_or(true)
}

/// Discovers installed local Ollama models via `GET /api/tags`.
pub async fn list_ollama_models(cfg: &Config) -> OllamaModelsResult {
    let base_url = ollama_base_url_from_config(cfg);
    if !ollama_enabled_in_config(cfg) {
        return OllamaModelsResult {
            available: false,
            base_url,
            models: Vec::new(),
            message: "Ollama is disabled in configuration.".to_string(),
        };
    }

    let blocked = || OllamaModelsResult {
        available: false,
        base_url: String::new(),
        models: Vec::new(),
        message: "Ollama requires a protected loopback endpoint".into(),
    };
    if !crate::config::locality::permitted(&base_url, true, false) {
        return blocked();
    }
    let Ok(http) = crate::config::locality::client()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return blocked();
    };
    let url = format!("{base_url}/api/tags");
    let limit = cfg.config.runtime.error_body_limit;
    let resp = match http.get(&url).send().await {
        Ok(r) => r,
        Err(err) => {
            let msg: String = redact(&err.to_string()).chars().take(limit).collect();
            return OllamaModelsResult {
                available: false,
                base_url,
                models: Vec::new(),
                message: format!("Ollama unreachable: {msg}"),
            };
        }
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let cleaned: String = redact(&body).chars().take(limit).collect();
        return OllamaModelsResult {
            available: false,
            base_url,
            models: Vec::new(),
            message: if cleaned.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                format!("HTTP {}: {cleaned}", status.as_u16())
            },
        };
    }

    let payload: Value = match resp.json().await {
        Ok(v) => v,
        Err(err) => {
            return OllamaModelsResult {
                available: false,
                base_url,
                models: Vec::new(),
                message: format!("Invalid /api/tags JSON: {}", redact(&err.to_string())),
            };
        }
    };

    let models = payload["models"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = item["name"]
                        .as_str()
                        .or_else(|| item["model"].as_str())?
                        .trim();
                    if name.is_empty() {
                        return None;
                    }
                    let details = &item["details"];
                    Some(OllamaModelInfo {
                        name: name.to_string(),
                        model_id: format!("ollama/{name}"),
                        size_bytes: item["size"].as_u64(),
                        modified_at: item["modified_at"].as_str().map(str::to_string),
                        parameter_size: details["parameter_size"].as_str().map(str::to_string),
                        quantization_level: details["quantization_level"]
                            .as_str()
                            .map(str::to_string),
                        family: details["family"].as_str().map(str::to_string),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let count = models.len();
    OllamaModelsResult {
        available: true,
        base_url,
        models,
        message: if count == 0 {
            "Ollama reachable (no models installed yet)".to_string()
        } else {
            format!("Connected ({count} local model(s) installed)")
        },
    }
}

fn ollama_usage(v: &Value) -> Usage {
    Usage {
        input_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0),
        cached_tokens: 0,
        output_tokens: v["eval_count"].as_u64().unwrap_or(0),
    }
}

pub(crate) fn build_ollama_messages(
    messages: &[ChatMessage],
    images: &[ReferenceImageInput],
) -> Vec<Value> {
    use base64::Engine as _;
    let last_user_idx = if images.is_empty() {
        None
    } else {
        messages.iter().rposition(|m| m.role == Role::User)
    };
    messages
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            let mut obj = json!({ "role": m.role, "content": m.content });
            if Some(idx) == last_user_idx {
                let encoded: Vec<String> = images
                    .iter()
                    .map(|image| base64::engine::general_purpose::STANDARD.encode(&image.bytes))
                    .collect();
                obj["images"] = json!(encoded);
            }
            obj
        })
        .collect()
}

fn ollama_chat_messages(messages: &[ChatMessage], images: &[ReferenceImageInput]) -> Vec<Value> {
    build_ollama_messages(messages, images)
}

impl Router {
    fn ensure_ollama_enabled(&self, model: &ModelRef) -> Result<(), RouterError> {
        if model.provider != "ollama" {
            return Err(Self::invalid(model, "Expected an Ollama model"));
        }
        let enabled = self
            .config
            .providers
            .get("ollama")
            .map(|p| p.is_enabled())
            .unwrap_or(true);
        if !enabled {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Ollama provider is disabled in configuration.".to_string(),
            ));
        }
        Ok(())
    }

    /// Check the installed model before sending any prompt data to the daemon.
    pub(super) async fn verify_local_ollama(&self, model: &ModelRef) -> Result<(), RouterError> {
        self.ensure_ollama_enabled(model)?;
        let base = self.base_url("ollama")?;
        if base.contains(['?', '#']) {
            return Err(Self::invalid(model, "Invalid Ollama endpoint"));
        }
        let info = self
            .post_json_headers(
                model,
                format!("{base}/api/show"),
                &[],
                &json!({"model": model.model}),
            )
            .await?;
        let has_backing_model = info["details"]["family"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
            || info["model_info"]["general.architecture"]
                .as_str()
                .is_some_and(|s| !s.is_empty());
        if !has_backing_model
            || ["remote_host", "remote_model"]
                .iter()
                .any(|field| !info[*field].is_null() && info[*field].as_str() != Some(""))
        {
            return Err(Self::invalid(
                model,
                "Expected an installed local Ollama model",
            ));
        }
        Ok(())
    }

    pub(crate) async fn ollama_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        self.ollama_chat_with_images(model, messages, &[], schema, opts)
            .await
    }

    pub(crate) async fn ollama_chat_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        self.ensure_ollama_enabled(model)?;
        let mut body = json!({
            "model": model.model,
            "messages": ollama_chat_messages(messages, images),
            "stream": false,
        });
        if let Some(schema) = schema {
            body["format"] = schema.clone();
        }
        if opts.disable_thinking {
            body["think"] = json!(false);
        }
        let mut options = serde_json::Map::new();
        if let Some(temp) = opts.temperature {
            options.insert("temperature".into(), json!(temp));
        }
        if let Some(max_tokens) = self.completion_options(opts, schema.is_some()).max_tokens {
            options.insert("num_predict".into(), json!(max_tokens));
        }
        if !options.is_empty() {
            body["options"] = Value::Object(options);
        }
        let url = format!("{}/api/chat", self.base_url("ollama")?);
        let v = self.post_json_headers(model, url, &[], &body).await?;
        let content = v["message"]["content"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing message.content"))?
            .to_string();
        Ok((content, ollama_usage(&v)))
    }

    /// Streams NDJSON chunks from Ollama `/api/chat` (`stream: true`), invoking `on_delta` per token.
    pub async fn ollama_chat_stream(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        self.ollama_chat_stream_with_images(model, messages, &[], on_delta)
            .await
    }

    pub(super) async fn ollama_chat_stream_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        mut on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        self.ensure_ollama_enabled(model)?;
        let body = json!({
            "model": model.model,
            "messages": ollama_chat_messages(messages, images),
            "stream": true,
            "options": { "num_predict": self.max_output_tokens() },
        });
        let url = format!("{}/api/chat", self.base_url("ollama")?);
        let resp = self.post_stream_headers(model, url, &[], &body).await?;

        let v = super::stream::read(model, resp, &mut on_delta).await?;
        let usage = ollama_usage(&v);
        let content = v["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        Ok((content, usage))
    }

    pub(crate) async fn ollama_tool_turn(
        &self,
        model: &ModelRef,
        messages: &[Value],
        tools: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        self.ensure_ollama_enabled(model)?;
        let mut body = json!({
            "model": model.model,
            "messages": messages,
            "stream": false,
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        body["options"] = json!({ "num_predict": self.max_output_tokens() });
        if let Some(temp) = temperature {
            body["options"]["temperature"] = json!(temp);
        }
        let url = format!("{}/api/chat", self.base_url("ollama")?);
        let v = self.tool_response(model, url, &[], &body).await?;
        let usage = ollama_usage(&v);
        let msg = &v["message"];
        if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array)
            && !tool_calls.is_empty()
        {
            let mut parsed = Vec::with_capacity(tool_calls.len());
            for (idx, tc) in tool_calls.iter().enumerate() {
                let fn_name = tc["function"]["name"]
                    .as_str()
                    .ok_or_else(|| Self::invalid(model, "missing tool_calls[].function.name"))?
                    .to_string();
                let args = super::stream::arguments(model, tc["function"].get("arguments"))?;
                let id = tc["id"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("ollama_call_{idx}"));
                parsed.push(ToolCall {
                    id,
                    name: fn_name,
                    args,
                });
            }
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: msg.clone(),
                calls: parsed,
                usage,
            });
        }

        let content = msg["content"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing message.content"))?
            .to_string();
        Ok(ToolTurnOutcome::Text(content, usage))
    }

    /// Generates an embedding vector using Ollama `/api/embeddings` (prepares for Round 2 `sqlite-vec`).
    pub async fn ollama_embed(
        &self,
        model: &ModelRef,
        prompt: &str,
    ) -> Result<Vec<f32>, RouterError> {
        self.ensure_ollama_enabled(model)?;
        let body = json!({
            "model": model.model,
            "prompt": prompt,
        });
        let url = format!("{}/api/embeddings", self.base_url("ollama")?);
        let v = self.post_json_headers(model, url, &[], &body).await?;
        let arr = v["embedding"]
            .as_array()
            .or_else(|| {
                v["embeddings"]
                    .as_array()
                    .and_then(|e| e.first()?.as_array())
            })
            .ok_or_else(|| Self::invalid(model, "missing embedding vector in Ollama response"))?;
        let vec = arr
            .iter()
            .map(|n| {
                n.as_f64()
                    .map(|f| f as f32)
                    .ok_or_else(|| Self::invalid(model, "non-numeric embedding value"))
            })
            .collect::<Result<Vec<f32>, _>>()?;
        Ok(vec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AuthStore, NexusConfig, NexusPaths, ProviderConfig};
    use crate::db::Database;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use wiremock::matchers::{body_partial_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    #[tokio::test]
    async fn ollama_discovers_local_models_via_api_tags() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "models": [
                    {
                        "name": "llama3.2:latest",
                        "size": 2019393189u64,
                        "modified_at": "2026-12-18T10:00:00Z",
                        "details": {
                            "parameter_size": "3.2B",
                            "quantization_level": "Q4_K_M",
                            "family": "llama"
                        }
                    },
                    {
                        "name": "nomic-embed-text:latest",
                        "size": 274302450u64,
                        "details": { "family": "nomic-bert" }
                    }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let dir = tempfile::TempDir::new().unwrap();
        let mut config = NexusConfig::default();
        config.providers.insert(
            "ollama".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                enabled: Some(true),
                ..Default::default()
            },
        );
        let cfg = Config {
            paths: NexusPaths::from_root(dir.path()),
            config,
            auth: AuthStore::default(),
        };

        let res = list_ollama_models(&cfg).await;
        assert!(res.available, "{res:?}");
        assert_eq!(res.models.len(), 2);
        assert_eq!(res.models[0].model_id, "ollama/llama3.2:latest");
        assert_eq!(res.models[0].parameter_size.as_deref(), Some("3.2B"));
        assert_eq!(res.models[1].model_id, "ollama/nomic-embed-text:latest");
    }

    #[tokio::test]
    async fn ollama_chat_stream_tool_and_embed_work_with_zero_cost() {
        let server = MockServer::start().await;
        let mut config = NexusConfig::default();
        config.providers.insert(
            "ollama".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                enabled: Some(true),
                ..Default::default()
            },
        );
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, BTreeMap::new(), db.clone());

        // 1. Non-streaming chat via Router::chat
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .and(body_partial_json(
                json!({ "model": "llama3.2", "stream": false }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": { "role": "assistant", "content": "local reply" },
                "prompt_eval_count": 42,
                "eval_count": 15,
                "done": true
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut req = ChatRequest::new(Tier::Primary, vec![ChatMessage::user("hi")]);
        req.model = Some("ollama/llama3.2".into());
        let resp = router.chat(req).await.unwrap();
        assert_eq!(resp.content, "local reply");
        assert_eq!(resp.model, "ollama/llama3.2");
        assert_eq!(resp.cost_usd, 0.0);
        assert_eq!(resp.usage.input_tokens, 42);
        assert_eq!(resp.usage.output_tokens, 15);

        // 2. NDJSON streaming chat
        server.reset().await;
        let ndjson = concat!(
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Hello \"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"world!\"},\"done\":true,\"prompt_eval_count\":10,\"eval_count\":5}\n"
        );
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .and(body_partial_json(json!({ "stream": true })))
            .respond_with(ResponseTemplate::new(200).set_body_string(ndjson))
            .expect(1)
            .mount(&server)
            .await;

        let mut deltas = Vec::new();
        let model_ref = ModelRef::parse("ollama/llama3.2").unwrap();
        let (streamed, stream_usage) = router
            .ollama_chat_stream(&model_ref, &[ChatMessage::user("hi")], |d| {
                deltas.push(d.to_string())
            })
            .await
            .unwrap();
        assert_eq!(streamed, "Hello world!");
        assert_eq!(deltas, vec!["Hello ", "world!"]);
        assert_eq!(stream_usage.input_tokens, 10);
        assert_eq!(stream_usage.output_tokens, 5);

        // 3. Tool call parsing
        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "function": {
                            "name": "gmail__search_messages",
                            "arguments": { "query": "receipt" }
                        }
                    }]
                },
                "prompt_eval_count": 20,
                "eval_count": 8
            })))
            .expect(1)
            .mount(&server)
            .await;

        let turn = router
            .ollama_tool_turn(
                &model_ref,
                &[json!({ "role": "user", "content": "search" })],
                &[json!({ "type": "function" })],
                Some(0.2),
            )
            .await
            .unwrap();
        match turn {
            ToolTurnOutcome::ToolCalls { calls, .. } => {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].name, "gmail__search_messages");
                assert_eq!(calls[0].args["query"], "receipt");
            }
            ToolTurnOutcome::Text(_, _) => panic!("expected tool calls"),
        }

        // 4. Embeddings
        Mock::given(method("POST"))
            .and(path("/api/embeddings"))
            .and(body_partial_json(
                json!({ "model": "nomic-embed-text", "prompt": "nexus brain" }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "embedding": [0.125, -0.5, 0.75]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let embed_model = ModelRef::parse("ollama/nomic-embed-text").unwrap();
        let vec = router
            .ollama_embed(&embed_model, "nexus brain")
            .await
            .unwrap();
        assert_eq!(vec, vec![0.125, -0.5, 0.75]);
    }

    #[test]
    fn ollama_multimodal_messages_attach_raw_base64_images_array() {
        use base64::Engine as _;
        let msgs = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("first"),
            ChatMessage::assistant("reply"),
            ChatMessage::user("มีนะใน genai"),
        ];
        let raw = b"png-data-for-ollama".to_vec();
        let images = vec![ReferenceImageInput {
            bytes: raw.clone(),
            mime_type: "image/png".into(),
            filename: "shot.png".into(),
        }];
        let built = build_ollama_messages(&msgs, &images);
        assert_eq!(built.len(), 4);
        assert!(built[1].get("images").is_none());
        let arr = built[3]["images"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        let encoded = arr[0].as_str().unwrap();
        assert!(!encoded.starts_with("data:"));
        assert_eq!(
            encoded,
            base64::engine::general_purpose::STANDARD.encode(&raw)
        );
    }
}
