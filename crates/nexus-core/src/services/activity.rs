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
        self.visible = true;
        self.events.emit(RuntimeEvent::ChatDelta(ChatDeltaEvent {
            request_id: &self.request,
            thread_id: &self.thread,
            delta: text,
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
    };
    if emit_initial_thinking {
        turn.begin(Kind::Thinking, "Thinking", None);
    }
    use crate::providers::stream::{SINK, Sink};
    let sink = Sink {
        on_delta: delta,
        on_fallback: fallback,
        visible,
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
        let safe = s.filter.push(text);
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
    update(|s| s.begin_with_detail(Kind::Thinking, "Analyzing image", Some(model), Some("vision_analysis")));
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
                    format!("{}:{}:{}", delta.request_id, delta.thread_id, delta.delta)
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

    #[tokio::test]
    async fn cancellation_closes_sse_without_waiting_for_eof() {
        use crate::config::{NexusConfig, NexusPaths, ProviderConfig};
        use crate::services::ChatInput;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
        cfg.chat.enable_builtin_tools = true;
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        std::fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
        let events = Arc::new(Events::default());
        let rt = NexusRuntime::at(paths, events.clone()).unwrap();
        let server = async {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 8192];
            assert!(sock.read(&mut buffer).await.unwrap() > 0);
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"partial sk-test\"}}]}\n\n").await.unwrap();
            while let Ok(n) = sock.read(&mut buffer).await {
                if n == 0 {
                    break;
                }
            }
        };
        let stop = async {
            events.1.notified().await;
            rt.stop_chat("r".into(), "t".into());
        };
        let chat = rt.chat_request(
            ChatInput {
                conversation_id: "t".into(),
                auto_route: Some(false),
                messages: vec![crate::providers::ChatMessage::user("hello")],
                ..Default::default()
            },
            Some("r".into()),
        );
        let (_, _, out) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(server, stop, chat)
        })
        .await
        .unwrap();
        assert!(matches!(out, Err(crate::NexusError::EmergencyStopped(_))));
        assert!(events.0.lock().unwrap().iter().any(|e| e == "r:t:partial "));
        let thread = rt.get_chat_thread("t".into()).unwrap().unwrap();
        assert_eq!(thread.messages.len(), 1);
        assert_eq!(thread.messages[0].role, "user");
    }
}
