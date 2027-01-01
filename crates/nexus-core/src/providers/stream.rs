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
    pub model_started: fn(&ModelRef),
    pub limit_reached: fn() -> bool,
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

pub(super) fn model_started(model: &ModelRef) {
    let _ = SINK.try_with(|sink| (sink.model_started)(model));
}

pub(super) fn limit_reached() -> bool {
    SINK.try_with(|sink| (sink.limit_reached)())
        .unwrap_or(false)
}

/// Only complete JSON objects may reach the tool dispatcher. A missing field is
/// valid for zero-argument native tools, but an explicit empty string is not.
pub(super) fn arguments(model: &ModelRef, value: Option<&Value>) -> Result<Value, RouterError> {
    let value = match value {
        None => return Ok(json!({})),
        Some(Value::String(s)) => serde_json::from_str(s).map_err(|_| {
            Router::invalid(
                model,
                "Invalid tool arguments: incomplete or malformed JSON object",
            )
        })?,
        Some(v) => v.clone(),
    };
    if !value.is_object() {
        return Err(Router::invalid(
            model,
            "Invalid tool arguments: expected a JSON object",
        ));
    }
    Ok(value)
}

fn append_args(model: &ModelRef, target: &mut Value, fragment: &Value) -> Result<(), RouterError> {
    match (target, fragment) {
        (v @ Value::Null, f) => *v = f.clone(),
        (Value::String(s), Value::String(f)) => s.push_str(f),
        (Value::Object(obj), Value::Object(fields)) => {
            for (k, v) in fields {
                match (obj.get_mut(k), v) {
                    (Some(Value::String(old)), Value::String(new)) => old.push_str(new),
                    (Some(old), new) if old != new => {
                        return Err(Router::invalid(
                            model,
                            "Conflicting tool argument fragments",
                        ));
                    }
                    _ => {
                        obj.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        _ => {
            return Err(Router::invalid(
                model,
                "Inconsistent tool argument fragments",
            ));
        }
    }
    Ok(())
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

fn merge_call(
    model: &ModelRef,
    calls: &mut BTreeMap<u64, Value>,
    tc: &Value,
) -> Result<(), RouterError> {
    let id = tc["id"].as_str().filter(|s| !s.is_empty());
    let known = id.and_then(|id| calls.iter().find(|(_, c)| c["id"] == id).map(|(i, _)| *i));
    let index = tc["index"]
        .as_u64()
        .or_else(|| tc["function"]["index"].as_u64());
    if known.is_some() && index.is_some() && known != index {
        return Err(Router::invalid(model, "Conflicting streamed tool index"));
    }
    let function = &tc["function"];
    let slot = if let Some(i) = index.or(known) {
        i
    } else if id.is_some()
        || calls.is_empty()
        || (model.provider == "ollama"
            && function["name"].is_string()
            && function["arguments"].is_object())
    {
        calls
            .last_key_value()
            .map_or(0, |(i, _)| i.saturating_add(1))
    } else if calls.len() == 1 {
        calls.first_key_value().map_or(0, |(i, _)| *i)
    } else {
        return Err(Router::invalid(
            model,
            "Ambiguous streamed tool call without index or id",
        ));
    };
    let call = calls
        .entry(slot)
        .or_insert_with(|| json!({"type":"function","function":{}}));
    if let Some(id) = id {
        if call["id"].is_string() && call["id"] != id {
            return Err(Router::invalid(model, "Conflicting streamed tool id"));
        }
        call["id"] = json!(id);
    }
    if let Some(name) = function["name"].as_str() {
        let old = call["function"]["name"].as_str().unwrap_or_default();
        if old != name {
            call["function"]["name"] = json!(format!("{old}{name}"));
        }
    }
    if let Some(fragment) = function.get("arguments") {
        append_args(model, &mut call["function"]["arguments"], fragment)?;
    }
    Ok(())
}

fn gemini_part(model: &ModelRef, parts: &mut Vec<Value>, p: &Value) -> Result<(), RouterError> {
    let Some(mut fc) = p.get("functionCall").cloned() else {
        parts.push(p.clone());
        return Ok(());
    };
    // Gemini may send string leaves incrementally. Only coalesce flat object
    // fields here. Reject unsupported paths rather than executing partial input.
    if let Some(deltas) = fc.get("partialArgs").cloned() {
        let mut args = json!({});
        for field in deltas
            .as_array()
            .ok_or_else(|| Router::invalid(model, "Invalid Gemini partialArgs"))?
        {
            let key = field["jsonPath"]
                .as_str()
                .and_then(|v| v.strip_prefix("$."))
                .filter(|k| !k.is_empty() && !k.contains(['.', '[', ']']))
                .ok_or_else(|| Router::invalid(model, "Unsupported Gemini argument path"))?;
            let value = ["stringValue", "numberValue", "boolValue"]
                .iter()
                .find_map(|k| field.get(*k))
                .ok_or_else(|| Router::invalid(model, "Invalid Gemini argument value"))?;
            append_args(model, &mut args, &json!({(key):value}))?;
        }
        if let Some(map) = fc.as_object_mut() {
            map.remove("partialArgs");
            if deltas
                .as_array()
                .and_then(|d| d.last())
                .is_some_and(|field| field["willContinue"] == true)
            {
                map.insert("willContinue".into(), json!(true));
            }
        }
        append_args(model, &mut fc["args"], &args)?;
    }
    let id = fc["id"].as_str();
    let index = fc["index"].as_u64().or_else(|| p["index"].as_u64());
    let prior = parts.iter().rposition(|part| {
        let prev = &part["functionCall"];
        if prev.is_null() {
            return false;
        }
        if let Some(id) = id {
            return prev["id"] == id;
        }
        if let Some(i) = index {
            return prev["index"] == i || part["index"] == i;
        }
        fc["name"].is_null()
            || (prev["name"] == fc["name"]
                && (prev["willContinue"] == true
                    || prev["args"].is_string()
                    || prev["args"].is_null()))
    });
    if let Some(i) = prior {
        let part = &mut parts[i];
        if let Some(signature) = p.get("thoughtSignature") {
            part["thoughtSignature"] = signature.clone();
        }
        let old = &mut part["functionCall"];
        if fc["name"].is_string() && old["name"] != fc["name"] {
            return Err(Router::invalid(model, "Conflicting Gemini function names"));
        }
        if let Some(fragment) = fc.get("args") {
            append_args(model, &mut old["args"], fragment)?;
        }
        old["willContinue"] = fc["willContinue"].clone();
    } else {
        let mut part = p.clone();
        part["functionCall"] = fc;
        parts.push(part);
    }
    Ok(())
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
                    merge_call(model, &mut self.calls, tc)?;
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
                    gemini_part(model, &mut self.parts, p)?;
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
                for tc in v["message"]["tool_calls"].as_array().into_iter().flatten() {
                    merge_call(model, &mut self.calls, tc)?;
                }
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
                    let block = self
                        .calls
                        .get_mut(&i)
                        .ok_or_else(|| Router::invalid(model, "Missing Anthropic tool block"))?;
                    block["input"] = arguments(model, Some(&Value::String(s)))?;
                }
                if self.calls.is_empty() {
                    self.calls
                        .insert(0, json!({"type":"text","text":self.text}));
                }
                json!({"content":self.calls.into_values().collect::<Vec<_>>(),"usage":self.usage})
            }
            "gemini" => {
                for p in &mut self.parts {
                    if let Some(fc) = p.get_mut("functionCall") {
                        if fc["willContinue"] == true || fc.get("partialArgs").is_some() {
                            return Err(Router::invalid(model, "Incomplete Gemini tool arguments"));
                        }
                        fc["args"] = arguments(model, fc.get("args"))?;
                        if let Some(o) = fc.as_object_mut() {
                            o.remove("index");
                            o.remove("willContinue");
                        }
                    }
                }
                json!({"candidates":[{"content":{"role":"model","parts":self.parts}}],"usageMetadata":self.usage})
            }
            _ => {
                if !self.calls.is_empty() {
                    msg["tool_calls"] = Value::Array(self.calls.into_values().collect());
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
            if limit_reached() {
                return Err(Router::invalid(model, "chat response limit reached"));
            }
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
        if limit_reached() {
            return Err(Router::invalid(model, "chat response limit reached"));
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

    #[tokio::test]
    async fn fragmented_compass_sse_preserves_utf8_ids_and_arguments() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for provider in ["openai", "gemini"] {
            let model = ModelRef {
                provider: provider.into(),
                model: "fixture".into(),
            };
            let name = "builtin__image_generate";
            let fragments = [r#"{"prompt":"เข็ม"#, r#"ทิศ","aspect_ratio":"1:1"}"#];
            let frames = if provider == "openai" {
                vec![
                    json!({"choices":[{"delta":{"tool_calls":[{"id":"c","index":2,"function":{"name":name,"arguments":fragments[0]}}]}}]}),
                    json!({"choices":[{"delta":{"tool_calls":[{"index":2,"function":{"arguments":fragments[1]}}]},"finish_reason":"tool_calls"}]}),
                ]
            } else {
                vec![
                    json!({"candidates":[{"content":{"parts":[{"thoughtSignature":"opaque","functionCall":{"name":name,"id":"c","index":2,"args":fragments[0]}}]}}]}),
                    json!({"candidates":[{"content":{"parts":[{"functionCall":{"index":2,"args":fragments[1]}}]}}]}),
                ]
            };
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = async {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 1024];
                assert!(socket.read(&mut buf).await.unwrap() > 0);
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
                let mut body = format!("data: {}\n\ndata: {}", frames[0], frames[1]);
                if provider == "openai" {
                    body.push_str("\n\ndata: [DONE]\n\n");
                }
                for bytes in body.as_bytes().chunks(5) {
                    socket.write_all(bytes).await.unwrap();
                }
            };
            let client = async {
                let resp = reqwest::Client::builder()
                    .no_proxy()
                    .build()
                    .unwrap()
                    .get(format!("http://{addr}"))
                    .send()
                    .await
                    .unwrap();
                read(&model, resp, |_| {
                    panic!("tool arguments must remain private")
                })
                .await
                .unwrap()
            };
            let (_, result) = tokio::join!(server, client);
            let expected = json!({"prompt":"เข็มทิศ","aspect_ratio":"1:1"});
            if provider == "openai" {
                let call = &result["choices"][0]["message"]["tool_calls"][0];
                assert_eq!(call["id"], "c");
                assert_eq!(
                    arguments(&model, call["function"].get("arguments")).unwrap(),
                    expected
                );
            } else {
                let parts = result["candidates"][0]["content"]["parts"]
                    .as_array()
                    .unwrap();
                assert_eq!(parts.len(), 1);
                assert_eq!(parts[0]["thoughtSignature"], "opaque");
                assert_eq!(parts[0]["functionCall"]["args"], expected);
            }
        }
    }

    #[test]
    fn malformed_inputs_are_not_empty_objects() {
        let model = ModelRef {
            provider: "ollama".into(),
            model: "fixture".into(),
        };
        for value in [
            json!(" "),
            json!("{"),
            json!("not json"),
            json!(null),
            json!([]),
        ] {
            assert!(arguments(&model, Some(&value)).is_err());
        }
    }

    #[test]
    fn interleaved_calls_keep_separate_buffers_and_reject_conflicts() {
        for provider in ["openai", "ollama"] {
            let model = ModelRef {
                provider: provider.into(),
                model: "fixture".into(),
            };
            let mut calls = BTreeMap::new();
            for (i, id) in [(0, "a"), (1, "b")] {
                merge_call(&model,&mut calls,&json!({"index":i,"id":id,"function":{"name":"builtin__image_generate","arguments":"{\"prompt\":\""}})).unwrap();
            }
            merge_call(
                &model,
                &mut calls,
                &json!({"id":"b","function":{"arguments":"second\"}"}}),
            )
            .unwrap();
            merge_call(
                &model,
                &mut calls,
                &json!({"index":0,"function":{"arguments":"first\"}"}}),
            )
            .unwrap();
            for (i, value) in [(0, "first"), (1, "second")] {
                assert_eq!(
                    arguments(&model, calls[&i]["function"].get("arguments")).unwrap()["prompt"],
                    value
                );
            }
            assert!(merge_call(&model, &mut calls, &json!({"index":1,"id":"a"})).is_err());
        }
    }

    #[test]
    fn gemini_partial_string_fields_require_final_fragment() {
        let model = ModelRef {
            provider: "gemini".into(),
            model: "fixture".into(),
        };
        let mut frames = Frames::default();
        for (part, more) in [("เข็ม", true), ("ทิศ", false)] {
            gemini_part(
                &model,
                &mut frames.parts,
                &json!({"functionCall":{"name":"builtin__image_generate",
                "partialArgs":[{"jsonPath":"$.prompt","stringValue":part,"willContinue":more}]}}),
            )
            .unwrap();
            frames.seen = true;
            if more {
                let partial = Frames {
                    parts: frames.parts.clone(),
                    seen: true,
                    ..Default::default()
                };
                assert!(partial.finish(&model).is_err());
            }
        }
        let result = frames.finish(&model).unwrap();
        assert_eq!(
            result["candidates"][0]["content"]["parts"][0]["functionCall"]["args"]["prompt"],
            "เข็มทิศ"
        );
    }
}
