use super::{router::StructuredOptions, router::decode_b64, *};
use crate::redact::redact;
use serde_json::json;

pub(crate) fn is_openai_decision_model(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    lower == "gpt-6-luna" || lower.starts_with("gpt-6-luna-")
}

pub(super) struct OpenAi<'a>(pub &'a Router);
impl ChatProvider for OpenAi<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0
            .openai_chat(model, messages, None, StructuredOptions::default())
            .await
    }
}

fn apply_openai_options(body: &mut Value, model: &str, opts: StructuredOptions) {
    let lower = model.to_ascii_lowercase();
    if lower.starts_with("gpt-5.") {
        if let Some(max_tokens) = opts.max_tokens {
            body["max_completion_tokens"] = json!(max_tokens);
        }
        if opts.disable_thinking {
            body["reasoning_effort"] = json!("none");
        }
    } else if lower.starts_with("gpt-5") {
        if let Some(max_tokens) = opts.max_tokens {
            body["max_completion_tokens"] = json!(max_tokens);
        }
        if opts.disable_thinking {
            body["reasoning_effort"] = json!("minimal");
        }
    } else if lower.starts_with("o1") || lower.starts_with("o3") || lower.starts_with("o4") {
        if let Some(max_tokens) = opts.max_tokens {
            body["max_completion_tokens"] = json!(max_tokens);
        }
        if opts.disable_thinking {
            body["reasoning_effort"] = json!("low");
        }
    } else if lower.starts_with("gpt-6") {
        if let Some(max_tokens) = opts.max_tokens {
            body["max_completion_tokens"] = json!(max_tokens);
        }
        if opts.disable_thinking {
            body["reasoning_effort"] = json!("none");
        }
    } else {
        if let Some(max_tokens) = opts.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if let Some(temp) = opts.temperature {
            body["temperature"] = json!(temp);
        }
    }
}

pub(crate) fn build_openai_messages(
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
            if Some(idx) == last_user_idx {
                let mut parts = vec![json!({ "type": "text", "text": m.content })];
                for image in images {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&image.bytes);
                    parts.push(json!({
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:{};base64,{b64}", image.mime_type),
                            "detail": "auto"
                        }
                    }));
                }
                json!({ "role": m.role, "content": parts })
            } else {
                json!({ "role": m.role, "content": m.content })
            }
        })
        .collect()
}

impl Router {
    // --- OpenAI ----------------------------------------------------------------

    fn openai_auth(&self) -> Result<(&'static str, String), RouterError> {
        Ok(("authorization", format!("Bearer {}", self.key("openai")?)))
    }

