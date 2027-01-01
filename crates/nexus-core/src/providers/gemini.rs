use super::{router::StructuredOptions, router::decode_b64, *};
use crate::redact::redact;
use serde_json::json;

pub(crate) fn is_gemini_decision_model(model: &str) -> bool {
    model
        .trim()
        .to_ascii_lowercase()
        .starts_with("gemini-decision")
}

/// Converts a JSON Schema object into the strict OpenAPI 3.0 `Schema` subset
/// accepted by Gemini `functionDeclarations[].parameters`.
pub(crate) fn sanitize_gemini_schema(schema: &Value) -> Value {
    sanitize_gemini_schema_node(schema, true)
}

fn sanitize_gemini_schema_node(schema: &Value, is_root: bool) -> Value {
    let Some(map) = schema.as_object() else {
        return if is_root {
            json!({ "type": "object" })
        } else {
            json!({ "type": "string" })
        };
    };
    let mut out = serde_json::Map::new();
    let mut nullable = map
        .get("nullable")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // Preserve supported scalar/metadata fields directly (stripping `default`, `example`, `examples`, etc.).
    for key in [
        "format",
        "title",
        "description",
        "pattern",
        "minimum",
        "maximum",
        "minItems",
        "maxItems",
        "minProperties",
        "maxProperties",
        "minLength",
        "maxLength",
        "propertyOrdering",
    ] {
        if let Some(val) = map.get(key) {
            out.insert(key.to_string(), val.clone());
        }
    }

    // Handle `type` (string or JSON Schema type array such as `["string", "null"]`).
    if let Some(ty) = map.get("type") {
        if let Some(s) = ty.as_str() {
            if s == "null" {
                nullable = true;
            } else {
                out.insert("type".into(), json!(s));
            }
        } else if let Some(arr) = ty.as_array() {
            let mut chosen: Option<&str> = None;
            for item in arr {
                let Some(s) = item.as_str() else { continue };
                if s == "null" {
                    nullable = true;
                } else if chosen.is_none() {
                    chosen = Some(s);
                }
            }
            if let Some(s) = chosen {
                out.insert("type".into(), json!(s));
            }
        }
    }

    // Handle `enum` (coerce non-null items to strings; map `null` to `nullable: true`).
    if let Some(arr) = map.get("enum").and_then(Value::as_array) {
        let mut values = Vec::new();
        for item in arr {
            if item.is_null() {
                nullable = true;
            } else if let Some(s) = item.as_str() {
                values.push(Value::String(s.to_string()));
            } else {
                values.push(Value::String(item.to_string()));
            }
        }
        if !values.is_empty() {
            out.insert("enum".into(), Value::Array(values));
        }
    } else if let Some(c) = map.get("const") {
        if c.is_null() {
            nullable = true;
        } else if let Some(s) = c.as_str() {
            out.insert("enum".into(), json!([s]));
        } else if c.is_boolean() || c.is_number() {
            out.insert("enum".into(), json!([c.to_string()]));
        }
    }

    // Recurse into `properties`, omitting empty maps.
    let mut kept_props = serde_json::Map::new();
    if let Some(props) = map.get("properties").and_then(Value::as_object) {
        for (k, v) in props {
            kept_props.insert(k.clone(), sanitize_gemini_schema_node(v, false));
        }
        if !kept_props.is_empty() {
            out.insert("properties".into(), Value::Object(kept_props.clone()));
        }
    }

    // Keep `required` string keys (pruning keys missing from `properties` when present).
    if let Some(req) = map.get("required").and_then(Value::as_array) {
        let has_props_key = map.contains_key("properties");
        let kept: Vec<Value> = req
            .iter()
            .filter_map(Value::as_str)
            .filter(|k| !has_props_key || kept_props.contains_key(*k))
            .map(|k| Value::String(k.to_string()))
            .collect();
        if !kept.is_empty() {
            out.insert("required".into(), Value::Array(kept));
        }
    }

    // Recurse into `items` (object schema, tuple `items: [...]`, or `prefixItems: [...]`).
    if let Some(items) = map.get("items").filter(|v| v.is_object()) {
        out.insert("items".into(), sanitize_gemini_schema_node(items, false));
    } else if let Some(first_item) = map
        .get("items")
        .or_else(|| map.get("prefixItems"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .filter(|v| v.is_object())
    {
        out.insert(
            "items".into(),
            sanitize_gemini_schema_node(first_item, false),
        );
    }

    // Handle `anyOf` (or fallback `oneOf`), collapsing `{"type": "null"}` into `nullable: true`.
    let branches = map
        .get("anyOf")
        .or_else(|| map.get("oneOf"))
        .and_then(Value::as_array);
    if let Some(arr) = branches {
        let mut sanitized = Vec::new();
        for branch in arr {
            let is_null_branch = branch
                .as_object()
                .and_then(|b| b.get("type"))
                .and_then(Value::as_str)
                == Some("null");
            if is_null_branch {
                nullable = true;
            } else if branch.is_object() {
                sanitized.push(sanitize_gemini_schema_node(branch, false));
            }
        }
        if !sanitized.is_empty() {
            out.insert("anyOf".into(), Value::Array(sanitized));
        }
    }

    // Infer missing `type` when absent and no `anyOf` union is present.
    if !out.contains_key("type") && !out.contains_key("anyOf") {
        let inferred = if out.contains_key("properties") {
            "object"
        } else if out.contains_key("items") {
            "array"
        } else {
            "string"
        };
        out.insert("type".into(), json!(inferred));
    }

    // Guarantee every `array` schema has a valid `items` object with `type` or non-empty `anyOf`.
    if out.get("type").and_then(Value::as_str) == Some("array") {
        let has_valid_items = out
            .get("items")
            .and_then(Value::as_object)
            .is_some_and(|m| {
                m.get("type").and_then(Value::as_str).is_some()
                    || m.get("anyOf")
                        .and_then(Value::as_array)
                        .is_some_and(|a| !a.is_empty())
            });
        if !has_valid_items {
            if let Some(items_obj) = out.get_mut("items").and_then(Value::as_object_mut) {
                items_obj.insert("type".into(), json!("string"));
            } else {
                out.insert("items".into(), json!({ "type": "string" }));
            }
        }
    }

    // Gemini rejects nested `OBJECT` schemas without `properties`.
    if !is_root
        && out.get("type").and_then(Value::as_str) == Some("object")
        && !out.contains_key("properties")
        && !out.contains_key("anyOf")
    {
        out.insert("type".into(), json!("string"));
    }

    if nullable {
        out.insert("nullable".into(), json!(true));
    }

    Value::Object(out)
}

/// Builds a Gemini `functionDeclaration` with sanitized `parameters`, omitting
/// `parameters` when the sanitized schema has no `properties`.
pub(crate) fn build_gemini_function_declaration(
    name: &str,
    description: &str,
    input_schema: &Value,
) -> Value {
    let sanitized = sanitize_gemini_schema(input_schema);
    let has_props = sanitized
        .get("properties")
        .and_then(Value::as_object)
        .is_some_and(|m| !m.is_empty());
    if has_props {
        json!({
            "name": name,
            "description": description,
            "parameters": sanitized,
        })
    } else {
        json!({
            "name": name,
            "description": description,
        })
    }
}

/// Defensively sanitizes an already-constructed Gemini `functionDeclaration`.
pub(crate) fn sanitize_gemini_function_declaration(decl: &Value) -> Value {
    let Some(map) = decl.as_object() else {
        return decl.clone();
    };
    let mut out = map.clone();
    if let Some(params) = out.get("parameters").cloned() {
        let sanitized = sanitize_gemini_schema(&params);
        let has_props = sanitized
            .get("properties")
            .and_then(Value::as_object)
            .is_some_and(|m| !m.is_empty());
        if has_props {
            out.insert("parameters".into(), sanitized);
        } else {
            out.remove("parameters");
        }
    }
    Value::Object(out)
}

pub(super) struct Gemini<'a>(pub &'a Router);
impl ChatProvider for Gemini<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0
            .gemini_chat(model, messages, None, StructuredOptions::default())
            .await
    }
}
pub(crate) fn build_gemini_contents(
    messages: &[ChatMessage],
    images: &[ReferenceImageInput],
) -> Vec<Value> {
    use base64::Engine as _;
    let non_system: Vec<&ChatMessage> =
        messages.iter().filter(|m| m.role != Role::System).collect();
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
                "model"
            } else {
                "user"
            };
            let mut parts = vec![json!({ "text": m.content })];
            if Some(idx) == last_user_idx {
                for image in images {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&image.bytes);
                    parts.push(json!({
                        "inlineData": {
                            "mimeType": image.mime_type,
                            "data": b64
                        }
                    }));
                }
            }
            json!({ "role": role, "parts": parts })
        })
        .collect()
}

