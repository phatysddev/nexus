use super::{NexusRuntime, err_str};
use crate::config::{
    AuthStore, BudgetConfig, BudgetLimitAction, CatalogModel, KeySource, MemoryConfig, ModelTiers,
    NotificationsConfig, PrivacyConfig, ProviderModelEntry, RoutingConfig, ToolPermission,
    normalize_catalog, update_budget_in_file, update_chat_tools_in_file,
    update_notifications_in_file, update_privacy_routing_in_file, update_provider_in_file,
    validate_model_slot,
};
use crate::providers::ollama::OllamaModelsResult;
pub use crate::providers::ping::{ModelPingResult, PingProviderModelInput};
use crate::providers::router::{ProviderTestResult, list_ollama_models};
use crate::redact::mask_key_prefix;
use crate::scheduler::{
    NotificationEventKind, RuntimeEvent, format_notification_body, is_within_quiet_hours,
    record_activity, should_dispatch_notification,
};
use crate::storage::sqlite::BudgetStatus;
use chrono::Timelike;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

fn display_catalog(
    provider: &str,
    entries: Vec<ProviderModelEntry>,
) -> Result<Vec<CatalogModel>, crate::NexusError> {
    Ok(normalize_catalog(provider, entries)?
        .into_iter()
        .map(|mut model| {
            model.capabilities = Some(model.effective_capabilities());
            model
        })
        .collect())
}

