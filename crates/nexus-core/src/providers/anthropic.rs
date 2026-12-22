//! Anthropic Messages API client (`/v1/messages`, streaming + tool use).

use serde_json::{Value, json};

use super::{router::StructuredOptions, *};
use crate::redact::redact;

pub(crate) const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_ANTHROPIC_MAX_TOKENS: u32 = 4096;

pub(super) struct Anthropic<'a>(pub &'a Router);

impl ChatProvider for Anthropic<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0
            .anthropic_chat(model, messages, None, StructuredOptions::default())
            .await
    }
}

fn split_system_and_messages(messages: &[ChatMessage]) -> (Option<String>, Vec<Value>) {
    let system_parts: Vec<&str> = messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content.as_str())
        .collect();
    let system = (!system_parts.is_empty()).then(|| system_parts.join("\n\n"));

    let converted = messages
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| {
            let role = if m.role == Role::Assistant {
                "assistant"
            } else {
                "user"
            };
            json!({ "role": role, "content": m.content })
        })
        .collect();
    (system, converted)
}

fn parse_anthropic_usage(v: &Value) -> Usage {
    Usage {
        input_tokens: v["input_tokens"].as_u64().unwrap_or(0),
        cached_tokens: v["cache_read_input_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["output_tokens"].as_u64().unwrap_or(0),
    }
}

impl Router {
    fn anthropic_headers(&self) -> Result<[(&'static str, String); 2], RouterError> {
        Ok([
            ("x-api-key", self.key("anthropic")?.to_string()),
            ("anthropic-version", ANTHROPIC_VERSION.to_string()),
        ])
    }

    pub(crate) async fn anthropic_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        let (system, conv) = split_system_and_messages(messages);
        let mut body = json!({
            "model": model.model,
            "max_tokens": opts.max_tokens.unwrap_or(DEFAULT_ANTHROPIC_MAX_TOKENS),
            "messages": conv,
        });
        if let Some(temp) = opts.temperature {
            body["temperature"] = json!(temp);
        }
        if let Some(schema) = schema {
            body["output_config"] = json!({"format": {"type": "json_schema", "schema": schema}});
        }
        if let Some(sys) = system {
            body["system"] = Value::String(sys);
        }
        let url = format!("{}/messages", self.base_url("anthropic")?);
        let headers = self.anthropic_headers()?;
        let v = self.post_json_headers(model, url, &headers, &body).await?;
        let blocks = v["content"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing content array"))?;
        let text: String = blocks
            .iter()
            .filter(|b| b["type"].as_str() == Some("text"))
            .filter_map(|b| b["text"].as_str())
            .collect();
        if text.is_empty() && blocks.is_empty() {
            return Err(Self::invalid(model, "empty content array"));
        }
        Ok((text, parse_anthropic_usage(&v["usage"])))
    }

    /// Streams SSE chunks from Anthropic `/v1/messages` (`stream: true`).
    pub async fn anthropic_chat_stream(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        mut on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        let (system, conv) = split_system_and_messages(messages);
        let mut body = json!({
            "model": model.model,
            "max_tokens": DEFAULT_ANTHROPIC_MAX_TOKENS,
            "messages": conv,
            "stream": true,
        });
        if let Some(sys) = system {
            body["system"] = Value::String(sys);
        }
        let url = format!("{}/messages", self.base_url("anthropic")?);
        let headers = self.anthropic_headers()?;
        let mut resp = self
            .post_stream_headers(model, url, &headers, &body)
            .await?;

        let mut buffer = String::new();
        let mut full_text = String::new();
        let mut usage = Usage::default();
        let limit = self.config.runtime.error_body_limit;

        while let Some(chunk) = resp.chunk().await.map_err(|e| RouterError::Network {
            model: model.to_string(),
            message: redact(&e.to_string()).chars().take(limit).collect(),
        })? {
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                match val["type"].as_str() {
                    Some("message_start") => {
                        let u = &val["message"]["usage"];
                        if let Some(inp) = u["input_tokens"].as_u64() {
                            usage.input_tokens = inp;
                        }
                        if let Some(cached) = u["cache_read_input_tokens"].as_u64() {
                            usage.cached_tokens = cached;
                        }
                    }
                    Some("content_block_delta") => {
                        if val["delta"]["type"].as_str() == Some("text_delta")
                            && let Some(delta) = val["delta"]["text"].as_str()
                            && !delta.is_empty()
                        {
                            full_text.push_str(delta);
                            on_delta(delta);
                        }
                    }
                    Some("message_delta") => {
                        if let Some(out) = val["usage"]["output_tokens"].as_u64() {
                            usage.output_tokens = out;
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok((full_text, usage))
    }

    pub(crate) async fn anthropic_tool_turn(
        &self,
        model: &ModelRef,
        system: &[String],
        messages: &[Value],
        tools: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        let mut body = json!({
            "model": model.model,
            "max_tokens": DEFAULT_ANTHROPIC_MAX_TOKENS,
            "messages": messages,
        });
        if !system.is_empty() {
            body["system"] = Value::String(system.join("\n\n"));
        }
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        if let Some(temp) = temperature {
            body["temperature"] = json!(temp);
        }
        let url = format!("{}/messages", self.base_url("anthropic")?);
        let headers = self.anthropic_headers()?;
        let v = self.post_json_headers(model, url, &headers, &body).await?;
        let usage = parse_anthropic_usage(&v["usage"]);
        let blocks = v["content"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing content array"))?;

        let tool_calls: Vec<ToolCall> = blocks
            .iter()
            .enumerate()
            .filter_map(|(idx, block)| {
                if block["type"].as_str() != Some("tool_use") {
                    return None;
                }
                let name = block["name"].as_str()?.to_string();
                let id = block["id"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("anthropic_call_{idx}"));
                let args = block.get("input").cloned().unwrap_or_else(|| json!({}));
                Some(ToolCall { id, name, args })
            })
            .collect();

        if !tool_calls.is_empty() {
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: json!({
                    "role": "assistant",
                    "content": blocks,
                }),
                calls: tool_calls,
                usage,
            });
        }

        let text: String = blocks
            .iter()
            .filter(|b| b["type"].as_str() == Some("text"))
            .filter_map(|b| b["text"].as_str())
            .collect();
        Ok(ToolTurnOutcome::Text(text, usage))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{NexusConfig, ProviderConfig};
    use crate::db::Database;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use wiremock::matchers::{body_partial_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ANTHROPIC_KEY: &str = "sk-ant-api03-testsecretkey999";

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn router_for(server: &MockServer) -> (Router, Arc<Mutex<Database>>) {
        let mut config = NexusConfig::default();
        config.providers.insert(
            "anthropic".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                monthly_budget_usd: Some(20.0),
                ..Default::default()
            },
        );
        let keys = BTreeMap::from([("anthropic".into(), ANTHROPIC_KEY.into())]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, keys, db.clone());
        (router, db)
    }

    #[tokio::test]
    async fn anthropic_chat_tracks_tokens_and_redacts_keys_on_error() {
        let server = MockServer::start().await;
        let (router, db) = router_for(&server);

        Mock::given(method("POST"))
            .and(path("/messages"))
            .and(header("x-api-key", ANTHROPIC_KEY))
            .and(header("anthropic-version", ANTHROPIC_VERSION))
            .and(body_partial_json(json!({
                "model": "claude-sonnet-4-20250514",
                "system": "You are NEXUS."
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "msg_1",
                "type": "message",
                "role": "assistant",
                "content": [{ "type": "text", "text": "Claude response" }],
                "usage": {
                    "input_tokens": 1000,
                    "cache_read_input_tokens": 200,
                    "output_tokens": 100
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut req = ChatRequest::new(
            Tier::Primary,
            vec![
                ChatMessage::system("You are NEXUS."),
                ChatMessage::user("hello"),
            ],
        );
        req.model = Some("anthropic/claude-sonnet-4-20250514".into());
        let resp = router.chat(req).await.unwrap();
        assert_eq!(resp.content, "Claude response");
        assert_eq!(resp.model, "anthropic/claude-sonnet-4-20250514");
        assert_eq!(resp.usage.input_tokens, 1000);
        assert_eq!(resp.usage.cached_tokens, 200);
        assert_eq!(resp.usage.output_tokens, 100);
        assert!(resp.cost_usd > 0.0);

        let rows = db.lock().unwrap().recent_usage(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].provider, "anthropic");

        // Verify sk-ant-* key redaction on error responses
        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/messages"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(format!("invalid x-api-key: {ANTHROPIC_KEY}")),
            )
            .expect(1)
            .mount(&server)
            .await;

        let mut bad_req = ChatRequest::new(Tier::Primary, vec![ChatMessage::user("fail")]);
        bad_req.model = Some("anthropic/claude-sonnet-4-20250514".into());
        let err = router.chat(bad_req).await.unwrap_err();
        let rendered = crate::NexusError::from(err).to_string();
        assert!(!rendered.contains(ANTHROPIC_KEY), "{rendered}");
        assert!(rendered.contains("[REDACTED]"), "{rendered}");
    }

    #[tokio::test]
    async fn anthropic_streaming_and_tool_use() {
        let server = MockServer::start().await;
        let (router, _db) = router_for(&server);
        let model_ref = ModelRef::parse("anthropic/claude-sonnet-4-20250514").unwrap();

        let sse = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":120,\"cache_read_input_tokens\":20}}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi \"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"there\"}}\n\n",
            "event: message_delta\n",
            "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":30}}\n\n"
        );
        Mock::given(method("POST"))
            .and(path("/messages"))
            .and(body_partial_json(json!({ "stream": true })))
            .respond_with(ResponseTemplate::new(200).set_body_string(sse))
            .expect(1)
            .mount(&server)
            .await;

        let mut deltas = Vec::new();
        let (text, usage) = router
            .anthropic_chat_stream(&model_ref, &[ChatMessage::user("hi")], |d| {
                deltas.push(d.to_string())
            })
            .await
            .unwrap();
        assert_eq!(text, "Hi there");
        assert_eq!(deltas, vec!["Hi ", "there"]);
        assert_eq!(usage.input_tokens, 120);
        assert_eq!(usage.cached_tokens, 20);
        assert_eq!(usage.output_tokens, 30);

        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/messages"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "content": [{
                    "type": "tool_use",
                    "id": "toolu_01",
                    "name": "gmail__search_messages",
                    "input": { "query": "receipt" }
                }],
                "usage": { "input_tokens": 50, "output_tokens": 25 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let out = router
            .anthropic_tool_turn(
                &model_ref,
                &["System".into()],
                &[json!({ "role": "user", "content": "check" })],
                &[json!({ "name": "gmail__search_messages", "input_schema": { "type": "object" } })],
                None,
            )
            .await
            .unwrap();
        match out {
            ToolTurnOutcome::ToolCalls { calls, .. } => {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].id, "toolu_01");
                assert_eq!(calls[0].name, "gmail__search_messages");
                assert_eq!(calls[0].args["query"], "receipt");
            }
            ToolTurnOutcome::Text(_, _) => panic!("expected tool_use"),
        }
    }
}