impl Router {
    // --- Gemini -----------------------------------------------------------------

    fn gemini_url(&self, model: &ModelRef) -> Result<String, RouterError> {
        Ok(format!(
            "{}/models/{}:generateContent",
            self.base_url("gemini")?,
            model.model
        ))
    }

    fn gemini_stream_url(&self, model: &ModelRef) -> Result<String, RouterError> {
        Ok(format!(
            "{}/models/{}:streamGenerateContent?alt=sse",
            self.base_url("gemini")?,
            model.model
        ))
    }

    fn gemini_auth(&self) -> Result<(&'static str, String), RouterError> {
        Ok(("x-goog-api-key", self.key("gemini")?.to_string()))
    }

    fn build_gemini_body(messages: &[ChatMessage]) -> Value {
        Self::build_gemini_body_with_images(messages, &[])
    }

    fn build_gemini_body_with_images(
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
    ) -> Value {
        let system: Vec<&str> = messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.as_str())
            .collect();
        let contents = build_gemini_contents(messages, images);
        let mut body = json!({ "contents": contents });
        if !system.is_empty() {
            body["systemInstruction"] = json!({ "parts": [{ "text": system.join("\n\n") }] });
        }
        body
    }

    pub(super) async fn gemini_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        self.gemini_chat_with_images(model, messages, &[], schema, opts)
            .await
    }

    pub(super) async fn gemini_chat_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        schema: Option<&Value>,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        let mut body = Self::build_gemini_body_with_images(messages, images);
        let mut gen_cfg = serde_json::Map::new();
        if let Some(schema) = schema {
            gen_cfg.insert("responseMimeType".into(), json!("application/json"));
            gen_cfg.insert("responseJsonSchema".into(), schema.clone());
        }
        if let Some(max_tokens) = self.completion_options(opts, schema.is_some()).max_tokens {
            gen_cfg.insert("maxOutputTokens".into(), json!(max_tokens));
        }
        if let Some(temp) = opts.temperature {
            gen_cfg.insert("temperature".into(), json!(temp));
        }
        let lower_model = model.model.to_ascii_lowercase();
        if opts.disable_thinking && lower_model.contains("2.5") && lower_model.contains("flash") {
            gen_cfg.insert("thinkingConfig".into(), json!({ "thinkingBudget": 0 }));
        }
        if !gen_cfg.is_empty() {
            body["generationConfig"] = Value::Object(gen_cfg);
        }
        self.gemini_text_response(model, body).await
    }

    pub(super) async fn gemini_inspect_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
    ) -> Result<(String, Usage), RouterError> {
        use base64::Engine as _;
        let encode = |image: &ReferenceImageInput| {
            base64::engine::general_purpose::STANDARD.encode(&image.bytes)
        };
        let mut body = Self::build_gemini_body(messages);
        body["generationConfig"] = json!({"maxOutputTokens": self.max_output_tokens()});
        let parts = body["contents"]
            .as_array_mut()
            .and_then(|items| items.last_mut())
            .filter(|item| item["role"] == "user")
            .and_then(|item| item["parts"].as_array_mut())
            .ok_or_else(|| Self::invalid(model, "Missing user message for image inspection"))?;
        parts.extend(images.iter().map(|image| {
            json!({
                "inline_data": { "mime_type": image.mime_type, "data": encode(image) }
            })
        }));
        self.gemini_text_response(model, body).await
    }

    async fn gemini_text_response(
        &self,
        model: &ModelRef,
        body: Value,
    ) -> Result<(String, Usage), RouterError> {
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let parts = v["candidates"][0]["content"]["parts"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
        let content: String = parts
            .iter()
            .filter(|p| p["thought"] != true)
            .filter_map(|p| p["text"].as_str())
            .collect();
        let usage = Usage {
            input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        };
        Ok((content, usage))
    }

    /// Streams SSE chunks from Gemini `:streamGenerateContent?alt=sse`, invoking
    /// `on_delta` immediately as text parts arrive. Falls back to JSON parsing when
    /// a proxy or mock replies with `application/json`.
    pub async fn gemini_chat_stream(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        self.gemini_chat_stream_with_images(model, messages, &[], on_delta)
            .await
    }

    pub(super) async fn gemini_chat_stream_with_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        mut on_delta: impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        let mut body = Self::build_gemini_body_with_images(messages, images);
        body["generationConfig"] = json!({"maxOutputTokens": self.max_output_tokens()});
        let auth = self.gemini_auth()?;
        let resp = self
            .post_stream_headers(model, self.gemini_stream_url(model)?, &[auth], &body)
            .await?;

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
            let parts = v["candidates"][0]["content"]["parts"]
                .as_array()
                .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
            let content: String = parts
                .iter()
                .filter(|p| p["thought"] != true)
                .filter_map(|p| p["text"].as_str())
                .collect();
            if !content.is_empty() {
                on_delta(&content);
            }
            let usage = Usage {
                input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
                cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
                output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
            };
            return Ok((content, usage));
        }

        let v = super::stream::read(model, resp, &mut on_delta).await?;
        let usage = Usage {
            input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        };
        let content = v["candidates"][0]["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["thought"] != true)
            .filter_map(|p| p["text"].as_str())
            .collect();
        Ok((content, usage))
    }

    pub(crate) async fn gemini_tool_turn(
        &self,
        model: &ModelRef,
        system: &[String],
        contents: &[Value],
        decls: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        let mut body = json!({ "contents": contents });
        if !system.is_empty() {
            body["systemInstruction"] = json!({ "parts": [{ "text": system.join("\n\n") }] });
        }
        if !decls.is_empty() {
            let sanitized_decls: Vec<Value> = decls
                .iter()
                .map(sanitize_gemini_function_declaration)
                .collect();
            body["tools"] = json!([{ "functionDeclarations": sanitized_decls }]);
        }
        body["generationConfig"] = json!({ "maxOutputTokens": self.max_output_tokens() });
        if let Some(temp) = temperature {
            body["generationConfig"]["temperature"] = json!(temp);
        }
        let v = self
            .tool_response(
                model,
                if super::stream::streaming() {
                    self.gemini_stream_url(model)?
                } else {
                    self.gemini_url(model)?
                },
                &[self.gemini_auth()?],
                &body,
            )
            .await?;
        let usage = Usage {
            input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        };
        let content_obj = &v["candidates"][0]["content"];
        let parts = content_obj["parts"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
        let mut fn_calls = Vec::new();
        for (idx, p) in parts.iter().enumerate() {
            let Some(fc) = p.get("functionCall") else {
                continue;
            };
            let name = fc["name"]
                .as_str()
                .ok_or_else(|| Self::invalid(model, "Missing Gemini function name"))?
                .to_owned();
            let args = super::stream::arguments(model, fc.get("args"))?;
            let id = fc["id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| format!("gemini_call_{idx}"));
            fn_calls.push(ToolCall { id, name, args });
        }
        if !fn_calls.is_empty() {
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: content_obj.clone(),
                calls: fn_calls,
                usage,
            });
        }
        let text: String = parts
            .iter()
            .filter(|p| p["thought"] != true)
            .filter_map(|p| p["text"].as_str())
            .collect();
        Ok(ToolTurnOutcome::Text(text, usage))
    }

    pub(super) async fn gemini_image(
        &self,
        model: &ModelRef,
        prompt: &str,
    ) -> Result<ImageResponse, RouterError> {
        let body = json!({
            "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] },
        });
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let parts = v["candidates"][0]["content"]["parts"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let inline = parts
            .iter()
            .find_map(|p| p.get("inlineData").or_else(|| p.get("inline_data")))
            .ok_or_else(|| Self::invalid(model, "no inlineData image part in response"))?;
        let data = inline["data"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "inlineData.data missing"))?;
        let text: String = parts
            .iter()
            .filter(|p| p["thought"] != true)
            .filter_map(|p| p["text"].as_str())
            .collect();
        Ok(ImageResponse {
            bytes: decode_b64(model, data)?,
            mime_type: inline["mimeType"]
                .as_str()
                .or(inline["mime_type"].as_str())
                .unwrap_or("image/png")
                .to_string(),
            model: model.to_string(),
            revised_prompt: (!text.is_empty()).then_some(text),
            cost_usd: 0.0,
            fell_back: false,
        })
    }

    pub(super) async fn gemini_image_variants(
        &self,
        model: &ModelRef,
        req: &ImageVariantRequest,
        before_upload: &mut super::router::BeforeImageUpload<'_>,
    ) -> Result<ImageVariantResponse, RouterError> {
        use base64::Engine;

        let count = req.count.clamp(1, 6) as usize;
        let mut parts: Vec<Value> = req
            .references
            .iter()
            .map(|r| {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&r.bytes);
                json!({
                    "inlineData": {
                        "mimeType": r.mime_type,
                        "data": b64,
                    }
                })
            })
            .collect();
        parts.push(json!({ "text": req.prompt }));

        let body = json!({
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] },
        });

        let url = self.gemini_url(model)?;
        let auth = self.gemini_auth()?;
        let mut images = Vec::with_capacity(count);

        while images.len() < count {
            before_upload(&req.references)?;
            let v = self
                .post_json(model, url.clone(), auth.clone(), &body)
                .await?;
            let resp_parts = v["candidates"][0]["content"]["parts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let text: String = resp_parts
                .iter()
                .filter(|p| p["thought"] != true)
                .filter_map(|p| p["text"].as_str())
                .collect();
            let revised_prompt = (!text.is_empty()).then_some(text);

            let mut added_this_turn = 0usize;
            for p in &resp_parts {
                let Some(inline) = p.get("inlineData").or_else(|| p.get("inline_data")) else {
                    continue;
                };
                let data = inline["data"]
                    .as_str()
                    .ok_or_else(|| Self::invalid(model, "inlineData.data missing"))?;
                let mime = inline["mimeType"]
                    .as_str()
                    .or(inline["mime_type"].as_str())
                    .unwrap_or("image/png")
                    .to_string();
                images.push(GeneratedVariantImage {
                    bytes: decode_b64(model, data)?,
                    mime_type: mime,
                    revised_prompt: revised_prompt.clone(),
                });
                added_this_turn += 1;
                if images.len() >= count {
                    break;
                }
            }
            if added_this_turn == 0 {
                return Err(Self::invalid(
                    model,
                    "no inlineData image part in Gemini variant response",
                ));
            }
        }

        Ok(ImageVariantResponse {
            images,
            model: model.to_string(),
            cost_usd: 0.0,
            fell_back: false,
        })
    }

    /// Generates an embedding vector via Gemini `models/<model>:embedContent` and returns `(vector, input_tokens)`.
    pub(crate) async fn gemini_embed(
        &self,
        model: &ModelRef,
        input: &str,
    ) -> Result<(Vec<f32>, u64), RouterError> {
        let url = format!(
            "{}/models/{}:embedContent",
            self.base_url("gemini")?,
            model.model
        );
        let body = json!({
            "model": format!("models/{}", model.model),
            "content": { "parts": [{ "text": input }] }
        });
        let v = self
            .post_json(model, url, self.gemini_auth()?, &body)
            .await?;
        let arr = v["embedding"]["values"]
            .as_array()
            .or_else(|| v["embeddings"][0]["values"].as_array())
            .ok_or_else(|| Self::invalid(model, "missing embedding.values in Gemini response"))?;
        if arr.is_empty() {
            return Err(Self::invalid(
                model,
                "empty embedding vector in Gemini response",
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
        let tokens = v["usageMetadata"]["promptTokenCount"]
            .as_u64()
            .unwrap_or_else(|| (input.chars().count().div_ceil(4)).max(1) as u64);
        Ok((vec, tokens))
    }

    /// Evaluates structured decision questions via Gemini `POST /decisions` (`output_tokens = 0`).
    pub(crate) async fn gemini_decision(
        &self,
        model: &ModelRef,
        input: &str,
        questions: &Value,
    ) -> Result<(Value, Usage), RouterError> {
        let url = format!("{}/decisions", self.base_url("gemini")?);
        let body = json!({
            "model": model.model,
            "input": input,
            "questions": questions,
        });
        let v = self
            .post_json(model, url, self.gemini_auth()?, &body)
            .await?;
        let input_tokens = v["usage"]["total_input_tokens"]
            .as_u64()
            .or_else(|| v["usage"]["prompt_tokens"].as_u64())
            .or_else(|| v["usageMetadata"]["promptTokenCount"].as_u64())
            .unwrap_or(0);
        let usage = Usage {
            input_tokens,
            cached_tokens: 0,
            output_tokens: 0,
        };
        Ok((v, usage))
    }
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
            "gemini".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                monthly_budget_usd: Some(20.0),
                ..Default::default()
            },
        );
        let keys = BTreeMap::from([("gemini".into(), "test-gemini-key".into())]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        Router::with_http_client(
            reqwest::Client::builder().no_proxy().build().unwrap(),
            cfg,
            keys,
            db,
        )
    }

    #[tokio::test]
    async fn gemini_chat_stream_and_flash_thinking_budget_zero() {
        let server = MockServer::start().await;
        let router = test_router(&server);
        let sse = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Sa\"}]}}]}\n\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"wasdee\"}]}}],\"usageMetadata\":{\"promptTokenCount\":12,\"cachedContentTokenCount\":6,\"candidatesTokenCount\":3}}\n\n"
        );
        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash:streamGenerateContent"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(sse),
            )
            .expect(1)
            .mount(&server)
            .await;

        let flash = ModelRef::parse("gemini/gemini-2.5-flash").unwrap();
        let mut deltas = Vec::new();
        let (text, usage) = router
            .gemini_chat_stream(&flash, &[ChatMessage::user("hi")], |d| {
                deltas.push(d.to_string())
            })
            .await
            .unwrap();
        assert_eq!(text, "Sawasdee");
        assert_eq!(deltas, vec!["Sa", "wasdee"]);
        assert_eq!(usage.input_tokens, 12);
        assert_eq!(usage.cached_tokens, 6);
        assert_eq!(usage.output_tokens, 3);

        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash:generateContent"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{"content": {"parts": [{"text": "{}"}]}}],
                "usageMetadata": {"promptTokenCount": 5, "candidatesTokenCount": 1}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let schema = json!({"type": "object"});
        router
            .gemini_chat(
                &flash,
                &[ChatMessage::user("hi")],
                Some(&schema),
                StructuredOptions {
                    max_tokens: Some(320),
                    temperature: Some(0.0),
                    disable_thinking: true,
                },
            )
            .await
            .unwrap();

        let reqs = server.received_requests().await.unwrap();
        let body: Value = serde_json::from_slice(&reqs[1].body).unwrap();
        assert_eq!(body["generationConfig"]["maxOutputTokens"], 320);
        assert_eq!(body["generationConfig"]["temperature"], 0.0);
        assert_eq!(
            body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
            0
        );
    }

    #[test]
    fn sanitize_gemini_schema_strips_unsupported_fields_and_preserves_valid_subset() {
        fn contains_key(value: &Value, needle: &str) -> bool {
            match value {
                Value::Object(map) => {
                    map.contains_key(needle) || map.values().any(|v| contains_key(v, needle))
                }
                Value::Array(items) => items.iter().any(|v| contains_key(v, needle)),
                _ => false,
            }
        }

        let input = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": { "extra": { "type": "string" } },
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "program": {
                    "type": "string",
                    "enum": ["wc", "head", "tail", "git"],
                    "description": "Command"
                },
                "args": {
                    "type": "array",
                    "maxItems": 32,
                    "uniqueItems": true,
                    "items": {
                        "type": ["string", "null"],
                        "additionalProperties": false
                    }
                },
                "timeout_secs": {
                    "type": "integer",
                    "minimum": 1,
                    "maximum": 60,
                    "default": 20,
                    "examples": [10, 20],
                    "example": 15,
                    "exclusiveMinimum": 0
                },
                "nested": {
                    "anyOf": [
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "properties": {
                                "flag": { "const": true }
                            },
                            "required": ["flag", "missing_key"]
                        },
                        { "type": "null" }
                    ]
                }
            },
            "required": ["program", "nonexistent"]
        });

        let out = sanitize_gemini_schema(&input);
        for forbidden in [
            "additionalProperties",
            "$schema",
            "$defs",
            "uniqueItems",
            "exclusiveMinimum",
            "const",
            "default",
            "example",
            "examples",
        ] {
            assert!(
                !contains_key(&out, forbidden),
                "leaked `{forbidden}` in {out}"
            );
        }
        assert_eq!(out["type"], "object");
        assert_eq!(out["required"], json!(["program"]));
        assert_eq!(
            out["properties"]["program"]["enum"],
            json!(["wc", "head", "tail", "git"])
        );
        assert_eq!(out["properties"]["args"]["maxItems"], 32);
        assert_eq!(out["properties"]["args"]["items"]["type"], "string");
        assert_eq!(out["properties"]["args"]["items"]["nullable"], true);
        assert_eq!(out["properties"]["timeout_secs"]["minimum"], 1);
        assert_eq!(out["properties"]["timeout_secs"]["maximum"], 60);
        assert_eq!(out["properties"]["nested"]["nullable"], true);
        assert_eq!(
            out["properties"]["nested"]["anyOf"][0]["properties"]["flag"]["enum"],
            json!(["true"])
        );
        assert_eq!(
            out["properties"]["nested"]["anyOf"][0]["required"],
            json!(["flag"])
        );
    }

    #[tokio::test]
    async fn sanitize_gemini_repairs_nested_arrays_empty_objects_and_tool_turn_decls() {
        fn assert_valid_gemini_schema(node: &Value, path: &str) {
            let obj = node
                .as_object()
                .unwrap_or_else(|| panic!("{path}: schema must be object: {node}"));
            if let Some(ty) = obj.get("type").and_then(Value::as_str) {
                if ty == "array" {
                    let items = obj
                        .get("items")
                        .and_then(Value::as_object)
                        .unwrap_or_else(|| panic!("{path}: array missing items: {node}"));
                    let valid = items.get("type").and_then(Value::as_str).is_some()
                        || items
                            .get("anyOf")
                            .and_then(Value::as_array)
                            .is_some_and(|a| !a.is_empty());
                    assert!(valid, "{path}: array items missing type/anyOf: {node}");
                    assert_valid_gemini_schema(obj.get("items").unwrap(), &format!("{path}.items"));
                }
                if ty == "object" && !obj.contains_key("anyOf") {
                    assert!(
                        obj.get("properties")
                            .and_then(Value::as_object)
                            .is_some_and(|m| !m.is_empty()),
                        "{path}: object missing non-empty properties: {node}"
                    );
                }
            }
            if let Some(props) = obj.get("properties").and_then(Value::as_object) {
                for (k, v) in props {
                    assert_valid_gemini_schema(v, &format!("{path}.properties.{k}"));
                }
            }
            if let Some(branches) = obj.get("anyOf").and_then(Value::as_array) {
                for (i, b) in branches.iter().enumerate() {
                    assert_valid_gemini_schema(b, &format!("{path}.anyOf[{i}]"));
                }
            }
        }

        let server = MockServer::start().await;
        let router = test_router(&server);
        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash:generateContent"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{"content": {"parts": [{"text": "ok"}]}}],
                "usageMetadata": {"promptTokenCount": 3, "candidatesTokenCount": 1}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let raw_decls = vec![
            json!({
                "name": "third_party__matrix",
                "description": "Arbitrary nested array tool",
                "parameters": {
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "bare_1d": { "type": "array" },
                        "empty_items": { "type": "array", "items": {} },
                        "matrix_2d": { "type": "array", "items": { "type": "array" } },
                        "cube_3d": { "type": "array", "items": { "type": "array", "items": { "type": "array" } } },
                        "tuple_items": { "type": "array", "items": [{ "type": "integer" }, { "type": "string" }] },
                        "prefix_items": { "type": "array", "prefixItems": [{ "type": ["number", "null"] }] },
                        "free_obj": { "type": "object", "properties": {} },
                        "nullable_str": { "type": ["string", "null"], "default": "x", "examples": ["a"] }
                    }
                }
            }),
            json!({
                "name": "third_party__no_args",
                "description": "Zero-arg tool",
                "parameters": { "type": "object", "properties": {} }
            }),
        ];

        let model = ModelRef::parse("gemini/gemini-2.5-flash").unwrap();
        router
            .gemini_tool_turn(
                &model,
                &[],
                &[json!({"role": "user", "parts": [{"text": "hi"}]})],
                &raw_decls,
                None,
            )
            .await
            .unwrap();

        let reqs = server.received_requests().await.unwrap();
        let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
        let decls = body["tools"][0]["functionDeclarations"].as_array().unwrap();
        assert_eq!(decls.len(), 2);
        assert!(decls[1].get("parameters").is_none());

        let params = &decls[0]["parameters"];
        assert_valid_gemini_schema(params, "third_party__matrix.parameters");
        assert_eq!(params["properties"]["bare_1d"]["items"]["type"], "string");
        assert_eq!(
            params["properties"]["empty_items"]["items"]["type"],
            "string"
        );
        assert_eq!(
            params["properties"]["matrix_2d"]["items"]["items"]["type"],
            "string"
        );
        assert_eq!(
            params["properties"]["cube_3d"]["items"]["items"]["items"]["type"],
            "string"
        );
        assert_eq!(
            params["properties"]["tuple_items"]["items"]["type"],
            "integer"
        );
        assert_eq!(
            params["properties"]["prefix_items"]["items"]["type"],
            "number"
        );
        assert_eq!(
            params["properties"]["prefix_items"]["items"]["nullable"],
            true
        );
        assert_eq!(params["properties"]["free_obj"]["type"], "string");
        assert_eq!(params["properties"]["nullable_str"]["type"], "string");
        assert_eq!(params["properties"]["nullable_str"]["nullable"], true);
    }

    #[test]
    fn gemini_multimodal_contents_attach_inline_data_to_last_user_turn() {
        let msgs = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("first"),
            ChatMessage::assistant("reply"),
            ChatMessage::user("inspect screenshot"),
        ];
        let images = vec![ReferenceImageInput {
            bytes: b"jpeg-bytes".to_vec(),
            mime_type: "image/jpeg".into(),
            filename: "shot.jpg".into(),
        }];
        let built = build_gemini_contents(&msgs, &images);
        assert_eq!(built.len(), 3);
        assert_eq!(built[0]["parts"].as_array().unwrap().len(), 1);
        let parts = built[2]["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["text"], "inspect screenshot");
        assert_eq!(parts[1]["inlineData"]["mimeType"], "image/jpeg");
        assert!(
            parts[1]["inlineData"]["data"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
    }
}
