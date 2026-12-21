use super::{router::decode_b64, *};
use serde_json::json;
pub(super) struct Gemini<'a>(pub &'a Router);
impl ChatProvider for Gemini<'_> {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        self.0.gemini_chat(model, messages, None).await
    }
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

    fn gemini_auth(&self) -> Result<(&'static str, String), RouterError> {
        Ok(("x-goog-api-key", self.key("gemini")?.to_string()))
    }

    pub(super) async fn gemini_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: Option<&Value>,
    ) -> Result<(String, Usage), RouterError> {
        let system: Vec<&str> = messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.as_str())
            .collect();
        let contents: Vec<Value> = messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                let role = if m.role == Role::Assistant {
                    "model"
                } else {
                    "user"
                };
                json!({ "role": role, "parts": [{ "text": m.content }] })
            })
            .collect();
        let mut body = json!({ "contents": contents });
        if let Some(schema) = schema {
            body["generationConfig"] = json!({
                "responseMimeType": "application/json", "responseJsonSchema": schema
            });
        }
        if !system.is_empty() {
            body["systemInstruction"] = json!({ "parts": [{ "text": system.join("\n\n") }] });
        }
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let parts = v["candidates"][0]["content"]["parts"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
        let content: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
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
            body["tools"] = json!([{ "functionDeclarations": decls }]);
        }
        if let Some(temp) = temperature {
            body["generationConfig"] = json!({ "temperature": temp });
        }
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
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
        let fn_calls: Vec<ToolCall> = parts
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                let fc = p.get("functionCall")?;
                let name = fc.get("name")?.as_str()?.to_string();
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                Some(ToolCall {
                    id: format!("gemini_call_{idx}"),
                    name,
                    args,
                })
            })
            .collect();
        if !fn_calls.is_empty() {
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: content_obj.clone(),
                calls: fn_calls,
                usage,
            });
        }
        let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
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
        let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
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
            let text: String = resp_parts.iter().filter_map(|p| p["text"].as_str()).collect();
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
            return Err(Self::invalid(model, "empty embedding vector in Gemini response"));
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
}
