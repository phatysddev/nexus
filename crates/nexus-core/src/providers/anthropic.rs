//! Anthropic Messages API client (`/v1/messages`, streaming + tool use).

use serde_json::{Value, json};

use super::{router::StructuredOptions, *};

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

pub(crate) fn build_anthropic_messages(
    messages: &[ChatMessage],
    images: &[ReferenceImageInput],
) -> Vec<Value> {
    use base64::Engine as _;
    let non_system: Vec<&ChatMessage> = messages.iter().filter(|m| m.role != Role::System).collect();
    let last_user_idx = if images.is_empty() {
        None
    } else {
        non_system.iter().rposition(|m| m.role == Role::User)
    };
    non_system
        .into_iter()
        .enumerate()
        .map(|(idx, m)| {
            let role = if m.role == Role::Assistant {
                "assistant"
            } else {
                "user"
            };
            if Some(idx) == last_user_idx {
                let mut blocks = Vec::with_capacity(images.len() + 1);
                for image in images {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&image.bytes);
                    blocks.push(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": image.mime_type,
                            "data": b64
                        }
                    }));
                }
                blocks.push(json!({ "type": "text", "text": m.content }));
                json!({ "role": role, "content": blocks })
            } else {
                json!({ "role": role, "content": m.content })
            }
        })
        .collect()
}

fn split_system_and_messages(
    messages: &[ChatMessage],
    images: &[ReferenceImageInput],
) -> (Option<String>, Vec<Value>) {
    let system_parts: Vec<&str> = messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content.as_str())
        .collect();
    let system = (!system_parts.is_empty()).then(|| system_parts.join("\n\n"));

    let converted = build_anthropic_messages(messages, images);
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
        self.anthropic_chat_with_images(model, messages, &[], schema, opts)
            .await
    }

    pub(crate) async fn anthropic_chat_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        let (system, conv) = split_system_and_messages(messages, images);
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

    pub(super) async fn anthropic_inspect_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
    ) -> Result<(String, Usage), RouterError> {
        self.anthropic_chat_with_images(
            model,
            messages,
            images,
            None,
            StructuredOptions::default(),
        )
        .await
    }

    /// Streams SSE chunks from Anthropic `/v1/messages` (`stream: true`).
    pub async fn anthropic_chat_stream(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        self.anthropic_chat_stream_with_images(model, messages, &[], on_delta)
            .await
    }

    pub(super) async fn anthropic_chat_stream_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        mut on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        let (system, conv) = split_system_and_messages(messages, images);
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
        let resp = self
            .post_stream_headers(model, url, &headers, &body)
            .await?;

        let v = super::stream::read(model, resp, &mut on_delta).await?;
        let usage = parse_anthropic_usage(&v["usage"]);
        let content = v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["text"].as_str())
            .collect();
        Ok((content, usage))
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
        let v = self.tool_response(model, url, &headers, &body).await?;
        let usage = parse_anthropic_usage(&v["usage"]);
        let blocks = v["content"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing content array"))?;

        let mut tool_calls = Vec::new();
        for (idx, block) in blocks.iter().enumerate() {
            if block["type"] != "tool_use" {
                continue;
            }
            let name = block["name"]
                .as_str()
                .ok_or_else(|| Self::invalid(model, "Missing Anthropic tool name"))?
                .to_owned();
            let id = block["id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("anthropic_call_{idx}"));
            let args = super::stream::arguments(model, block.get("input"))?;
            tool_calls.push(ToolCall { id, name, args });
        }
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

    #[test]
    fn anthropic_multimodal_messages_attach_base64_image_block() {
        let msgs = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("first"),
            ChatMessage::assistant("reply"),
            ChatMessage::user("inspect"),
        ];
        let images = vec![ReferenceImageInput {
            bytes: b"webp-bytes".to_vec(),
            mime_type: "image/webp".into(),
            filename: "shot.webp".into(),
        }];
        let built = build_anthropic_messages(&msgs, &images);
        assert_eq!(built.len(), 3);
        assert_eq!(built[0]["content"], "first");
        let blocks = built[2]["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0]["type"], "image");
        assert_eq!(blocks[0]["source"]["type"], "base64");
        assert_eq!(blocks[0]["source"]["media_type"], "image/webp");
        assert!(blocks[0]["source"]["data"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(blocks[1], json!({ "type": "text", "text": "inspect" }));
    }
}
