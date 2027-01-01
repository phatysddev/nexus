//! One sink per interactive future, including nested native-agent and tool calls.
//! Task-local scope is dropped on cancellation and never inherited by spawned jobs.
use super::ChatDeltaEvent;
use crate::redact::{ChatRedactor, redact};
use crate::scheduler::{EventEmitter, RuntimeEvent};
use serde::Serialize;
use std::{cell::RefCell, sync::Arc, time::Instant};

#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Thinking,
    Routing,
    ToolCall,
    GeneratingImage,
    AwaitingApproval,
    Responding,
}
#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Running,
    Done,
    WaitingApproval,
    Error,
}
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatActivityStepEvent {
    request_id: String,
    thread_id: String,
    step_id: String,
    index: usize,
    kind: Kind,
    status: Status,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
}

#[cfg(test)]
impl ChatActivityStepEvent {
    pub(crate) fn request_id(&self) -> &str {
        &self.request_id
    }
    pub(crate) fn thread_id(&self) -> &str {
        &self.thread_id
    }
    pub(crate) fn kind(&self) -> Kind {
        self.kind
    }
    pub(crate) fn status(&self) -> Status {
        self.status
    }
    pub(crate) fn label(&self) -> &str {
        &self.label
    }
    pub(crate) fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

pub struct Turn {
    request: String,
    thread: String,
    events: Arc<dyn EventEmitter>,
    start: Instant,
    since: Instant,
    steps: Vec<ChatActivityStepEvent>,
    filter: ChatRedactor,
    ttft: Option<u64>,
    visible: bool,
    suppress_text: bool,
    capture: Option<super::chat_service::ChatCapture>,
    raw_output: String,
    safe_output: String,
    limit_reached: bool,
    model: String,
}
tokio::task_local! {static TURN:RefCell<Turn>;}
fn ms(t: Instant) -> u64 {
    t.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}
impl Turn {
    fn finish(&mut self, status: Status, detail: Option<&str>) {
        if let Some(s) = self
            .steps
            .last_mut()
            .filter(|s| s.status == Status::Running)
        {
            s.duration_ms = Some(ms(self.since));
            s.status = status;
            if status == Status::WaitingApproval {
                s.kind = Kind::AwaitingApproval;
            }
            let next_detail = detail
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .or_else(|| (status == Status::Error).then_some("Execution failed"));
            if let Some(d) = next_detail {
                s.detail = Some(redact(d).chars().take(240).collect());
            }
            self.events.emit(RuntimeEvent::ChatActivityStep(s));
        }
    }
    fn begin(&mut self, kind: Kind, label: &str, tool: Option<&str>) {
        self.begin_with_detail(kind, label, None, tool);
    }
    fn begin_with_detail(
        &mut self,
        kind: Kind,
        label: &str,
        detail: Option<&str>,
        tool: Option<&str>,
    ) {
        self.finish(Status::Done, None);
        let index = self.steps.len() + 1;
        self.since = Instant::now();
        let clean_detail = detail
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| redact(d).chars().take(240).collect());
        let step = ChatActivityStepEvent {
            request_id: self.request.clone(),
            thread_id: self.thread.clone(),
            step_id: format!("{}-{index}", self.request),
            index,
            kind,
            status: Status::Running,
            label: redact(label).into_owned(),
            tool_name: tool.map(|t| redact(t).into_owned()),
            detail: clean_detail,
            duration_ms: None,
        };
        self.events.emit(RuntimeEvent::ChatActivityStep(&step));
        self.steps.push(step);
    }
    fn step_done(&mut self, kind: Kind, label: &str, detail: Option<&str>, tool: Option<&str>) {
        self.finish(Status::Done, None);
        let index = self.steps.len() + 1;
        let clean_detail = detail
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| redact(d).chars().take(240).collect());
        let step = ChatActivityStepEvent {
            request_id: self.request.clone(),
            thread_id: self.thread.clone(),
            step_id: format!("{}-{index}", self.request),
            index,
            kind,
            status: Status::Done,
            label: redact(label).into_owned(),
            tool_name: tool.map(|t| redact(t).into_owned()),
            detail: clean_detail,
            duration_ms: None,
        };
        self.events.emit(RuntimeEvent::ChatActivityStep(&step));
        self.steps.push(step);
    }
    fn send(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let text = if self.capture.is_some() {
            let remaining = MAX_CHAT_BYTES - self.safe_output.len();
            if text.len() > remaining {
                self.limit_reached = true;
            }
            let text = &text[..text.floor_char_boundary(remaining.min(text.len()))];
            self.safe_output.push_str(text);
            text
        } else {
            text
        };
        if text.is_empty() {
            return;
        }
        self.visible = true;
        self.events.emit(RuntimeEvent::ChatDelta(ChatDeltaEvent {
            request_id: &self.request,
            thread_id: &self.thread,
            delta: text,
            message_id: self
                .capture
                .as_ref()
                .and_then(|capture| capture.target.as_ref())
                .map(|target| target.id.as_str()),
        }));
    }
}
pub async fn scope<T>(
    request: String,
    thread: String,
    events: Arc<dyn EventEmitter>,
    temporary: bool,
    f: impl Future<Output = T>,
) -> T {
    scope_inner(request, thread, events, temporary, true, f).await
}
pub async fn scope_approval<T>(
    request: String,
    thread: String,
    events: Arc<dyn EventEmitter>,
    temporary: bool,
    f: impl Future<Output = T>,
) -> T {
    scope_inner(request, thread, events, temporary, false, f).await
}
async fn scope_inner<T>(
    request: String,
    thread: String,
    events: Arc<dyn EventEmitter>,
    temporary: bool,
    emit_initial_thinking: bool,
    f: impl Future<Output = T>,
) -> T {
    let start = Instant::now();
    let mut turn = Turn {
        request,
        thread,
        events,
        start,
        since: start,
        steps: vec![],
        filter: ChatRedactor::default(),
        ttft: None,
        visible: false,
        suppress_text: false,
        capture: None,
        raw_output: String::new(),
        safe_output: String::new(),
        limit_reached: false,
        model: String::new(),
    };
    if emit_initial_thinking {
        turn.begin(Kind::Thinking, "Thinking", None);
    }
    use crate::providers::stream::{SINK, Sink};
    let sink = Sink {
        on_delta: delta,
        on_fallback: fallback,
        visible,
        model_started: stream_model,
        limit_reached,
    };
    let work = crate::storage::usage_repo::EPHEMERAL.scope(temporary, f);
    TURN.scope(RefCell::new(turn), SINK.scope(sink, work)).await
}
fn update(f: impl FnOnce(&mut Turn)) {
    let _ = TURN.try_with(|s| f(&mut s.borrow_mut()));
}
pub fn active() -> bool {
    TURN.try_with(|_| ()).is_ok()
}
pub fn visible() -> bool {
    TURN.try_with(|s| s.borrow().visible).unwrap_or(false)
}
pub fn id() -> String {
    TURN.try_with(|s| s.borrow().request.clone())
        .unwrap_or_default()
}
pub fn routing() {
    update(|s| s.begin(Kind::Routing, "Routing", None));
}
pub fn routed() {
    update(|s| {
        if s.steps.last().is_some_and(|x| x.kind == Kind::Routing) {
            s.begin(Kind::Thinking, "Thinking", None)
        }
    });
}
pub fn fallback() {
    update(|s| {
        s.filter = ChatRedactor::default();
        s.ttft = None;
        s.begin(Kind::Thinking, "Switching to fallback model", None)
    });
}
/// Failed image turns must not publish an unverified success during synthesis.
pub fn suppress_text(suppress: bool) {
    update(|s| {
        s.suppress_text = suppress;
        if suppress {
            s.filter = ChatRedactor::default();
        }
    });
}
pub(super) fn capture_chat(capture: super::chat_service::ChatCapture) {
    update(|turn| turn.capture = Some(capture));
}

