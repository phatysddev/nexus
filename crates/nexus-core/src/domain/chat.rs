use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tier {
    Triage,
    Primary,
    Planning,
    Multimodal,
    ImageGen,
    Fallback,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Triage => "triage",
            Tier::Primary => "primary",
            Tier::Planning => "planning",
            Tier::Multimodal => "multimodal",
            Tier::ImageGen => "imageGen",
            Tier::Fallback => "fallback",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "triage" => Tier::Triage,
            "primary" => Tier::Primary,
            "planning" => Tier::Planning,
            "multimodal" => Tier::Multimodal,
            "imageGen" | "image_gen" => Tier::ImageGen,
            "fallback" => Tier::Fallback,
            _ => return None,
        })
    }
}
/// `provider/model`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl std::fmt::Display for ModelRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn system(c: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: c.into(),
        }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: c.into(),
        }
    }
    pub fn assistant(c: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: c.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub tier: Tier,
    /// System messages first (static content on top maximises prompt-cache hits).
    pub messages: Vec<ChatMessage>,
    /// Explicit `provider/model` overriding the tier (no tier downgrade applies).
    pub model: Option<String>,
    /// Background/proactive job: rejected when the provider is at the pause threshold.
    pub background: bool,
    /// Request-level local-only flag: blocks all cloud providers and routes exclusively to Ollama.
    pub local_only: bool,
    /// Sanitized images attached to the latest user message for multimodal Vision input.
    pub attached_images: Vec<ReferenceImageInput>,
}

impl ChatRequest {
    pub fn new(tier: Tier, messages: Vec<ChatMessage>) -> Self {
        Self {
            tier,
            messages,
            model: None,
            background: false,
            local_only: false,
            attached_images: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatResponse {
    pub content: String,
    /// Model that actually answered (`provider/model`).
    pub model: String,
    pub requested_tier: Tier,
    pub tier: Tier,
    pub usage: Usage,
    pub cost_usd: f64,
    pub fell_back: bool,
}

#[derive(Debug, Clone)]
pub struct ImageRequest {
    pub prompt: String,
    pub model: Option<String>,
    /// e.g. `1024x1024` (OpenAI only).
    pub size: Option<String>,
    pub background: bool,
    /// Request-level local-only flag: blocks cloud image generation.
    pub local_only: bool,
}

impl ImageRequest {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            model: None,
            size: None,
            background: false,
            local_only: false,
        }
    }
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageResponse {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub model: String,
    pub revised_prompt: Option<String>,
    pub cost_usd: f64,
    pub fell_back: bool,
}

impl std::fmt::Debug for ImageResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageResponse")
            .field("bytes", &format_args!("<{} bytes>", self.bytes.len()))
            .field("mime_type", &self.mime_type)
            .field("model", &self.model)
            .field("revised_prompt", &self.revised_prompt)
            .field("cost_usd", &self.cost_usd)
            .field("fell_back", &self.fell_back)
            .finish()
    }
}

/// Sanitized local reference image input passed to cloud image-variant endpoints.
#[derive(Clone)]
pub struct ReferenceImageInput {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub filename: String,
}

impl std::fmt::Debug for ReferenceImageInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReferenceImageInput")
            .field("filename", &self.filename)
            .field("mime_type", &self.mime_type)
            .field("bytes", &format_args!("<{} bytes>", self.bytes.len()))
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct ImageVariantRequest {
    pub prompt: String,
    pub model: Option<String>,
    pub size: Option<String>,
    pub count: u8,
    pub references: Vec<ReferenceImageInput>,
    pub background: bool,
    pub local_only: bool,
}

#[derive(Clone, PartialEq)]
pub struct GeneratedVariantImage {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub revised_prompt: Option<String>,
}

impl std::fmt::Debug for GeneratedVariantImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedVariantImage")
            .field("bytes", &format_args!("<{} bytes>", self.bytes.len()))
            .field("mime_type", &self.mime_type)
            .field("revised_prompt", &self.revised_prompt)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageVariantResponse {
    pub images: Vec<GeneratedVariantImage>,
    pub model: String,
    pub cost_usd: f64,
    pub fell_back: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThreadSummary {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_activity_at: i64,
    pub message_count: u32,
    pub last_agent_id: Option<String>,
    pub last_model_id: Option<String>,
    pub is_archived: bool,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserMessageAttachment {
    pub artifact_id: String,
    pub filename: String,
    pub path: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    /// Hydrated in-memory preview (`data:<mime>;base64,...`) returned over IPC; never persisted to SQLite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_data_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserMessageMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<UserMessageAttachment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedChatMessage {
    pub id: String,
    pub thread_id: String,
    pub role: String,
    pub content: String,
    pub metadata: serde_json::Value,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThreadDetail {
    pub thread: ChatThreadSummary,
    pub messages: Vec<PersistedChatMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveSessionStatus {
    Resumed,
    ExpiredReset,
    Empty,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSessionResolution {
    pub status: ActiveSessionStatus,
    pub thread: Option<ChatThreadSummary>,
    pub messages: Vec<PersistedChatMessage>,
    pub expired_previous_thread: Option<ChatThreadSummary>,
    pub session_idle_reset_hours: u32,
}
