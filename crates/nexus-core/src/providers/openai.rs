use super::{router::decode_b64, *};
use serde_json::json;
pub(super) struct OpenAi<'a>(pub &'a Router);
impl ChatProvider for OpenAi<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0.openai_chat(model, messages, None).await
    }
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
    ) -> Result<(String, Usage), RouterError> {
        let mut body = json!({ "model": model.model, "messages": messages });
        if let Some(schema) = schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "agent_routing", "strict": true, "schema": schema}
            });
        }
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
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        if let Some(temp) = temperature {
            body["temperature"] = json!(temp);
        }
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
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
                let raw_args = tc["function"]["arguments"].as_str().unwrap_or("{}");
                let args: Value = serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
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
            return Err(Self::invalid(model, "empty embedding vector in OpenAI response"));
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
