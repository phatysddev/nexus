//! Tauri 2 IPC commands delegating directly to `nexus-core`.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use nexus_core::agents::{Agent, AgentRegistry};
use nexus_core::brain::{Brain, PROFILE_DOC};
use nexus_core::config::{Config, NexusPaths};
use nexus_core::db::{BudgetStatus, Database};
use nexus_core::redact::redact;
use nexus_core::router::{
    ChatMessage, ChatRequest, ImageRequest, Router, Tier, save_image_artifact,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

/// Shared backend state managed by Tauri.
pub struct AppState {
    pub config: Config,
    pub brain: Brain,
    pub db: Arc<Mutex<Database>>,
    pub router: Router,
}

impl AppState {
    pub fn initialize() -> Result<Self, String> {
        let paths = NexusPaths::resolve().map_err(err_str)?;
        let config = Config::init(paths).map_err(err_str)?;

        let brain = Brain::new(config.paths.brain_dir());
        brain.ensure_defaults().map_err(err_str)?;

        AgentRegistry::seed_defaults(&config.paths.agents_dir()).map_err(err_str)?;

        let db = Database::open(&config.paths.database_file()).map_err(err_str)?;
        let db = Arc::new(Mutex::new(db));
        let router = Router::from_config(&config, db.clone()).map_err(err_str)?;

        Ok(Self {
            config,
            brain,
            db,
            router,
        })
    }
}

fn err_str(err: impl std::fmt::Display) -> String {
    redact(&err.to_string()).into_owned()
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSummary {
    pub name: String,
    pub description: String,
    pub tier: Option<String>,
    pub model: Option<String>,
    pub prompt_enhancer_model: Option<String>,
    pub image_model: Option<String>,
    pub brain: Vec<String>,
}

impl From<&Agent> for AgentSummary {
    fn from(a: &Agent) -> Self {
        Self {
            name: a.name.clone(),
            description: a.meta.description.clone(),
            tier: a.meta.tier.clone(),
            model: a.meta.model.clone(),
            prompt_enhancer_model: a.meta.prompt_enhancer_model.clone(),
            image_model: a.meta.image_model.clone(),
            brain: a.meta.brain.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatInput {
    pub conversation_id: String,
    pub messages: Vec<ChatMessage>,
    pub tier: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatOutput {
    pub content: String,
    pub model: String,
    pub requested_tier: String,
    pub tier: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub fell_back: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAgentInput {
    pub conversation_id: String,
    pub agent_name: String,
    pub prompt: String,
    #[serde(default)]
    pub history: Vec<ChatMessage>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunOutput {
    pub agent: String,
    pub content: String,
    pub model: String,
    pub image_model: Option<String>,
    pub enhanced_prompt: Option<String>,
    pub image_data_url: Option<String>,
    pub artifact_path: Option<String>,
    pub cost_usd: f64,
    pub fell_back: bool,
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn core_version() -> String {
    nexus_core::version().to_string()
}

#[tauri::command]
pub fn get_config_dir(state: State<'_, AppState>) -> String {
    state.config.paths.root().display().to_string()
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.config.paths.root().to_string_lossy().into_owned();
    app.opener()
        .open_path(&dir, None::<&str>)
        .map_err(err_str)?;
    Ok(dir)
}

#[tauri::command]
pub fn reveal_artifact(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let artifacts_root = state
        .config
        .paths
        .artifacts_dir()
        .canonicalize()
        .map_err(err_str)?;
    let target = Path::new(&path).canonicalize().map_err(err_str)?;
    if !target.starts_with(&artifacts_root) {
        return Err("artifact path is outside the NEXUS artifacts directory".into());
    }
    app.opener().reveal_item_in_dir(&target).map_err(err_str)
}

#[tauri::command]
pub fn list_agents(state: State<'_, AppState>) -> Result<Vec<AgentSummary>, String> {
    let (reg, errors) =
        AgentRegistry::load_dir(&state.config.paths.agents_dir()).map_err(err_str)?;
    for err in errors {
        tracing::warn!(error = %err, "skipped invalid agent file");
    }
    Ok(reg.list().map(AgentSummary::from).collect())
}

#[tauri::command]
pub fn get_budget_status(state: State<'_, AppState>) -> Result<Vec<BudgetStatus>, String> {
    let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
    let budget_cfg = &state.config.config.budget;

    let mut providers = Vec::new();
    let mut seen = BTreeSet::new();
    for p in ["openai", "gemini"] {
        if seen.insert(p.to_string()) {
            providers.push(p.to_string());
        }
    }
    for p in budget_cfg.monthly_usd.keys() {
        if seen.insert(p.clone()) {
            providers.push(p.clone());
        }
    }

    let mut out = Vec::with_capacity(providers.len());
    for provider in providers {
        let status = db.budget_status(&provider, budget_cfg).map_err(err_str)?;
        out.push(status);
    }
    Ok(out)
}

#[tauri::command]
pub async fn chat(state: State<'_, AppState>, input: ChatInput) -> Result<ChatOutput, String> {
    let tier = match input.tier.as_deref() {
        Some(t) => Tier::parse(t).ok_or_else(|| format!("unknown tier `{t}`"))?,
        None => Tier::Primary,
    };

    let mut messages = Vec::new();
    if let Ok(profile) = state.brain.read(PROFILE_DOC) {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            messages.push(ChatMessage::system(format!(
                "You are NEXUS, a helpful personal AI assistant.\n\n<brain path=\"{PROFILE_DOC}\">\n{trimmed}\n</brain>"
            )));
        }
    }
    messages.extend(input.messages.iter().cloned());

    if let Some(last_user) = input
        .messages
        .iter()
        .rev()
        .find(|m| matches!(m.role, nexus_core::router::Role::User))
    {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = db.insert_message(
            &input.conversation_id,
            "user",
            &last_user.content,
            None,
            None,
            0.0,
        ) {
            tracing::warn!(error = %err_str(e), "failed to store user chat message");
        }
    }

    let resp = state
        .router
        .chat(ChatRequest::new(tier, messages))
        .await
        .map_err(err_str)?;

    {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = db.insert_message(
            &input.conversation_id,
            "assistant",
            &resp.content,
            Some(&resp.model),
            None,
            resp.cost_usd,
        ) {
            tracing::warn!(error = %err_str(e), "failed to store assistant chat message");
        }
    }

    Ok(ChatOutput {
        content: resp.content,
        model: resp.model,
        requested_tier: resp.requested_tier.as_str().to_string(),
        tier: resp.tier.as_str().to_string(),
        input_tokens: resp.usage.input_tokens,
        output_tokens: resp.usage.output_tokens,
        cost_usd: resp.cost_usd,
        fell_back: resp.fell_back,
    })
}

#[tauri::command]
pub async fn run_agent(
    state: State<'_, AppState>,
    input: RunAgentInput,
) -> Result<AgentRunOutput, String> {
    let (reg, _errors) =
        AgentRegistry::load_dir(&state.config.paths.agents_dir()).map_err(err_str)?;
    let agent = reg.get(&input.agent_name).map_err(err_str)?.clone();

    let brain_ctx = state
        .brain
        .context_for(&agent.meta.brain)
        .map_err(err_str)?;

    let mut sys_parts = Vec::new();
    if !agent.system_prompt.is_empty() {
        sys_parts.push(agent.system_prompt.clone());
    }
    if !brain_ctx.trim().is_empty() {
        sys_parts.push(brain_ctx.trim().to_string());
    }

    let mut messages = Vec::new();
    if !sys_parts.is_empty() {
        messages.push(ChatMessage::system(sys_parts.join("\n\n")));
    }
    messages.extend(input.history.iter().cloned());
    messages.push(ChatMessage::user(&input.prompt));

    {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = db.insert_message(
            &input.conversation_id,
            "user",
            &input.prompt,
            None,
            Some(&agent.name),
            0.0,
        ) {
            tracing::warn!(error = %err_str(e), "failed to store agent user message");
        }
    }

    let is_image_agent =
        agent.meta.image_model.is_some() || agent.meta.tier.as_deref() == Some("imageGen");

    if is_image_agent {
        let mut enhancer_req = ChatRequest::new(Tier::Primary, messages);
        enhancer_req.model = agent.meta.prompt_enhancer_model.clone();
        let enhanced = state.router.chat(enhancer_req).await.map_err(err_str)?;

        let mut final_prompt = enhanced.content.trim().to_string();
        if let Some(style) = agent.meta.style_prompt.as_deref() {
            let style = style.trim();
            if !style.is_empty() && !final_prompt.to_lowercase().contains(&style.to_lowercase()) {
                final_prompt = format!("{final_prompt}, {style}");
            }
        }

        let img = state
            .router
            .generate_image(ImageRequest {
                prompt: final_prompt.clone(),
                model: agent.meta.image_model.clone(),
                size: None,
                background: false,
            })
            .await
            .map_err(err_str)?;

        let artifact_path =
            save_image_artifact(&state.config.paths.artifacts_dir(), &img, &agent.name)
                .map_err(err_str)?;
        let artifact_str = artifact_path.display().to_string();

        let b64 = base64::engine::general_purpose::STANDARD.encode(&img.bytes);
        let data_url = format!("data:{};base64,{b64}", img.mime_type);

        let total_cost = enhanced.cost_usd + img.cost_usd;
        let fell_back = enhanced.fell_back || img.fell_back;
        let reply_text = format!(
            "Generated image via {} (prompt enhanced by {}).",
            img.model, enhanced.model
        );

        {
            let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = db.insert_message(
                &input.conversation_id,
                "assistant",
                &reply_text,
                Some(&img.model),
                Some(&agent.name),
                total_cost,
            ) {
                tracing::warn!(error = %err_str(e), "failed to store agent assistant message");
            }
        }

        Ok(AgentRunOutput {
            agent: agent.name,
            content: reply_text,
            model: enhanced.model,
            image_model: Some(img.model),
            enhanced_prompt: Some(final_prompt),
            image_data_url: Some(data_url),
            artifact_path: Some(artifact_str),
            cost_usd: total_cost,
            fell_back,
        })
    } else {
        let tier = agent
            .meta
            .tier
            .as_deref()
            .and_then(Tier::parse)
            .unwrap_or(Tier::Primary);
        let mut req = ChatRequest::new(tier, messages);
        req.model = agent.meta.model.clone();
        let resp = state.router.chat(req).await.map_err(err_str)?;

        {
            let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = db.insert_message(
                &input.conversation_id,
                "assistant",
                &resp.content,
                Some(&resp.model),
                Some(&agent.name),
                resp.cost_usd,
            ) {
                tracing::warn!(error = %err_str(e), "failed to store agent assistant message");
            }
        }

        Ok(AgentRunOutput {
            agent: agent.name,
            content: resp.content,
            model: resp.model,
            image_model: None,
            enhanced_prompt: None,
            image_data_url: None,
            artifact_path: None,
            cost_usd: resp.cost_usd,
            fell_back: resp.fell_back,
        })
    }
}
