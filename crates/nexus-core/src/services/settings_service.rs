use super::{NexusRuntime, err_str};
use crate::config::{KeySource, ModelTiers, NotificationsConfig, update_notifications_in_file};
use crate::providers::router::{ProviderTestResult, resolve_model_id};
use crate::redact::mask_key_prefix;
use crate::scheduler::{
    NotificationEventKind, RuntimeEvent, format_notification_body, is_within_quiet_hours,
    record_activity, should_dispatch_notification,
};
use crate::storage::sqlite::BudgetStatus;
use chrono::Timelike;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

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
    pub key_source: Option<String>,
    pub masked_key: Option<String>,
    pub base_url: Option<String>,
    pub monthly_cap_usd: Option<f64>,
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
    pub providers: Vec<ProviderStatus>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationTestResult {
    pub delivered: bool,
    pub suppressed_by_quiet_hours: bool,
    pub message: String,
}

impl NexusRuntime {
    pub fn get_budget_status(&self) -> Result<Vec<BudgetStatus>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let budget_cfg = &self.config.config.budget;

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

        let known = [("openai", "OpenAI"), ("gemini", "Google Gemini AI Studio")];

        let mut providers = Vec::with_capacity(known.len());
        for (id, label) in known {
            let resolved = cfg.resolve_api_key(id);
            let key_source = resolved.as_ref().map(|r| match r.source {
                KeySource::Env => "Env".to_string(),
                KeySource::AuthFile => "auth.json".to_string(),
                KeySource::ConfigFile => "config.jsonc".to_string(),
            });
            let masked_key = resolved.as_ref().map(|r| mask_key_prefix(&r.value));
            let base_url = cfg
                .config
                .providers
                .get(id)
                .and_then(|p| p.base_url.clone())
                .filter(|u| !u.trim().is_empty());
            let monthly_cap_usd = cfg.config.budget.monthly_usd.get(id).copied();

            providers.push(ProviderStatus {
                id: id.to_string(),
                label: label.to_string(),
                connected: resolved.is_some(),
                key_source,
                masked_key,
                base_url,
                monthly_cap_usd,
            });
        }

        let mut models = cfg.config.models.clone();
        models.image_gen =
            resolve_model_id(&cfg.config, cfg.config.effective_image_gen()).to_string();

        Ok(ProvidersStatus {
            config_dir: cfg.paths.root().display().to_string(),
            config_path: cfg.paths.config_file().display().to_string(),
            auth_path: auth_path.display().to_string(),
            auth_exists,
            auth_permissions_ok: perms_ok,
            models,
            providers,
        })
    }

    pub async fn test_provider_connection(
        &self,
        provider: String,
    ) -> Result<ProviderTestResult, crate::NexusError> {
        let cfg = self.reload();
        Ok(crate::router::test_provider_connection(&cfg, &provider).await)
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