fn stream_model(model: &crate::providers::ModelRef) {
    update(|turn| {
        if turn.capture.is_some() {
            turn.model = redact(&model.to_string()).into_owned();
        }
    });
}

pub(super) fn limit_reached() -> bool {
    TURN.try_with(|turn| turn.borrow().limit_reached)
        .unwrap_or(false)
}

pub(super) fn stopped_chat() -> Option<(super::chat_service::ChatCapture, super::ChatOutput)> {
    TURN.try_with(|turn| {
        let mut turn = turn.borrow_mut();
        // A streaming redactor can hold back a short suffix until it knows the
        // suffix is not the start of a secret. Flush it on cancellation too,
        // before the partial response is handed to the chat persistence path.
        let tail = turn.filter.finish();
        turn.send(&tail);
        let capture = turn.capture.take()?;
        if turn.safe_output.trim().is_empty() && capture.target.is_none() && !turn.limit_reached {
            return None;
        }
        let notice = if turn.limit_reached {
            "Stopped automatically: response size or repetition limit reached"
        } else {
            "Stopped"
        };
        turn.finish(Status::Done, None);
        let out = super::ChatOutput {
            content: std::mem::take(&mut turn.safe_output),
            model: turn.model.clone(),
            steps: turn.steps.clone(),
            ttft_ms: turn.ttft,
            total_ms: Some(ms(turn.start)),
            status_message: Some(notice.into()),
            completion_status: Some(super::chat_service::CompletionStatus::Stopped),
            ..Default::default()
        };
        Some((capture, out))
    })
    .ok()
    .flatten()
}