fn auth_permissions_ok(auth_path: &Path) -> bool {
    if !auth_path.exists() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(auth_path)
            .map(|m| m.permissions().mode() & 0o077 == 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = auth_path;
        true
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub label: String,
    pub connected: bool,
    pub status: String,
    pub enabled: bool,
    pub requires_api_key: bool,
    pub key_source: Option<String>,
    pub masked_key: Option<String>,
    pub base_url: Option<String>,
    pub monthly_cap_usd: Option<f64>,
    pub models: Vec<CatalogModel>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersStatus {
    pub config_dir: String,
    pub config_path: String,
    pub auth_path: String,
    pub auth_exists: bool,
    pub auth_permissions_ok: bool,
    pub models: ModelTiers,
    pub routing: RoutingConfig,
    pub privacy: PrivacyConfig,
    pub memory: MemoryConfig,
    pub budget: BudgetConfig,
    pub providers: Vec<ProviderStatus>,
    pub in_catalog: std::collections::BTreeMap<String, bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePrivacyRoutingInput {
    pub cloud_model_usage: Option<bool>,
    pub local_only_requests: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub local_inference: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub planning_model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub primary_model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub image_gen_model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub triage_model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub fallback_model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_model_update")]
    pub image_fallback_model: Option<Option<String>>,
    pub downgrade_threshold: Option<f64>,
    pub pause_threshold: Option<f64>,
}

fn deserialize_model_update<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureProviderInput {
    pub provider: String,
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub base_url: Option<String>,
    pub monthly_budget_usd: Option<f64>,
    #[serde(default)]
    pub clear_monthly_budget: Option<bool>,
    pub enabled: Option<bool>,
    pub models: Option<Vec<ProviderModelEntry>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBudgetGuardInput {
    pub enabled: Option<bool>,
    pub billing_cycle_day: Option<u8>,
    pub downgrade_at_percent: Option<u8>,
    pub pause_background_at_percent: Option<u8>,
    pub on_limit_reached: Option<BudgetLimitAction>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationTestResult {
    pub delivered: bool,
    pub suppressed_by_quiet_hours: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinToolsSettings {
    pub enable_builtin_tools: bool,
    pub enable_coding_tools: bool,
    pub tools: Vec<crate::tools::BuiltinToolInfo>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBuiltinToolsSettingsInput {
    pub enable_builtin_tools: Option<bool>,
    pub enable_coding_tools: Option<bool>,
    #[serde(default)]
    pub policies: std::collections::BTreeMap<String, ToolPermission>,
}

impl NexusRuntime {
    pub fn get_builtin_tools_settings(&self) -> Result<BuiltinToolsSettings, crate::NexusError> {
        let cfg = self.reload();
        let policies = &cfg.config.chat.builtin_tool_policies;
        let tools = crate::tools::builtin_tool_specs()
            .iter()
            .chain(crate::tools::coding::SPECS)
            .map(|spec| crate::tools::BuiltinToolInfo {
                name: spec.name.to_string(),
                label: spec.label.to_string(),
                category: spec.category.to_string(),
                description: spec.description.to_string(),
                default_permission: spec.default_permission,
                permission: crate::tools::effective_builtin_permission_with_config(
                    spec,
                    &cfg.config,
                    policies,
                ),
                mutating: spec.mutating,
            })
            .collect();
        Ok(BuiltinToolsSettings {
            enable_builtin_tools: cfg.config.chat.enable_builtin_tools,
            enable_coding_tools: cfg.config.chat.enable_coding_tools,
            tools,
        })
    }

    pub fn update_builtin_tools_settings(
        &self,
        input: UpdateBuiltinToolsSettingsInput,
    ) -> Result<BuiltinToolsSettings, crate::NexusError> {
        let cfg = self.reload();
        let next_enabled = input
            .enable_builtin_tools
            .unwrap_or(cfg.config.chat.enable_builtin_tools);
        let mut next_policies = cfg.config.chat.builtin_tool_policies.clone();
        for (name, perm) in input.policies {
            let bare = name.strip_prefix("builtin:").unwrap_or(&name);
            if crate::tools::coding::is_coding_tool(bare) {
                if perm == ToolPermission::Allow {
                    return Err("Coding tools require Ask or Deny policy.".into());
                }
                next_policies.remove(&format!("builtin:{bare}"));
                next_policies.insert(bare.to_owned(), perm);
            } else if crate::tools::find_builtin_tool(&name).is_some() {
                next_policies.insert(name, perm);
            }
        }
        update_chat_tools_in_file(
            &cfg.paths.config_file(),
            next_enabled,
            input.enable_coding_tools,
            &next_policies,
        )?;
        self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::tools",
            &format!("Updated built-in tools settings (enabled={next_enabled})"),
        );
        self.get_builtin_tools_settings()
    }

    pub fn get_budget_status(&self) -> Result<Vec<BudgetStatus>, crate::NexusError> {
        let cfg = self.reload();
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let budget_cfg = &cfg.config.budget;

        let mut providers = Vec::new();
        let mut seen = BTreeSet::new();
        for p in ["openai", "gemini", "anthropic"] {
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
            let status = db.budget_status(&provider, budget_cfg)?;
            out.push(status);
        }
        Ok(out)
    }

    pub fn get_providers_status(&self) -> Result<ProvidersStatus, crate::NexusError> {
        let cfg = self.reload();
        let auth_path = cfg.paths.auth_file();
        let auth_exists = auth_path.exists();
        let perms_ok = auth_permissions_ok(&auth_path);

        let known = [
            ("openai", "OpenAI"),
            ("gemini", "Google Gemini"),
            ("anthropic", "Anthropic"),
            ("ollama", "Ollama (Local)"),
        ];

        let mut providers = Vec::with_capacity(known.len());
        for (id, label) in known {
            let requires_api_key = id != "ollama";
            let provider_cfg = cfg.config.providers.get(id);
            let enabled = provider_cfg.map(|p| p.is_enabled()).unwrap_or(true);
            let resolved = if requires_api_key {
                cfg.resolve_api_key(id)
            } else {
                None
            };
            let key_source = resolved.as_ref().map(|r| match r.source {
                KeySource::Env => "Env".to_string(),
                KeySource::AuthFile => "auth.json".to_string(),
                KeySource::ConfigFile => "config.jsonc".to_string(),
            });
            let masked_key = resolved.as_ref().map(|r| mask_key_prefix(&r.value));
            let base_url = cfg.config.provider_base_url(id).map(str::to_string);
            let monthly_cap_usd = if requires_api_key {
                cfg.config
                    .budget
                    .monthly_usd
                    .get(id)
                    .copied()
                    .or_else(|| provider_cfg.and_then(|p| p.monthly_budget_usd))
                    .filter(|cap| cap.is_finite() && *cap > 0.0)
            } else {
                None
            };
            let connected = if requires_api_key {
                resolved.is_some()
            } else {
                enabled
            };
            let status = if requires_api_key {
                if resolved.is_some() {
                    "connected"
                } else {
                    "not_connected"
                }
            } else if enabled {
                "available"
            } else {
                "not_connected"
            };

            providers.push(ProviderStatus {
                id: id.to_string(),
                label: label.to_string(),
                connected,
                status: status.to_string(),
                enabled,
                requires_api_key,
                key_source,
                masked_key,
                base_url,
                monthly_cap_usd,
                models: display_catalog(
                    id,
                    provider_cfg.map(|p| p.models.clone()).unwrap_or_default(),
                )?,
            });
        }

        let mut models = cfg.config.models.clone();
        models.image_gen = cfg.config.effective_image_gen().map(str::to_owned);
        let in_catalog = [
            ("primaryModel", &models.primary),
            ("planningModel", &models.planning),
            ("imageGenModel", &models.image_gen),
            ("localInference", &cfg.config.routing.local_inference),
            ("triageModel", &models.triage),
            ("fallbackModel", &models.fallback),
            ("imageFallbackModel", &models.image_fallback),
            (
                "decisionModel",
                &cfg.config.chat.auto_routing.decision_model,
            ),
        ]
        .into_iter()
        .filter_map(|(slot, value)| {
            let id = crate::config::configured_model(value)?;
            let present = id.split_once('/').is_some_and(|(provider_id, model_id)| {
                providers.iter().any(|provider| {
                    provider.id == provider_id
                        && provider.models.iter().any(|model| model.id == model_id)
                })
            });
            Some((slot.to_owned(), present))
        })
        .collect();

        Ok(ProvidersStatus {
            config_dir: cfg.paths.root().display().to_string(),
            config_path: cfg.paths.config_file().display().to_string(),
            auth_path: auth_path.display().to_string(),
            auth_exists,
            auth_permissions_ok: perms_ok,
            models,
            routing: cfg.config.routing,
            privacy: cfg.config.privacy,
            memory: cfg.config.memory,
            budget: cfg.config.budget,
            providers,
            in_catalog,
        })
    }

    pub async fn test_provider_connection(
        &self,
        provider: String,
    ) -> Result<ProviderTestResult, crate::NexusError> {
        self.test_provider_connection_with_overrides(provider, None, None)
            .await
    }

    pub async fn test_provider_connection_with_overrides(
        &self,
        provider: String,
        base_url: Option<String>,
        api_key_override: Option<String>,
    ) -> Result<ProviderTestResult, crate::NexusError> {
        let cfg = crate::config::Config::load(self.paths().clone())?;
        Ok(crate::router::test_provider_connection_with_overrides(
            &cfg,
            &provider,
            base_url.as_deref(),
            api_key_override.as_deref(),
        )
        .await)
    }

    pub async fn ping_provider_model(
        &self,
        input: PingProviderModelInput,
    ) -> Result<ModelPingResult, crate::NexusError> {
        let cfg = crate::config::Config::load(self.paths().clone())?;
        crate::providers::ping::ping_provider_model(&cfg, &self.db, input).await
    }

    pub async fn list_ollama_models(&self) -> Result<OllamaModelsResult, crate::NexusError> {
        let cfg = self.reload();
        Ok(list_ollama_models(&cfg).await)
    }

    /// Merges discovery results into the saved catalog for review before saving.
    pub async fn list_provider_models(
        &self,
        provider: String,
        refresh: bool,
    ) -> Result<Vec<CatalogModel>, crate::NexusError> {
        let provider = provider.trim().to_ascii_lowercase();
        if !matches!(
            provider.as_str(),
            "openai" | "gemini" | "anthropic" | "ollama"
        ) {
            return Err("Unsupported provider".into());
        }
        let cfg = crate::config::Config::load(self.paths().clone())?;
        if refresh && provider != "ollama" && cfg.config.privacy.is_local_only_enforced() {
            return Err("Cloud model sync blocked by Local-only mode".into());
        }
        let mut models = cfg
            .config
            .providers
            .get(&provider)
            .map(|p| p.models.clone())
            .unwrap_or_default();
        if refresh {
            let found = if provider == "ollama" {
                let found = list_ollama_models(&cfg).await;
                if !found.available {
                    return Err(found.message.into());
                }
                found.models.into_iter().map(|model| model.name).collect()
            } else {
                crate::router::discover_cloud_models(&cfg, &provider).await?
            };
            models.extend(found.into_iter().map(ProviderModelEntry::Id));
        }
        display_catalog(&provider, models)
    }

    pub fn clear_provider_api_key(
        &self,
        provider: String,
    ) -> Result<ProvidersStatus, crate::NexusError> {
        self.configure_provider(ConfigureProviderInput {
            provider,
            clear_api_key: Some(true),
            ..Default::default()
        })
    }

    pub fn update_privacy_routing_flags(
        &self,
        input: UpdatePrivacyRoutingInput,
    ) -> Result<ProvidersStatus, crate::NexusError> {
        let cfg = self.reload();
        let mut privacy = cfg.config.privacy.clone();
        let mut models = cfg.config.models.clone();
        let mut routing = cfg.config.routing.clone();

        if let Some(cloud) = input.cloud_model_usage {
            privacy.cloud_model_usage = cloud;
        }
        if let Some(local_only) = input.local_only_requests {
            privacy.local_only_requests = local_only;
        }
        let image_changed = input.image_gen_model.is_some();
        for (update, slot) in [
            (input.local_inference, &mut routing.local_inference),
            (input.primary_model, &mut models.primary),
            (input.planning_model, &mut models.planning),
            (input.image_gen_model, &mut models.image_gen),
            (input.triage_model, &mut models.triage),
            (input.fallback_model, &mut models.fallback),
            (input.image_fallback_model, &mut models.image_fallback),
        ] {
            if let Some(value) = update {
                *slot = validate_model_slot(value.as_deref().unwrap_or_default())?;
            }
        }
        if image_changed {
            routing.image_gen = models.image_gen.clone();
        }
        if input.downgrade_threshold.is_some() || input.pause_threshold.is_some() {
            let mut budget = cfg.config.budget.clone();
            if let Some(value) = input.downgrade_threshold {
                if !value.is_finite() || !(0.01..=0.99).contains(&value) {
                    return Err("Downgrade threshold must be between 1 and 99 percent".into());
                }
                budget.downgrade_at_percent = (value * 100.0).round() as u8;
            }
            if let Some(value) = input.pause_threshold {
                if !value.is_finite() || !(0.01..=1.0).contains(&value) {
                    return Err("Pause threshold must be between 1 and 100 percent".into());
                }
                budget.pause_background_at_percent = (value * 100.0).round() as u8;
            }
            if budget.downgrade_at_percent > budget.pause_background_at_percent {
                return Err(
                    "Budget thresholds must be between 1 and 100 percent and in ascending order"
                        .into(),
                );
            }
            budget.normalize();
            update_budget_in_file(&cfg.paths.config_file(), &budget)?;
        }
        update_privacy_routing_in_file(&cfg.paths.config_file(), &privacy, &models, &routing)?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::privacy",
            &format!(
                "Updated privacy/routing flags (cloudModelUsage={}, localOnlyRequests={}, localInference={:?})",
                privacy.cloud_model_usage, privacy.local_only_requests, routing.local_inference
            ),
        );
        self.get_providers_status()
    }

    pub fn configure_provider(
        &self,
        input: ConfigureProviderInput,
    ) -> Result<ProvidersStatus, crate::NexusError> {
        let provider_id = input.provider.trim().to_ascii_lowercase();
        if !matches!(
            provider_id.as_str(),
            "openai" | "gemini" | "anthropic" | "ollama"
        ) {
            return Err(format!("Unsupported provider `{provider_id}`").into());
        }

        if let Some(url) = input
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            && (!crate::config::locality::permitted(url, provider_id == "ollama", false)
                || crate::redact::redact(url) != url)
        {
            return Err("Invalid provider endpoint".into());
        }
        if input
            .monthly_budget_usd
            .is_some_and(|cap| !cap.is_finite() || cap < 0.0 || cap > 100_000.0)
        {
            return Err("Budget cap must be between $0 and $100,000".into());
        }
        let models = input
            .models
            .map(|entries| {
                normalize_catalog(&provider_id, entries).map(|models| {
                    models
                        .into_iter()
                        .map(ProviderModelEntry::Tagged)
                        .collect::<Vec<_>>()
                })
            })
            .transpose()?;
        let cfg = self.reload();
        if provider_id != "ollama" {
            let auth_path = cfg.paths.auth_file();
            let mut auth = AuthStore::load(&auth_path)?;
            let mut changed = false;
            if input.clear_api_key.unwrap_or(false) {
                auth.remove_api_key(&provider_id);
                changed = true;
            } else if let Some(key) = input
                .api_key
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty())
            {
                auth.set_api_key(&provider_id, key);
                changed = true;
            }
            if changed {
                auth.save(&auth_path)?;
            }
        }

        let budget_update = if input.clear_monthly_budget.unwrap_or(false) {
            Some(None)
        } else if let Some(cap) = input.monthly_budget_usd {
            if cap <= 0.0 {
                Some(None)
            } else {
                Some(Some(cap.clamp(0.01, 100_000.0)))
            }
        } else {
            None
        };
        update_provider_in_file(
            &cfg.paths.config_file(),
            &provider_id,
            input.base_url.as_deref(),
            budget_update,
            input.enabled,
            models.as_deref(),
        )?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::providers",
            &format!("Updated configuration for provider `{provider_id}`"),
        );
        self.get_providers_status()
    }

    pub fn update_budget_guard_config(
        &self,
        input: UpdateBudgetGuardInput,
    ) -> Result<ProvidersStatus, crate::NexusError> {
        let cfg = self.reload();
        let mut budget = cfg.config.budget.clone();
        if let Some(enabled) = input.enabled {
            budget.enabled = enabled;
        }
        if let Some(day) = input.billing_cycle_day {
            if !(1..=28).contains(&day) {
                return Err("Billing cycle day must be between 1 and 28".into());
            }
            budget.billing_cycle_day = day;
        }
        if let Some(downgrade) = input.downgrade_at_percent {
            if !(1..=99).contains(&downgrade) {
                return Err("Auto-downgrade threshold must be between 1% and 99%".into());
            }
            budget.downgrade_at_percent = downgrade;
        }
        if let Some(pause) = input.pause_background_at_percent {
            if !(1..=100).contains(&pause) {
                return Err("Pause background threshold must be between 1% and 100%".into());
            }
            budget.pause_background_at_percent = pause;
        }
        if budget.pause_background_at_percent < budget.downgrade_at_percent {
            return Err(
                "Pause background threshold must be greater than or equal to auto-downgrade threshold"
                    .into(),
            );
        }
        if let Some(action) = input.on_limit_reached {
            budget.on_limit_reached = action;
        }
        budget.normalize();
        update_budget_in_file(&cfg.paths.config_file(), &budget)?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::budget",
            &format!(
                "Updated Budget Guard (enabled={}, cycleDay={}, downgrade={}%, pause={}%)",
                budget.enabled,
                budget.billing_cycle_day,
                budget.downgrade_at_percent,
                budget.pause_background_at_percent
            ),
        );
        self.get_providers_status()
    }

    pub(super) fn dispatch_os_notification(
        &self,
        cfg: &NotificationsConfig,
        kind: NotificationEventKind,
        urgent: bool,
        title: &str,
        raw_body: &str,
    ) -> bool {
        let now = chrono::Local::now();
        if !should_dispatch_notification(cfg, kind, urgent, now.hour(), now.minute()) {
            return false;
        }
        let body = format_notification_body(cfg, raw_body);
        match self.events.notify(&err_str(title), &body) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(error = %err_str(err), "failed to dispatch native OS notification");
                false
            }
        }
    }

    pub fn get_notifications_config(&self) -> Result<NotificationsConfig, crate::NexusError> {
        let cfg = self.reload();
        Ok(cfg.config.notifications)
    }

    pub fn update_notifications_config(
        &self,
        input: NotificationsConfig,
    ) -> Result<NotificationsConfig, crate::NexusError> {
        let updated = update_notifications_in_file(&self.config.paths.config_file(), &input)?;
        self.refresh();
        Ok(updated.notifications)
    }

    pub fn send_test_notification(&self) -> Result<NotificationTestResult, crate::NexusError> {
        let cfg = self.reload();
        let notif_cfg = &cfg.config.notifications;
        let now = chrono::Local::now();
        let in_quiet = is_within_quiet_hours(&notif_cfg.quiet_hours, now.hour(), now.minute());

        if !notif_cfg.desktop_enabled {
            return Ok(NotificationTestResult {
                delivered: false,
                suppressed_by_quiet_hours: false,
                message: "Desktop notifications are disabled in settings.".into(),
            });
        }

        if in_quiet && !notif_cfg.quiet_hours.urgent_override {
            return Ok(NotificationTestResult {
                delivered: false,
                suppressed_by_quiet_hours: true,
                message: format!(
                    "Suppressed by Quiet Hours ({}–{}).",
                    notif_cfg.quiet_hours.start, notif_cfg.quiet_hours.end
                ),
            });
        }

        let body = format_notification_body(
            notif_cfg,
            "Test alert from NEXUS Proactive Engine · Subscriptions summary ready.",
        );
        self.events.notify("NEXUS · Test Notification", &body)?;

        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let _ = record_activity(
                &db,
                "notification",
                "nexus",
                "Sent test OS notification",
                "Verified tauri-plugin-notification delivery",
                "ok",
            );
        }
        self.events.emit(RuntimeEvent::ActivityUpdated);

        Ok(NotificationTestResult {
            delivered: true,
            suppressed_by_quiet_hours: false,
            message: if in_quiet {
                "Delivered via Urgent Override during Quiet Hours.".into()
            } else {
                "Test OS notification dispatched.".into()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusPaths;
    use crate::scheduler::{EventEmitter, RuntimeEvent};
    use std::sync::Arc;

    struct Events;
    impl EventEmitter for Events {
        fn emit(&self, _: RuntimeEvent<'_>) {}
        fn notify(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn catalogs_save_normalized_edits_without_touching_auth() {
        use crate::config::ModelCapability::{Embedding, Image, Text};
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        let auth = std::fs::read(paths.auth_file()).unwrap();
        let configure = |json| {
            runtime
                .configure_provider(serde_json::from_str(json).unwrap())
                .unwrap()
        };

        let status = configure(
            r#"{"provider":"openai","models":[
            " openai/openai/custom-id ", "custom-id", "Custom-ID", "remove-me",
            {"id":"custom-id","capabilities":["image"]}
        ]}"#,
        );
        let catalog = &status
            .providers
            .iter()
            .find(|p| p.id == "openai")
            .unwrap()
            .models;
        assert_eq!(
            catalog
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["custom-id", "Custom-ID", "remove-me"]
        );
        assert_eq!(catalog[0].capabilities.as_deref(), Some([Image].as_slice()));
        assert_eq!(catalog[1].capabilities.as_deref(), Some([Text].as_slice()));

        let saved = configure(
            r#"{"provider":"openai","models":[
            {"id":"custom-id","capabilities":["embedding","text"]},"Custom-ID"
        ]}"#,
        );
        let reloaded = runtime
            .list_provider_models("openai".into(), false)
            .await
            .unwrap();
        assert_eq!(reloaded, saved.providers[0].models);
        assert_eq!(
            reloaded[0].capabilities.as_deref(),
            Some([Embedding, Text].as_slice())
        );
        assert_eq!(reloaded.len(), 2);
        assert_eq!(std::fs::read(paths.auth_file()).unwrap(), auth);

        for (input, expected) in [
            (r#"{"primaryModel":"openai/custom-id"}"#, Some(true)),
            (r#"{"primaryModel":"openai/orphan"}"#, Some(false)),
            (r#"{"primaryModel":null}"#, None),
            (r#"{"primaryModel":""}"#, None),
        ] {
            let status = runtime
                .update_privacy_routing_flags(serde_json::from_str(input).unwrap())
                .unwrap();
            assert_eq!(status.in_catalog.get("primaryModel").copied(), expected);
            assert_eq!(status.models.primary.is_some(), expected.is_some());
        }
    }

    #[tokio::test]
    async fn sync_merges_cloud_and_ollama_catalogs_without_retagging_custom_entries() {
        use crate::config::ModelCapability::Image;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let dir = tempfile::tempdir().unwrap();
        let runtime =
            NexusRuntime::at(NexusPaths::from_root(dir.path()), Arc::new(Events)).unwrap();
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{"id":"custom"}, {"id":"new-embed"}]
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "models": [{"name":"custom"}, {"name":"new-embed"}]
            })))
            .expect(1)
            .mount(&server)
            .await;

        for provider in ["openai", "ollama"] {
            let custom = ProviderModelEntry::Tagged(CatalogModel {
                id: "custom".into(),
                capabilities: Some(vec![Image]),
            });
            runtime
                .configure_provider(ConfigureProviderInput {
                    provider: provider.into(),
                    api_key: (provider == "openai").then(|| "sk-test-sync-key".into()),
                    base_url: Some(server.uri()),
                    models: Some(vec![custom, "manual-only".into()]),
                    ..Default::default()
                })
                .unwrap();
            let synced = runtime
                .list_provider_models(provider.into(), true)
                .await
                .unwrap();
            assert_eq!(
                synced
                    .iter()
                    .map(|model| model.id.as_str())
                    .collect::<Vec<_>>(),
                ["custom", "manual-only", "new-embed"]
            );
            assert_eq!(synced[0].capabilities, Some(vec![Image]));
            assert_eq!(
                synced[2].capabilities,
                Some(vec![crate::config::ModelCapability::Embedding])
            );
        }
    }

    #[tokio::test]
    async fn provider_settings_keep_keys_separate_and_enforce_local_only() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        let secret = "sk-test-12345678901234567890";
        runtime
            .configure_provider(ConfigureProviderInput {
                provider: "openai".into(),
                api_key: Some(secret.into()),
                models: Some(vec!["new-model".into()]),
                monthly_budget_usd: Some(23.0),
                ..Default::default()
            })
            .unwrap();
        runtime
            .update_privacy_routing_flags(UpdatePrivacyRoutingInput {
                downgrade_threshold: Some(0.6),
                pause_threshold: Some(0.8),
                local_only_requests: Some(true),
                ..Default::default()
            })
            .unwrap();
        let config = std::fs::read_to_string(paths.config_file()).unwrap();
        let auth = std::fs::read_to_string(paths.auth_file()).unwrap();
        assert!(!config.contains(secret));
        assert!(auth.contains(secret));
        assert!(config.contains("new-model"));
        let status = runtime.get_providers_status().unwrap();
        assert_eq!(status.budget.downgrade_threshold, 0.6);
        assert_eq!(status.budget.pause_threshold, 0.8);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(paths.auth_file())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        assert!(
            !runtime
                .test_provider_connection("openai".into())
                .await
                .unwrap()
                .ok
        );
        assert!(
            runtime
                .list_provider_models("openai".into(), true)
                .await
                .is_err()
        );
        assert!(
            runtime
                .configure_provider(ConfigureProviderInput {
                    provider: "ollama".into(),
                    base_url: Some("http://example.com".into()),
                    ..Default::default()
                })
                .is_err()
        );
        runtime.clear_provider_api_key("openai".into()).unwrap();
        assert!(
            !std::fs::read_to_string(paths.auth_file())
                .unwrap()
                .contains(secret)
        );
    }
}