    pub(super) async fn openai_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        self.openai_chat_with_images(model, messages, &[], schema, opts)
            .await
    }

    pub(super) async fn openai_chat_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        let mut body = json!({
            "model": model.model,
            "messages": build_openai_messages(messages, images),
        });
        if let Some(schema) = schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "agent_routing", "strict": true, "schema": schema}
            });
        }
        apply_openai_options(
            &mut body,
            &model.model,
            self.completion_options(opts, schema.is_some()),
        );
        self.openai_text_response(model, body).await
    }

    pub(super) async fn openai_inspect_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
    ) -> Result<(String, Usage), RouterError> {
        use base64::Engine as _;
        let encode = |image: &ReferenceImageInput| {
            base64::engine::general_purpose::STANDARD.encode(&image.bytes)
        };
        let mut body = json!({ "model": model.model, "messages": messages });
        apply_openai_options(
            &mut body,
            &model.model,
            StructuredOptions {
                max_tokens: Some(self.max_output_tokens()),
                ..Default::default()
            },
        );
        let message = body["messages"]
            .as_array_mut()
            .and_then(|items| items.last_mut())
            .filter(|item| item["role"] == "user")
            .ok_or_else(|| Self::invalid(model, "Missing user message for image inspection"))?;
        let mut parts = vec![json!({ "type": "text", "text": message["content"] })];
        parts.extend(images.iter().map(|image| json!({
            "type": "image_url",
            "image_url": { "url": format!("data:{};base64,{}", image.mime_type, encode(image)), "detail": "low" }
        })));
        message["content"] = json!(parts);
        self.openai_text_response(model, body).await
    }

    async fn openai_text_response(
        &self,
        model: &ModelRef,
        body: Value,
    ) -> Result<(String, Usage), RouterError> {
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing choices[0].message.content"))?
            .to_string();
        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        };
        Ok((content, usage))
    }

    /// Streams SSE chunks from OpenAI `/chat/completions` (`stream: true`), invoking
    /// `on_delta` immediately as tokens arrive. Falls back to single-response JSON
    /// parsing when a proxy or mock replies with `application/json`.
    pub async fn openai_chat_stream(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        self.openai_chat_stream_with_images(model, messages, &[], on_delta)
            .await
    }

    pub(super) async fn openai_chat_stream_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        mut on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        let mut body = json!({
            "model": model.model,
            "messages": build_openai_messages(messages, images),
            "stream": true,
            "stream_options": { "include_usage": true },
        });
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        apply_openai_options(
            &mut body,
            &model.model,
            StructuredOptions {
                max_tokens: Some(self.max_output_tokens()),
                ..Default::default()
            },
        );
        let auth = self.openai_auth()?;
        let resp = self.post_stream_headers(model, url, &[auth], &body).await?;

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let limit = self.config.runtime.error_body_limit;

        if content_type.contains("application/json") {
            let text = resp.text().await.map_err(|e| RouterError::Network {
                model: model.to_string(),
                message: redact(&e.to_string()).chars().take(limit).collect(),
            })?;
            let v: Value =
                serde_json::from_str(&text).map_err(|e| RouterError::InvalidResponse {
                    model: model.to_string(),
                    message: redact(&e.to_string()).chars().take(limit).collect(),
                })?;
            let content = v["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| Self::invalid(model, "missing choices[0].message.content"))?
                .to_string();
            if !content.is_empty() {
                on_delta(&content);
            }
            let usage = Usage {
                input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0),
                output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
            };
            return Ok((content, usage));
        }

        let v = super::stream::read(model, resp, &mut on_delta).await?;
        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        };
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        Ok((content, usage))
    }

    pub(crate) async fn openai_tool_turn(
        &self,
        model: &ModelRef,
        messages: &[Value],
        tools: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        let mut body = json!({
            "model": model.model,
            "messages": messages,
        });
        apply_openai_options(
            &mut body,
            &model.model,
            StructuredOptions {
                max_tokens: Some(self.max_output_tokens()),
                ..Default::default()
            },
        );
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
            if model.model.to_ascii_lowercase().starts_with("gpt-6") {
                body["reasoning_effort"] = json!("none");
            }
        }
        if let Some(temp) = temperature {
            body["temperature"] = json!(temp);
        }
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        let v = match self
            .tool_response(model, url.clone(), &[self.openai_auth()?], &body)
            .await
        {
            Ok(val) => val,
            Err(RouterError::Http {
                status: 400,
                body: ref err_body,
                ..
            }) if body.get("reasoning_effort").is_none() && {
                let lower = err_body.to_ascii_lowercase();
                lower.contains("reasoning_effort") && lower.contains("none")
            } =>
            {
                body["reasoning_effort"] = json!("none");
                self.tool_response(model, url, &[self.openai_auth()?], &body)
                    .await?
            }
            Err(err) => return Err(err),
        };
        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        };
        let msg = &v["choices"][0]["message"];
        if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array)
            && !tool_calls.is_empty()
        {
            let mut parsed = Vec::with_capacity(tool_calls.len());
            for tc in tool_calls {
                let id = tc["id"].as_str().unwrap_or("call_0").to_string();
                let fn_name = tc["function"]["name"]
                    .as_str()
                    .ok_or_else(|| Self::invalid(model, "missing tool_calls[].function.name"))?
                    .to_string();
                let args = super::stream::arguments(model, tc["function"].get("arguments"))?;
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
            .ok_or_else(|| Self::invalid(model, "missing choices[0].message.content"))?
            .to_string();
        Ok(ToolTurnOutcome::Text(content, usage))
    }

    pub(super) async fn openai_image(
        &self,
        model: &ModelRef,
        req: &ImageRequest,
    ) -> Result<ImageResponse, RouterError> {
        let body = json!({
            "model": model.model,
            "prompt": req.prompt,
            "n": 1,
            "size": req.size.as_deref().unwrap_or("1024x1024"),
        });
        let url = format!("{}/images/generations", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let item = &v["data"][0];
        let b64 = item["b64_json"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing data[0].b64_json"))?;
        let bytes = decode_b64(model, b64)?;
        Ok(ImageResponse {
            bytes,
            mime_type: format!("image/{}", v["output_format"].as_str().unwrap_or("png")),
            model: model.to_string(),
            revised_prompt: item["revised_prompt"].as_str().map(str::to_string),
            cost_usd: 0.0,
            fell_back: false,
        })
    }

    pub(super) async fn openai_image_variants(
        &self,
        model: &ModelRef,
        req: &ImageVariantRequest,
        before_upload: &mut super::router::BeforeImageUpload<'_>,
    ) -> Result<ImageVariantResponse, RouterError> {
        let count = req.count.clamp(1, 6);
        let size = req.size.as_deref().unwrap_or("1024x1024");
        let v = if req.references.is_empty() {
            let body = json!({
                "model": model.model,
                "prompt": req.prompt,
                "n": count,
                "size": size,
            });
            let url = format!("{}/images/generations", self.base_url("openai")?);
            self.post_json(model, url, self.openai_auth()?, &body)
                .await?
        } else {
            let boundary = format!("----NexusBoundary{}", crate::storage::sqlite::now_unix());
            let body = build_openai_edits_multipart(
                &boundary,
                &model.model,
                &req.prompt,
                count,
                size,
                &req.references,
            );
            let url = format!("{}/images/edits", self.base_url("openai")?);
            let content_type = format!("multipart/form-data; boundary={boundary}");
            let auth = self.openai_auth()?;
            before_upload(&req.references)?;
            self.post_bytes_headers(model, url, &[auth], &content_type, body)
                .await?
        };

        let out_fmt = v["output_format"].as_str().unwrap_or("png");
        let mime_type = format!("image/{out_fmt}");
        let arr = v["data"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing data[] in OpenAI image response"))?;
        let mut images = Vec::with_capacity(arr.len());
        for item in arr {
            let b64 = item["b64_json"]
                .as_str()
                .ok_or_else(|| Self::invalid(model, "missing data[].b64_json"))?;
            let bytes = decode_b64(model, b64)?;
            images.push(GeneratedVariantImage {
                bytes,
                mime_type: mime_type.clone(),
                revised_prompt: item["revised_prompt"].as_str().map(str::to_string),
            });
        }
        if images.is_empty() {
            return Err(Self::invalid(model, "OpenAI returned zero variant images"));
        }
        Ok(ImageVariantResponse {
            images,
            model: model.to_string(),
            cost_usd: 0.0,
            fell_back: false,
        })
    }

    /// Generates an embedding vector via OpenAI `/embeddings` and returns `(vector, input_tokens)`.
    pub(crate) async fn openai_embed(
        &self,
        model: &ModelRef,
        input: &str,
    ) -> Result<(Vec<f32>, u64), RouterError> {
        let body = json!({
            "model": model.model,
            "input": input,
        });
        let url = format!("{}/embeddings", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let arr = v["data"][0]["embedding"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing data[0].embedding"))?;
        if arr.is_empty() {
            return Err(Self::invalid(
                model,
                "empty embedding vector in OpenAI response",
            ));
        }
        let vec = arr
            .iter()
            .map(|n| {
                n.as_f64()
                    .map(|f| f as f32)
                    .ok_or_else(|| Self::invalid(model, "non-numeric embedding value"))
            })
            .collect::<Result<Vec<f32>, _>>()?;
        let tokens = v["usage"]["prompt_tokens"]
            .as_u64()
            .or_else(|| v["usage"]["total_tokens"].as_u64())
            .unwrap_or_else(|| (input.chars().count().div_ceil(4)).max(1) as u64);
        Ok((vec, tokens))
    }

    /// Evaluates structured decision questions via OpenAI `POST /decisions` (`gpt-6-luna`).
    pub(crate) async fn openai_decision(
        &self,
        model: &ModelRef,
        input: &str,
        questions: &Value,
    ) -> Result<(Value, Usage), RouterError> {
        let url = format!("{}/decisions", self.base_url("openai")?);
        let body = json!({
            "model": model.model,
            "input": input,
            "questions": questions,
        });
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let usage = Usage {
            input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["input_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        };
        Ok((v, usage))
    }
}

fn build_openai_edits_multipart(
    boundary: &str,
    model: &str,
    prompt: &str,
    count: u8,
    size: &str,
    references: &[ReferenceImageInput],
) -> Vec<u8> {
    let mut body = Vec::new();
    let fields = [
        ("model", model.to_string()),
        ("prompt", prompt.to_string()),
        ("n", count.to_string()),
        ("size", size.to_string()),
    ];
    for (name, val) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n").as_bytes(),
        );
    }

    let field_name = if references.len() > 1 {
        "image[]"
    } else {
        "image"
    };
    for r in references {
        let safe_name = r.filename.replace(['"', '\r', '\n'], "_");
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{safe_name}\"\r\nContent-Type: {}\r\n\r\n",
                r.mime_type
            )
            .as_bytes(),
        );
        body.extend_from_slice(&r.bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{NexusConfig, ProviderConfig};
    use crate::db::Database;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_router(server: &MockServer) -> Router {
        let mut cfg = NexusConfig::default();
        cfg.providers.insert(
            "openai".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                monthly_budget_usd: Some(20.0),
                ..Default::default()
            },
        );
        let keys = BTreeMap::from([("openai".into(), "sk-test-openai-key".into())]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        Router::with_http_client(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            cfg,
            keys,
            db,
        )
    }

    #[tokio::test]
    async fn openai_chat_stream_and_low_latency_structured_options() {
        let server = MockServer::start().await;
        let router = test_router(&server);
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo!\"}}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"prompt_tokens_details\":{\"cached_tokens\":4},\"completion_tokens\":2}}\n\n",
            "data: [DONE]\n\n"
        );
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(sse),
            )
            .expect(1)
            .mount(&server)
            .await;

        let model = ModelRef::parse("openai/gpt-4o-mini").unwrap();
        let mut deltas = Vec::new();
        let (text, usage) = router
            .openai_chat_stream(&model, &[ChatMessage::user("hi")], |d| {
                deltas.push(d.to_string())
            })
            .await
            .unwrap();
        assert_eq!(text, "Hello!");
        assert_eq!(deltas, vec!["Hel", "lo!"]);
        assert_eq!(usage.input_tokens, 10);
        assert_eq!(usage.cached_tokens, 4);
        assert_eq!(usage.output_tokens, 2);

        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{"message": {"content": "{}"}}],
                "usage": {"prompt_tokens": 5, "completion_tokens": 1}
            })))
            .expect(3)
            .mount(&server)
            .await;

        let schema = json!({"type": "object"});
        let opts = StructuredOptions {
            max_tokens: Some(512),
            temperature: Some(0.0),
            disable_thinking: true,
        };
        router
            .openai_chat(&model, &[ChatMessage::user("hi")], Some(&schema), opts)
            .await
            .unwrap();
        let gpt5 = ModelRef::parse("openai/gpt-5-mini").unwrap();
        router
            .openai_chat(&gpt5, &[ChatMessage::user("hi")], Some(&schema), opts)
            .await
            .unwrap();
        let gpt54 = ModelRef::parse("openai/gpt-5.4-mini").unwrap();
        router
            .openai_chat(&gpt54, &[ChatMessage::user("hi")], Some(&schema), opts)
            .await
            .unwrap();

        let reqs = server.received_requests().await.unwrap();
        let b1: Value = serde_json::from_slice(&reqs[0].body).unwrap();
        assert_eq!(b1["max_tokens"], 512);
        assert_eq!(b1["temperature"], 0.0);
        assert!(b1.get("reasoning_effort").is_none());

        let b2: Value = serde_json::from_slice(&reqs[1].body).unwrap();
        assert_eq!(b2["max_completion_tokens"], 512);
        assert_eq!(b2["reasoning_effort"], "minimal");
        assert!(b2.get("temperature").is_none());

        let b3: Value = serde_json::from_slice(&reqs[2].body).unwrap();
        assert_eq!(b3["max_completion_tokens"], 512);
        assert_eq!(b3["reasoning_effort"], "none");
        assert!(b3.get("temperature").is_none());
    }

    #[tokio::test]
    async fn openai_tool_turn_sets_reasoning_effort_none_for_gpt6_and_retries_on_400() {
        let server = MockServer::start().await;
        let router = test_router(&server);
        let tools = vec![json!({
            "type": "function",
            "function": { "name": "ping", "parameters": { "type": "object" } }
        })];
        let messages = vec![json!({ "role": "user", "content": "hi" })];

        // 1. gpt-6.1-terra proactively sets reasoning_effort = "none" with tools
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "content": "สวัสดี" } }],
                "usage": { "prompt_tokens": 5, "completion_tokens": 2 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let gpt6 = ModelRef::parse("openai/gpt-6.1-terra").unwrap();
        let out = router
            .openai_tool_turn(&gpt6, &messages, &tools, None)
            .await
            .unwrap();
        assert!(matches!(out, ToolTurnOutcome::Text(ref t, _) if t == "สวัสดี"));
        let reqs = server.received_requests().await.unwrap();
        let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
        assert_eq!(body["reasoning_effort"], "none");

        // 2. Other model returning 400 conflict retries once with reasoning_effort = "none"
        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": {
                    "message": "Function tools conflict with default 'reasoning_effort'. Set 'reasoning_effort' to 'none'.",
                    "param": "reasoning_effort"
                }
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "content": "retried ok" } }],
                "usage": { "prompt_tokens": 6, "completion_tokens": 3 }
            })))
            .mount(&server)
            .await;

        let other = ModelRef::parse("openai/gpt-5.4").unwrap();
        let out = router
            .openai_tool_turn(&other, &messages, &tools, None)
            .await
            .unwrap();
        assert!(matches!(out, ToolTurnOutcome::Text(ref t, _) if t == "retried ok"));
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 2);
        let b1: Value = serde_json::from_slice(&reqs[0].body).unwrap();
        let b2: Value = serde_json::from_slice(&reqs[1].body).unwrap();
        assert!(b1.get("reasoning_effort").is_none());
        assert_eq!(b2["reasoning_effort"], "none");
    }

    #[test]
    fn openai_multimodal_messages_attach_images_to_last_user_turn() {
        let msgs = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("first"),
            ChatMessage::assistant("reply"),
            ChatMessage::user("check screenshot"),
        ];
        let images = vec![ReferenceImageInput {
            bytes: b"png-bytes".to_vec(),
            mime_type: "image/png".into(),
            filename: "shot.png".into(),
        }];
        let built = build_openai_messages(&msgs, &images);
        assert_eq!(built.len(), 4);
        assert_eq!(built[1]["content"], "first");
        let parts = built[3]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0],
            json!({ "type": "text", "text": "check screenshot" })
        );
        assert_eq!(parts[1]["type"], "image_url");
        let url = parts[1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(parts[1]["image_url"]["detail"], "auto");
    }
}