pub(super) const MAX_CHAT_BYTES: usize = 120_000;
const SAMPLE_BYTES: usize = 256;

fn repeats_at_sample(bytes: &[u8]) -> bool {
    // Test short periods at fixed byte offsets, independent of HTTP chunk boundaries.
    // The consecutive blocks must match byte-for-byte, including UTF-8.
    (1..=512.min(bytes.len() / 24)).any(|length| {
        // Short runs such as Markdown separators must not trigger the guard.
        let span = length * 24.max(1024usize.div_ceil(length));
        if span > bytes.len() {
            return false;
        }
        let blocks = bytes[bytes.len() - span..].rchunks_exact(length);
        let last = &bytes[bytes.len() - length..];
        blocks.skip(1).all(|block| block == last)
    })
}

pub(super) fn check_final_size(text: &str) {
    if text.len() > MAX_CHAT_BYTES && !visible() && !limit_reached() {
        delta(text);
    }
}

pub fn delta(text: &str) {
    if text.is_empty() {
        return;
    }
    update(|s| {
        if s.suppress_text {
            return;
        }
        s.ttft.get_or_insert_with(|| ms(s.start));
        if !s
            .steps
            .last()
            .is_some_and(|x| x.kind == Kind::Responding && x.status == Status::Running)
        {
            s.begin(Kind::Responding, "Writing response", None);
        }
        let mut end = text.len();
        if s.capture.is_some() {
            if s.limit_reached {
                return;
            }
            let previous = s.raw_output.len();
            end = text.floor_char_boundary(end.min(MAX_CHAT_BYTES - previous));
            s.raw_output.push_str(&text[..end]);
            let first_sample = (previous / SAMPLE_BYTES + 1) * SAMPLE_BYTES;
            for sample in (first_sample..=s.raw_output.len()).step_by(SAMPLE_BYTES) {
                if repeats_at_sample(&s.raw_output.as_bytes()[..sample]) {
                    end = text.floor_char_boundary(sample - previous);
                    s.limit_reached = true;
                    break;
                }
            }
            s.limit_reached |= end < text.len() || s.raw_output.len() == MAX_CHAT_BYTES;
        }
        let safe = s.filter.push(&text[..end]);
        s.send(&safe);
    });
}
pub fn tool(name: &str, server: &str) {
    let label = match name {
        "brain_search" => "Searching Personal Brain",
        "brain_read" => "Reading note",
        "brain_write" => "Saving note",
        "shell_run" => "Running project command",
        "image_generate" => "Preparing image",
        "image_edit" => "Preparing image edit",
        _ if server == "gmail" => "Checking Gmail",
        _ if server == "google-sheets" => "Querying Google Sheets",
        _ => &format!("Calling tool · {}", name.replace('_', " ")),
    };
    update(|s| s.begin(Kind::ToolCall, label, Some(name)));
}
pub fn image(edit: bool) {
    update(|s| {
        let name = if edit { "image_edit" } else { "image_generate" };
        let label = if edit {
            "Editing image"
        } else {
            "Generating image"
        };
        if let Some(step) = s
            .steps
            .last_mut()
            .filter(|x| x.status == Status::Running && x.tool_name.as_deref() == Some(name))
        {
            step.label = label.into();
            step.kind = Kind::GeneratingImage;
            s.events.emit(RuntimeEvent::ChatActivityStep(step));
        } else {
            s.begin(Kind::GeneratingImage, label, Some(name));
        }
    });
}
pub fn finish(status: Status, detail: Option<&str>) {
    update(|s| s.finish(status, detail));
}
pub fn finish_flush(status: Status, detail: Option<&str>) {
    update(|s| {
        if status == Status::Done {
            let tail = s.filter.finish();
            s.send(&tail);
        }
        s.finish(status, detail);
    });
}
pub fn step_done(kind: Kind, label: &str, detail: Option<&str>, tool: Option<&str>) {
    update(|s| s.step_done(kind, label, detail, tool));
}
pub fn analyzing_image(model: &str) {
    update(|s| {
        s.begin_with_detail(
            Kind::Thinking,
            "Analyzing image",
            Some(model),
            Some("vision_analysis"),
        )
    });
}
pub fn snapshot() -> Vec<ChatActivityStepEvent> {
    TURN.try_with(|turn| turn.borrow().steps.clone())
        .unwrap_or_default()
}
pub fn variant_steps(waiting: bool) -> Vec<ChatActivityStepEvent> {
    TURN.try_with(|turn| {
        let mut s = turn.borrow_mut();
        if waiting {
            s.begin(Kind::AwaitingApproval, "Awaiting approval", None);
            s.finish(Status::WaitingApproval, None);
        } else {
            s.finish(Status::Done, None);
        }
        s.steps.clone()
    })
    .unwrap_or_default()
}
pub fn complete(out: &mut super::ChatOutput) {
    update(|s| {
        let tail = s.filter.finish();
        s.send(&tail);
        if (!out.pending_approvals.is_empty()
            || out
                .agent_run
                .as_ref()
                .is_some_and(|r| !r.pending_approvals.is_empty())
            || out
                .variants_run
                .as_ref()
                .is_some_and(|r| !r.pending_approvals.is_empty())
            || out
                .goal_result
                .as_ref()
                .is_some_and(|r| r.pending_approval.is_some()))
            && !s.steps.iter().any(|x| x.status == Status::WaitingApproval)
        {
            s.begin(Kind::AwaitingApproval, "Awaiting approval", None);
            s.finish(Status::WaitingApproval, None);
        }
        s.finish(Status::Done, None);
        out.steps = s.steps.clone();
        out.ttft_ms = s.ttft;
        out.content = redact(&out.content).into_owned();
        if let Some(run) = &mut out.agent_run {
            run.content = redact(&run.content).into_owned();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::NexusRuntime;
    #[derive(Default)]
    struct Events(std::sync::Mutex<Vec<String>>, tokio::sync::Notify);
    impl EventEmitter for Events {
        fn emit(&self, event: RuntimeEvent<'_>) {
            let entry = match event {
                RuntimeEvent::ChatActivityStep(step) => {
                    format!("{:?}:{:?}", step.kind, step.status)
                }
                RuntimeEvent::ChatDelta(delta) => {
                    self.1.notify_one();
                    if let Some(message) = delta.message_id {
                        format!(
                            "{}:{}:{message}:{}",
                            delta.request_id, delta.thread_id, delta.delta
                        )
                    } else {
                        format!("{}:{}:{}", delta.request_id, delta.thread_id, delta.delta)
                    }
                }
                _ => return,
            };
            self.0.lock().unwrap().push(entry);
        }
        fn notify(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    #[tokio::test]
    async fn stop_drops_inflight_work_and_isolates_partial_text() {
        let dir = tempfile::tempdir().unwrap();
        let events = Arc::new(Events::default());
        let rt = NexusRuntime::at(
            crate::config::NexusPaths::from_root(dir.path()),
            events.clone(),
        )
        .unwrap();
        let work = async {
            delta("partial");
            rt.stop_chat("req".into(), "other".into());
            assert!(
                !rt.chat_tokens.lock().unwrap()[&("req".into(), "thread".into())].is_cancelled()
            );
            rt.stop_chat("req".into(), "thread".into());
            std::future::pending::<()>().await;
            delta("late");
            Ok(())
        };
        let result = rt
            .interactive_request("req".into(), "thread".into(), false, work)
            .await;
        assert!(matches!(
            result,
            Err(crate::NexusError::EmergencyStopped(_))
        ));
        assert!(rt.chat_tokens.lock().unwrap().is_empty());
        let log = events.0.lock().unwrap();
        assert!(log.iter().any(|e| e == "req:thread:partial"));
        assert_eq!(log.last().unwrap(), "Responding:Error");
    }

    async fn chat_fixture(
        tools: bool,
    ) -> (
        tempfile::TempDir,
        tokio::net::TcpListener,
        Arc<Events>,
        NexusRuntime,
    ) {
        use crate::config::{NexusConfig, NexusPaths, ProviderConfig};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut cfg = NexusConfig::default();
        cfg.providers.insert(
            "openai".into(),
            ProviderConfig {
                base_url: Some(format!("http://{}", listener.local_addr().unwrap())),
                api_key: Some("fixture".into()),
                ..Default::default()
            },
        );
        cfg.models.primary = Some("openai/gpt-4o-mini".into());
        cfg.chat.enable_builtin_tools = tools;
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        std::fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
        let events = Arc::new(Events::default());
        let rt = NexusRuntime::at(paths, events.clone()).unwrap();
        (dir, listener, events, rt)
    }

    async fn serve_sse(
        listener: &tokio::net::TcpListener,
        text: &str,
        done: bool,
    ) -> serde_json::Value {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let (socket, _) = listener.accept().await.unwrap();
        let mut socket = BufReader::new(socket);
        let mut length = 0;
        loop {
            let mut line = String::new();
            assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; length];
        socket.read_exact(&mut body).await.unwrap();
        let request = serde_json::from_slice(&body).unwrap();
        let data = serde_json::json!({"choices":[{"delta":{"content":text}}]});
        socket.write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {data}\n\n").as_bytes(),
        ).await.unwrap();
        if done {
            socket.write_all(b"data: [DONE]\n\n").await.unwrap();
        } else {
            assert_eq!(socket.read(&mut [0; 1]).await.unwrap(), 0);
        }
        request
    }

    fn chat_input(temporary: bool) -> crate::services::ChatInput {
        crate::services::ChatInput {
            conversation_id: "t".into(),
            auto_route: Some(false),
            messages: vec![crate::providers::ChatMessage::user("hello")],
            temporary,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn cancellation_and_continuation_conserve_the_message_and_respect_temporary_chat() {
        use crate::providers::ChatMessage;
        use crate::services::chat_service::CompletionStatus;

        for temporary in [false, true] {
            let (_dir, listener, events, rt) = chat_fixture(true).await;
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                let stop = async {
                    events.1.notified().await;
                    rt.stop_chat("r".into(), "t".into());
                };
                let (request, (), out) = tokio::join!(
                    serve_sse(&listener, "partial sk-test", false),
                    stop,
                    rt.chat_request(chat_input(temporary), Some("r".into())),
                );
                assert_eq!(request["max_tokens"], 8192);
                let stopped = out.unwrap();
                assert_eq!(stopped.completion_status, Some(CompletionStatus::Stopped));
                assert_eq!(stopped.content, "partial [REDACTED]");
                // The stop path flushes the redactor's buffered suffix as a second delta.
                // Consume its notification before using the same Notify for the next run.
                events.1.notified().await;
                let id = stopped.message_id.unwrap();
                let saved = rt.get_chat_thread("t".into()).unwrap();
                if temporary {
                    assert!(saved.is_none());
                } else {
                    let thread = saved.unwrap();
                    assert_eq!(thread.messages.len(), 2);
                    assert_eq!(thread.messages[1].id, id);
                    assert_eq!(thread.messages[1].content, "partial [REDACTED]");
                    assert_eq!(thread.messages[1].metadata["completionStatus"], "stopped");
                    assert_eq!(thread.messages[1].metadata["model"], "openai/gpt-4o-mini");
                    assert_eq!(thread.messages[1].metadata["sourcePrompt"], "hello");
                    assert!(
                        !thread.messages[1].metadata["steps"]
                            .as_array()
                            .unwrap()
                            .is_empty()
                    );
                    let last_activity = crate::storage::sqlite::now_unix() - 30;
                    rt.db
                        .lock()
                        .unwrap()
                        .conn()
                        .execute(
                            "UPDATE chat_threads SET last_activity_at = ?1 WHERE id = 't'",
                            [last_activity],
                        )
                        .unwrap();
                    rt.save_chat_thread_draft("t".into(), Some("unsent follow-up".into()))
                        .unwrap();
                    let resumed = rt
                        .resolve_active_chat_session(None)
                        .unwrap()
                        .thread
                        .unwrap();
                    assert_eq!(resumed.draft_text.as_deref(), Some("unsent follow-up"));
                    assert_eq!(resumed.last_activity_at, last_activity);
                    assert_eq!(resumed.updated_at, thread.thread.updated_at);
                }
                let mut resume = chat_input(temporary);
                resume.continue_from_message_id = Some(id.clone());
                if temporary {
                    resume
                        .messages
                        .push(ChatMessage::assistant("partial [REDACTED]"));
                } else {
                    resume.messages.clear();
                }
                let stop_again = async {
                    events.1.notified().await;
                    rt.stop_chat("again".into(), "t".into());
                };
                let (request, (), out) = tokio::join!(
                    serve_sse(&listener, "more ", false),
                    stop_again,
                    rt.resume_chat_message(resume, Some("again".into())),
                );
                let stopped_again = out.unwrap();
                assert_eq!(stopped_again.message_id.as_deref(), Some(id.as_str()));
                assert_eq!(stopped_again.content, "partial [REDACTED]more ");
                assert_eq!(
                    stopped_again.completion_status,
                    Some(CompletionStatus::Stopped)
                );
                let context = request["messages"].as_array().unwrap();
                assert!(context.iter().any(|message| message["role"] == "assistant"
                    && message["content"] == "partial [REDACTED]"));
                assert!(
                    context.last().unwrap()["content"]
                        .as_str()
                        .unwrap()
                        .contains("exact cutoff")
                );
                let mut resume = chat_input(temporary);
                resume.continue_from_message_id = Some(id.clone());
                if temporary {
                    resume
                        .messages
                        .push(ChatMessage::assistant(&stopped_again.content));
                } else {
                    resume.messages.clear();
                }
                let (_, out) = tokio::join!(
                    serve_sse(&listener, "continued.", true),
                    rt.resume_chat_message(resume, Some("next".into())),
                );
                let completed = out.unwrap();
                assert_eq!(completed.message_id.as_deref(), Some(id.as_str()));
                assert_eq!(completed.content, "partial [REDACTED]more continued.");
                assert_eq!(
                    completed.completion_status,
                    Some(CompletionStatus::Completed)
                );
                assert!(
                    events
                        .0
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|entry| entry == &format!("next:t:{id}:continued."))
                );
                if temporary {
                    rt.save_chat_thread_draft("t".into(), Some("in memory only".into()))
                        .unwrap();
                    let db = rt.db.lock().unwrap();
                    assert_eq!(db.chat_thread_count().unwrap(), 0);
                    assert_eq!(db.chat_message_count().unwrap(), 0);
                    let usage_rows: i64 = db
                        .conn()
                        .query_row("SELECT COUNT(*) FROM api_usage", [], |row| row.get(0))
                        .unwrap();
                    assert_eq!(usage_rows, 0);
                } else {
                    let thread = rt.get_chat_thread("t".into()).unwrap().unwrap();
                    assert_eq!(thread.messages.len(), 2);
                    assert_eq!(thread.messages[1].id, id);
                    assert_eq!(thread.messages[1].metadata["completionStatus"], "completed");
                    assert_eq!(
                        thread.thread.draft_text.as_deref(),
                        Some("unsent follow-up")
                    );
                    let (_, reply) = tokio::join!(
                        serve_sse(&listener, "A new answer.", true),
                        rt.chat(chat_input(false)),
                    );
                    reply.unwrap();
                    assert!(
                        rt.get_chat_thread("t".into())
                            .unwrap()
                            .unwrap()
                            .thread
                            .draft_text
                            .is_none()
                    );
                }
            })
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    async fn runaway_stream_size_and_repetition_close_upstream_and_save_a_notice() {
        use crate::services::chat_service::CompletionStatus;

        // Generate deterministic, nonperiodic UTF-8 so only the byte cap trips.
        let mut state = 1234u32;
        let oversized: String = (0..60_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                char::from_u32(0x0e01 + (state >> 24) % 30).unwrap()
            })
            .collect();
        let repeated = "a repeating line of output\n".repeat(250);
        for (text, expected_bytes) in [(&oversized, Some(MAX_CHAT_BYTES)), (&repeated, None)] {
            let (_dir, listener, _events, rt) = chat_fixture(false).await;
            let (_, out) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(
                    serve_sse(&listener, text, false),
                    rt.chat(chat_input(false))
                )
            })
            .await
            .unwrap();
            let stopped = out.unwrap();
            assert_eq!(stopped.completion_status, Some(CompletionStatus::Stopped));
            assert_eq!(
                stopped.status_message.as_deref(),
                Some("Stopped automatically: response size or repetition limit reached")
            );
            if let Some(expected) = expected_bytes {
                assert_eq!(stopped.content.len(), expected);
            } else {
                assert!(stopped.content.len() < text.len());
            }
            let thread = rt.get_chat_thread("t".into()).unwrap().unwrap();
            assert_eq!(thread.messages[1].content, stopped.content);
            assert_eq!(
                thread.messages[1].metadata["statusMessage"],
                stopped.status_message.unwrap()
            );
        }
    }
}
