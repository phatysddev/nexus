//! Reassemble provider-native messages for the existing tool loop. Frame bytes
//! before decoding UTF-8 since HTTP chunks can split a code point.
use super::{ModelRef, Router, RouterError};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Set only for interactive calls. Background requests keep their JSON transport.
pub(crate) struct Sink {
    pub on_delta: fn(&str),
    pub on_fallback: fn(),
    pub visible: fn() -> bool,
}
tokio::task_local! {pub(crate) static SINK:Sink;}
pub(super) fn streaming() -> bool {
    SINK.try_with(|_| ()).is_ok()
}
pub(super) fn fallback() {
    let _ = SINK.try_with(|s| (s.on_fallback)());
}
pub(super) fn visible(raw: bool) -> bool {
    SINK.try_with(|s| (s.visible)()).unwrap_or(raw)
}

#[derive(Default)]
struct Frames {
    text: String,
    calls: BTreeMap<u64, Value>,
    parts: Vec<Value>,
    inputs: BTreeMap<u64, String>,
    usage: Value,
    seen: bool,
}

impl Frames {
    fn push(
        &mut self,
        model: &ModelRef,
        v: Value,
        emit: &mut impl FnMut(&str),
    ) -> Result<(), RouterError> {
        if !v["error"].is_null() || v["type"] == "error" {
            return Err(Router::invalid(model, "provider reported a stream error"));
        }
        let mut write = |s: &Value| {
            if let Some(s) = s.as_str().filter(|s| !s.is_empty()) {
                self.text.push_str(s);
                emit(s);
            }
        };
        match model.provider.as_str() {
            "openai" => {
                if !v["usage"].is_null() {
                    self.usage = v["usage"].clone();
                }
                let d = &v["choices"][0]["delta"];
                write(&d["content"]);
                for tc in d["tool_calls"].as_array().into_iter().flatten() {
                    let x = self
                        .calls
                        .entry(tc["index"].as_u64().unwrap_or_default())
                        .or_insert_with(|| json!({"type":"function","function":{}}));
                    if !tc["id"].is_null() {
                        x["id"] = tc["id"].clone();
                    }
                    for key in ["name", "arguments"] {
                        if let Some(fragment) = tc["function"][key].as_str() {
                            let field = &mut x["function"][key];
                            if let Value::String(s) = field {
                                s.push_str(fragment)
                            } else {
                                *field = json!(fragment)
                            }
                        }
                    }
                }
            }
            "gemini" => {
                if !v["usageMetadata"].is_null() {
                    self.usage = v["usageMetadata"].clone();
                }
                for p in v["candidates"][0]["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if p["thought"] != true {
                        write(&p["text"]);
                    }
                    self.parts.push(p.clone());
                }
            }
            "anthropic" => {
                let i = v["index"].as_u64().unwrap_or_default();
                match v["type"].as_str() {
                    Some("message_start") => self.usage = v["message"]["usage"].clone(),
                    Some("message_delta") => {
                        self.usage["output_tokens"] = v["usage"]["output_tokens"].clone()
                    }
                    Some("content_block_start") => {
                        let block = &v["content_block"];
                        write(&block["text"]);
                        self.calls.insert(i, block.clone());
                    }
                    Some("content_block_delta") => {
                        let d = &v["delta"];
                        write(&d["text"]);
                        if let Some(s) = d["partial_json"].as_str() {
                            self.inputs.entry(i).or_default().push_str(s);
                        }
                        if let Some(block) = self.calls.get_mut(&i) {
                            for k in ["text", "thinking", "signature"] {
                                if let Some(s) = d[k].as_str() {
                                    if let Value::String(t) = &mut block[k] {
                                        t.push_str(s)
                                    } else {
                                        block[k] = json!(s)
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            "ollama" => {
                write(&v["message"]["content"]);
                self.parts.extend(
                    v["message"]["tool_calls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .cloned(),
                );
                self.usage = v;
            }
            _ => return Err(RouterError::UnsupportedProvider(model.provider.clone())),
        }
        self.seen = true;
        Ok(())
    }

    fn finish(mut self, model: &ModelRef) -> Result<Value, RouterError> {
        if !self.seen || (self.text.is_empty() && self.parts.is_empty() && self.calls.is_empty()) {
            return Err(RouterError::Network {
                model: model.to_string(),
                message: "empty provider stream".into(),
            });
        }
        let mut msg = json!({"role":"assistant","content":self.text});
        Ok(match model.provider.as_str() {
            "openai" => {
                if !self.calls.is_empty() {
                    msg["tool_calls"] = json!(self.calls.into_values().collect::<Vec<_>>());
                }
                json!({"choices":[{"message":msg}],"usage":self.usage})
            }
            "anthropic" => {
                for (i, s) in self.inputs {
                    if !s.is_empty()
                        && let Some(block) = self.calls.get_mut(&i)
                    {
                        block["input"] = serde_json::from_str(&s)
                            .map_err(|_| Router::invalid(model, "invalid tool input"))?;
                    }
                }
                if self.calls.is_empty() {
                    self.calls
                        .insert(0, json!({"type":"text","text":self.text}));
                }
                json!({"content":self.calls.into_values().collect::<Vec<_>>(),"usage":self.usage})
            }
            "gemini" => {
                json!({"candidates":[{"content":{"role":"model","parts":self.parts}}],"usageMetadata":self.usage})
            }
            _ => {
                if !self.parts.is_empty() {
                    msg["tool_calls"] = Value::Array(self.parts);
                }
                self.usage["message"] = msg;
                self.usage
            }
        })
    }
}

pub(super) async fn read(
    model: &ModelRef,
    mut response: reqwest::Response,
    mut emit: impl FnMut(&str),
) -> Result<Value, RouterError> {
    if model.provider != "ollama"
        && response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("application/json"))
    {
        return response
            .json()
            .await
            .map_err(|_| Router::invalid(model, "invalid provider JSON"));
    }
    let mut frames = Frames::default();
    let mut pending = Vec::new();
    loop {
        let chunk = response.chunk().await.map_err(|_| RouterError::Network {
            model: model.to_string(),
            message: "provider stream interrupted".into(),
        })?;
        if let Some(bytes) = &chunk {
            pending.extend_from_slice(bytes)
        } else {
            pending.push(b'\n')
        }
        let mut start = 0;
        for (end, _) in pending.iter().enumerate().filter(|(_, b)| **b == b'\n') {
            let line = std::str::from_utf8(&pending[start..end])
                .map_err(|_| Router::invalid(model, "invalid stream encoding"))?
                .trim();
            start = end + 1;
            if line.is_empty() || line.starts_with([':', 'e', 'i', 'r']) {
                continue;
            }
            let data = line.strip_prefix("data:").unwrap_or(line).trim();
            if data == "[DONE]" {
                return frames.finish(model);
            }
            let v: Value = serde_json::from_str(data)
                .map_err(|_| Router::invalid(model, "invalid stream frame"))?;
            if !line.starts_with("data:") && model.provider != "ollama" {
                return Ok(v);
            }
            frames.push(model, v, &mut emit)?;
        }
        pending.drain(..start);
        if chunk.is_none() {
            break;
        }
    }
    frames.finish(model)
}

impl Router {
    pub(super) async fn tool_response(
        &self,
        model: &ModelRef,
        url: String,
        headers: &[(&str, String)],
        body: &Value,
    ) -> Result<Value, RouterError> {
        if SINK.try_with(|_| ()).is_err() {
            return self.post_json_headers(model, url, headers, body).await;
        }
        let mut body = body.clone();
        if model.provider != "gemini" {
            body["stream"] = json!(true);
        }
        if model.provider == "openai" {
            body["stream_options"] = json!({"include_usage":true});
        }
        let response = self.post_stream_headers(model, url, headers, &body).await?;
        let mut emitted = false;
        let result = read(model, response, |text| {
            emitted = true;
            let _ = SINK.try_with(|sink| (sink.on_delta)(text));
        })
        .await?;
        // Some compatible servers answer a streaming request with one JSON message.
        if !emitted {
            let forward = |text: &str| {
                let _ = SINK.try_with(|sink| (sink.on_delta)(text));
            };
            if let Some(text) = result["choices"][0]["message"]["content"].as_str() {
                forward(text);
            }
            for part in result["candidates"][0]["content"]["parts"]
                .as_array()
                .or_else(|| result["content"].as_array())
                .into_iter()
                .flatten()
            {
                if part["thought"] != true
                    && let Some(text) = part["text"].as_str()
                {
                    forward(text);
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anthropic_tool_input_is_silent_and_reassembled() {
        let model = ModelRef {
            provider: "anthropic".into(),
            model: "fixture".into(),
        };
        let mut frames = Frames::default();
        let mut text = String::new();
        for frame in [
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","name":"read","id":"t"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"partial_json":"{\"a\":"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"partial_json":"1}"}}),
        ] {
            frames
                .push(&model, frame, &mut |s| text.push_str(s))
                .unwrap();
        }
        assert!(text.is_empty());
        assert_eq!(
            frames.finish(&model).unwrap()["content"][0]["input"],
            json!({"a":1})
        );
    }
}
