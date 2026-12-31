mod anthropic;
pub(crate) use anthropic::build_anthropic_messages;
pub mod embeddings;
mod gemini;
pub(crate) use gemini::{build_gemini_contents, build_gemini_function_declaration};
pub mod ollama;
pub(crate) use ollama::build_ollama_messages;
mod openai;
pub(crate) use openai::build_openai_messages;
pub mod ping;
pub mod router;
pub use crate::domain::chat::*;
pub use ping::{ModelPingResult, PingProviderModelInput};
pub use router::{Router, RouterError};
use serde_json::Value;
pub(crate) trait ChatProvider {
    async fn complete(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError>;
}
pub(crate) struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}
pub(crate) enum ToolTurnOutcome {
    Text(String, Usage),
    ToolCalls {
        assistant_msg: Value,
        calls: Vec<ToolCall>,
        usage: Usage,
    },
}
pub(crate) mod stream;
