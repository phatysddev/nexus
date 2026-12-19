use std::path::{Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::NexusRuntime;
use super::image_sanitizer::{resolve_safe_asset_path, validate_and_sanitize_image};
use crate::config::{ToolPermission, update_privacy_settings_in_file};
use crate::domain::agent::{
    Agent, AgentArchetype, ReferenceImageEntry, ReferencePrivacyTier, VariantFidelity,
};
use crate::domain::approval::{
    ApprovalDecision, ApprovalRecord, ApprovalResolutionResult, ApprovalStatus, NewApproval,
    RiskLevel,
};
use crate::domain::chat::{ImageResponse, ImageVariantRequest, ReferenceImageInput};
use crate::governance::approvals::{
    create_approval, get_approval, mark_approval_resolved, record_audit_log,
};
use crate::providers::router::save_image_artifact;
use crate::redact::redact;
use crate::scheduler::{RuntimeEvent, record_activity};
use crate::storage::agent_store::AgentRegistry;
use crate::storage::artifact_repo::{ArtifactRecord, NewArtifact};
use crate::storage::sqlite::now_unix;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadReferenceImageInput {
    pub agent_id: String,
    pub filename: String,
    pub data_base64: Option<String>,
    pub source_path: Option<String>,
    pub privacy_tier: Option<ReferencePrivacyTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdHocReferenceUpload {
    pub filename: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateVariantsInput {
    pub conversation_id: Option<String>,
    pub agent_name: Option<String>,
    pub prompt: String,
    pub count: Option<u8>,
    pub fidelity: Option<VariantFidelity>,
    pub preserve_palette: Option<bool>,
    pub aspect_ratio: Option<String>,
    pub image_model: Option<String>,
    pub reference_ids: Option<Vec<String>>,
    #[serde(default)]
    pub reference_paths: Vec<String>,
    #[serde(default)]
    pub reference_uploads: Vec<AdHocReferenceUpload>,
    pub parent_artifact_id: Option<String>,
    pub local_only: Option<bool>,
    pub temporary: Option<bool>,
    #[serde(default)]
    pub bypass_approval: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantArtifactOutput {
    pub artifact_id: String,
    pub variant_index: u32,
    pub file_path: String,
    pub image_data_url: String,
    pub revised_prompt: Option<String>,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateVariantsOutput {
    pub run_id: String,
    pub agent: String,
    pub model: String,
    pub prompt_used: String,
    pub cost_usd: f64,
    pub fell_back: bool,
    pub exif_stripped: bool,
    pub variants: Vec<VariantArtifactOutput>,
    pub pending_approvals: Vec<ApprovalRecord>,
    pub status_message: Option<String>,
}

#[derive(Debug, Clone)]
struct PreparedReference {
    id: String,
    filename: String,
    preview_path: PathBuf,
    bytes: Vec<u8>,
    mime_type: String,
    width: u32,
    height: u32,
    privacy_tier: ReferencePrivacyTier,
}

fn decode_base64_payload(raw: &str) -> Result<Vec<u8>, crate::NexusError> {
    let trimmed = raw.trim();
    let b64 = match trimmed.split_once(";base64,") {
        Some((_, rest)) => rest,
        None => trimmed,
    };
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Invalid base64 image payload: {e}").into())
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-') {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "adhoc".into()
    } else {
        trimmed
    }
}

fn sanitize_filename(raw: &str, ext: &str) -> String {
    let stem = Path::new(raw)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("reference");
    let clean_stem = sanitize_slug(stem);
    format!("{clean_stem}.{ext}")
}

fn size_for_aspect_ratio(aspect: Option<&str>) -> &'static str {
    match aspect.map(str::trim) {
        Some("16:9") => "1536x1024",
        Some("9:16") => "1024x1536",
        _ => "1024x1024",
    }
}

fn build_variant_prompt(
    base_prompt: &str,
    agent: Option<&Agent>,
    fidelity: VariantFidelity,
    preserve_palette: bool,
) -> String {
    let mut parts = Vec::new();
    if let Some(a) = agent
        && let Some(ref style) = a.meta.style_prompt
        && !style.trim().is_empty()
    {
        parts.push(style.trim().to_string());
    }
    let fidelity_hint = match fidelity {
        VariantFidelity::Strict => {
            "Preserve the reference silhouette, composition, and core subject closely."
        }
        VariantFidelity::Balanced => {
            "Create cohesive variations inspired by the reference style and proportions."
        }
        VariantFidelity::Creative => {
            "Explore bold, creative variations while echoing the reference theme."
        }
    };
    parts.push(fidelity_hint.to_string());
    if preserve_palette {
        parts.push("Preserve the reference color palette and shading harmony.".into());
    }
    parts.push(base_prompt.trim().to_string());
    parts.join(" ")
}

impl NexusRuntime {
    pub fn upload_agent_reference_image(
        &self,
        input: UploadReferenceImageInput,
    ) -> Result<ReferenceImageEntry, crate::NexusError> {
        let cfg = self.reload();
        let agent_slug = sanitize_slug(&input.agent_id);
        let raw_bytes = if let Some(ref b64) = input.data_base64 {
            decode_base64_payload(b64)?
        } else if let Some(ref src) = input.source_path {
            std::fs::read(src.trim())?
        } else {
            return Err("Either dataBase64 or sourcePath is required.".into());
        };

        let sanitized = validate_and_sanitize_image(
            &raw_bytes,
            cfg.config.generative.max_reference_image_bytes,
            cfg.config.generative.strip_exif_on_upload,
        )?;

        let ref_dir = cfg.paths.agent_references_dir(&agent_slug);
        std::fs::create_dir_all(&ref_dir)?;

        let id = format!(
            "ref-{}-{}",
            now_unix(),
            &sanitized.sha256[..8.min(sanitized.sha256.len())]
        );
        let safe_name = sanitize_filename(&input.filename, sanitized.extension);
        let disk_name = format!("{id}-{safe_name}");
        let relative_path = format!("references/{agent_slug}/{disk_name}");
        let target_path = resolve_safe_asset_path(&cfg.paths.assets_dir(), &relative_path)?;
        std::fs::write(&target_path, &sanitized.bytes)?;

        let entry = ReferenceImageEntry {
            id,
            filename: safe_name,
            relative_path,
            mime_type: sanitized.mime_type,
            width: sanitized.width,
            height: sanitized.height,
            sha256: sanitized.sha256,
            privacy_tier: input.privacy_tier.unwrap_or(ReferencePrivacyTier::Private),
        };

        let agents_dir = cfg.paths.agents_dir();
        if let Ok((reg, _)) = AgentRegistry::load_dir(&agents_dir)
            && let Ok(agent) = reg.get(input.agent_id.trim())
        {
            let mut updated = agent.clone();
            updated.meta.reference_images.push(entry.clone());
            let _ = AgentRegistry::save_agent(&agents_dir, &updated);
        }

        Ok(entry)
    }

    pub fn delete_agent_reference_image(
        &self,
        agent_id: String,
        ref_id: String,
    ) -> Result<(), crate::NexusError> {
        let cfg = self.reload();
        let agents_dir = cfg.paths.agents_dir();
        let (reg, _) = AgentRegistry::load_dir(&agents_dir)?;
        let mut agent = reg.get(agent_id.trim())?.clone();

        let idx = agent
            .meta
            .reference_images
            .iter()
            .position(|r| r.id == ref_id.trim())
            .ok_or_else(|| format!("Reference image `{}` not found on agent `{}`.", ref_id, agent_id))?;

        let removed = agent.meta.reference_images.remove(idx);
        if let Ok(path) = resolve_safe_asset_path(&cfg.paths.assets_dir(), &removed.relative_path)
            && path.is_file()
        {
            let _ = std::fs::remove_file(path);
        }
        AgentRegistry::save_agent(&agents_dir, &agent)?;
        Ok(())
    }

    pub fn update_reference_privacy_tier(
        &self,
        agent_id: String,
        ref_id: String,
        privacy_tier: ReferencePrivacyTier,
    ) -> Result<ReferenceImageEntry, crate::NexusError> {
        let cfg = self.reload();
        let agents_dir = cfg.paths.agents_dir();
        let (reg, _) = AgentRegistry::load_dir(&agents_dir)?;
        let mut agent = reg.get(agent_id.trim())?.clone();

        let updated_entry = {
            let entry = agent
                .meta
                .reference_images
                .iter_mut()
                .find(|r| r.id == ref_id.trim())
                .ok_or_else(|| {
                    format!(
                        "Reference image `{}` not found on agent `{}`.",
                        ref_id, agent_id
                    )
                })?;
            entry.privacy_tier = privacy_tier;
            entry.clone()
        };

        AgentRegistry::save_agent(&agents_dir, &agent)?;
        Ok(updated_entry)
    }

    pub fn list_artifacts(
        &self,
        agent_id: Option<String>,
        limit: Option<usize>,
    ) -> Result<Vec<ArtifactRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_artifacts(agent_id.as_deref(), limit.unwrap_or(50))
            .map_err(Into::into)
    }

    pub fn save_artifact_as(
        &self,
        artifact_path: String,
        destination_path: String,
    ) -> Result<String, crate::NexusError> {
        let src = self.artifact_path(artifact_path)?;
        let dst = Path::new(destination_path.trim());
        if dst.as_os_str().is_empty() {
            return Err("Destination path is required.".into());
        }
        if let Some(parent) = dst.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&src, dst)?;
        Ok(dst.display().to_string())
    }

    pub async fn generate_asset_variants(
        &self,
        input: GenerateVariantsInput,
    ) -> Result<GenerateVariantsOutput, crate::NexusError> {
        let prompt_trimmed = input.prompt.trim().to_string();
        if prompt_trimmed.is_empty() {
            return Err("Prompt cannot be empty.".into());
        }

        let cfg = self.reload();
        let local_only =
            input.local_only.unwrap_or(false) || cfg.config.privacy.is_local_only_enforced();
        if local_only {
            return Err(crate::NexusError::LocalOnlyPolicyBlocked(
                "Cloud image transfer and Asset Variants generation are blocked while Local-only privacy mode is active."
                    .into(),
            ));
        }

        let agent = if let Some(name) = input.agent_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
            Some(reg.get(name)?.clone())
        } else {
            None
        };

        if let Some(ref a) = agent
            && a.archetype() != AgentArchetype::Generative
        {
            return Err(format!("Agent `{}` is not a Generative Agent.", a.name).into());
        }

        let agent_name = agent
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "asset-variants".into());
        let defaults = agent.as_ref().and_then(|a| a.meta.variant_defaults.clone());

        let count = input
            .count
            .or_else(|| defaults.as_ref().map(|d| d.count))
            .unwrap_or(cfg.config.generative.default_variant_count)
            .clamp(1, 6);
        let fidelity = input
            .fidelity
            .or_else(|| defaults.as_ref().map(|d| d.fidelity))
            .unwrap_or(VariantFidelity::Balanced);
        let preserve_palette = input
            .preserve_palette
            .or_else(|| defaults.as_ref().map(|d| d.preserve_palette))
            .unwrap_or(true);
        let aspect_ratio = input
            .aspect_ratio
            .clone()
            .or_else(|| defaults.as_ref().map(|d| d.aspect_ratio.clone()))
            .or_else(|| agent.as_ref().and_then(|a| a.meta.aspect_ratio.clone()));
        let size = size_for_aspect_ratio(aspect_ratio.as_deref()).to_string();

        let model_override = input
            .image_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| agent.as_ref().and_then(|a| a.meta.image_model.clone()))
            .unwrap_or_else(|| cfg.config.effective_image_gen().to_string());

        let mut prepared = self.prepare_reference_inputs(&cfg, agent.as_ref(), &input)?;
        let any_private = prepared
            .iter()
            .any(|r| r.privacy_tier == ReferencePrivacyTier::Private);
        let any_exif_stripped = cfg.config.generative.strip_exif_on_upload;

        if any_private && !input.bypass_approval.unwrap_or(false) {
            let policy = agent
                .as_ref()
                .and_then(|a| a.meta.reference_transfer_policy)
                .or_else(|| {
                    cfg.config
                        .governance
                        .action_matrix
                        .get("transferPrivateReferenceImages")
                        .copied()
                })
                .unwrap_or(ToolPermission::Ask);

            match policy {
                ToolPermission::Deny => {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = record_activity(
                        &db,
                        "cloud_image_transfer",
                        &agent_name,
                        "Blocked private reference image transfer",
                        "Policy is set to deny cloud transfer of private reference images.",
                        "denied",
                    );
                    self.events.emit(RuntimeEvent::ActivityUpdated);
                    return Err(
                        "Transfer of private reference images to cloud models is denied by policy."
                            .into(),
                    );
                }
                ToolPermission::Ask => {
                    let run_id = format!("var-{}", now_unix());
                    let scope_matched = {
                        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                        matches!(
                            crate::governance::scoped::evaluate_and_consume_scoped_approval(
                                &db,
                                &crate::governance::scoped::ScopedEvalRequest {
                                    agent_id: &agent_name,
                                    project_id: None,
                                    server_id: "cloud_image_transfer",
                                    tool_name: "transfer_reference_images",
                                    action_label: "Cloud Image Transfer",
                                    destination: &model_override,
                                    risk_level: RiskLevel::Medium,
                                    effective_policy: ToolPermission::Ask,
                                    local_only: cfg.config.privacy.local_only_requests,
                                    is_cloud_action: true,
                                    run_id: Some(&run_id),
                                },
                            ),
                            Ok(crate::governance::scoped::ScopedEvalOutcome::Matched(_))
                        )
                    };
                    if !scope_matched {
                        let rec = self.create_image_transfer_approval(
                            &run_id,
                            &agent_name,
                            &model_override,
                            count,
                            any_exif_stripped,
                            &prepared,
                            &input,
                        )?;
                        return Ok(GenerateVariantsOutput {
                            run_id,
                            agent: agent_name,
                            model: model_override,
                            prompt_used: prompt_trimmed,
                            cost_usd: 0.0,
                            fell_back: false,
                            exif_stripped: any_exif_stripped,
                            variants: Vec::new(),
                            pending_approvals: vec![rec],
                            status_message: Some(
                                "Paused at Cloud Image Transfer Privacy Gate for user approval."
                                    .into(),
                            ),
                        });
                    }
                }
                ToolPermission::Allow => {}
            }
        }

        let prompt_used =
            build_variant_prompt(&prompt_trimmed, agent.as_ref(), fidelity, preserve_palette);
        let run_id = format!("var-{}", now_unix());
        let ref_ids: Vec<String> = prepared.iter().map(|r| r.id.clone()).collect();
        let ref_ids_json = serde_json::to_string(&ref_ids).unwrap_or_else(|_| "[]".into());
        let ref_inputs: Vec<ReferenceImageInput> = prepared
            .drain(..)
            .map(|r| ReferenceImageInput {
                bytes: r.bytes,
                mime_type: r.mime_type,
                filename: r.filename,
            })
            .collect();

        let router = self.router();
        let variant_res = router
            .generate_image_variants(ImageVariantRequest {
                prompt: prompt_used.clone(),
                model: Some(model_override),
                size: Some(size),
                count,
                references: ref_inputs,
                background: false,
                local_only,
            })
            .await?;

        let subdir = agent
            .as_ref()
            .and_then(|a| a.meta.output_destination.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| sanitize_slug(&agent_name));
        let artifact_dir = cfg.paths.artifacts_dir().join(subdir);
        let provider = variant_res
            .model
            .split('/')
            .next()
            .unwrap_or("openai")
            .to_string();
        let per_cost = if variant_res.images.is_empty() {
            0.0
        } else {
            variant_res.cost_usd / (variant_res.images.len() as f64)
        };

        let mut variants = Vec::with_capacity(variant_res.images.len());
        for (idx, img) in variant_res.images.into_iter().enumerate() {
            let stem = format!("{run_id}-v{}", idx + 1);
            let img_resp = ImageResponse {
                bytes: img.bytes,
                mime_type: img.mime_type,
                model: variant_res.model.clone(),
                revised_prompt: img.revised_prompt.clone(),
                cost_usd: per_cost,
                fell_back: variant_res.fell_back,
            };
            let saved_path = save_image_artifact(&artifact_dir, &img_resp, &stem)?;
            let artifact_id = format!("art-{run_id}-{}", idx + 1);
            let file_path_str = saved_path.display().to_string();

            {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.insert_artifact(NewArtifact {
                    id: artifact_id.clone(),
                    run_id: run_id.clone(),
                    agent_id: agent_name.clone(),
                    kind: "variant".into(),
                    parent_artifact_id: input.parent_artifact_id.clone(),
                    variant_index: idx as u32,
                    file_path: file_path_str.clone(),
                    prompt_used: prompt_used.clone(),
                    provider: provider.clone(),
                    model: variant_res.model.clone(),
                    reference_ids_json: ref_ids_json.clone(),
                    cost_usd: per_cost,
                })?;
            }

            let b64 = base64::engine::general_purpose::STANDARD.encode(&img_resp.bytes);
            let data_url = format!("data:{};base64,{b64}", img_resp.mime_type);
            variants.push(VariantArtifactOutput {
                artifact_id,
                variant_index: idx as u32,
                file_path: file_path_str,
                image_data_url: data_url,
                revised_prompt: img_resp.revised_prompt,
                cost_usd: per_cost,
            });
        }

        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let _ = record_activity(
                &db,
                "generative_variants",
                &agent_name,
                &format!("Generated {} asset variant(s)", variants.len()),
                &format!("Model {} · ${:.4}", variant_res.model, variant_res.cost_usd),
                "done",
            );
        }
        self.events.emit(RuntimeEvent::ActivityUpdated);

        Ok(GenerateVariantsOutput {
            run_id,
            agent: agent_name,
            model: variant_res.model,
            prompt_used,
            cost_usd: variant_res.cost_usd,
            fell_back: variant_res.fell_back,
            exif_stripped: any_exif_stripped,
            variants,
            pending_approvals: Vec::new(),
            status_message: None,
        })
    }

    fn prepare_reference_inputs(
        &self,
        cfg: &crate::config::Config,
        agent: Option<&Agent>,
        input: &GenerateVariantsInput,
    ) -> Result<Vec<PreparedReference>, crate::NexusError> {
        let mut out = Vec::new();
        let max_bytes = cfg.config.generative.max_reference_image_bytes;
        let strip_exif = cfg.config.generative.strip_exif_on_upload;

        if let Some(a) = agent {
            for entry in &a.meta.reference_images {
                if let Some(ref filter) = input.reference_ids
                    && !filter.iter().any(|id| id == &entry.id)
                {
                    continue;
                }
                let path = resolve_safe_asset_path(&cfg.paths.assets_dir(), &entry.relative_path)?;
                let raw = std::fs::read(&path)?;
                let sanitized = validate_and_sanitize_image(&raw, max_bytes, strip_exif)?;
                out.push(PreparedReference {
                    id: entry.id.clone(),
                    filename: entry.filename.clone(),
                    preview_path: path,
                    bytes: sanitized.bytes,
                    mime_type: sanitized.mime_type,
                    width: sanitized.width,
                    height: sanitized.height,
                    privacy_tier: entry.privacy_tier,
                });
            }
        }

        let adhoc_dir = cfg.paths.agent_references_dir("_adhoc");
        std::fs::create_dir_all(&adhoc_dir)?;

        for (idx, path_str) in input.reference_paths.iter().enumerate() {
            let trimmed = path_str.trim();
            if trimmed.is_empty() {
                continue;
            }
            let src_path = Path::new(trimmed);
            let raw = std::fs::read(src_path)?;
            let sanitized = validate_and_sanitize_image(&raw, max_bytes, strip_exif)?;
            let filename = sanitize_filename(
                src_path.file_name().and_then(|s| s.to_str()).unwrap_or("ref"),
                sanitized.extension,
            );
            let id = format!("adhoc-{}-{idx}", now_unix());
            let rel = format!("references/_adhoc/{id}-{filename}");
            let preview_path = resolve_safe_asset_path(&cfg.paths.assets_dir(), &rel)?;
            std::fs::write(&preview_path, &sanitized.bytes)?;
            out.push(PreparedReference {
                id,
                filename,
                preview_path,
                bytes: sanitized.bytes,
                mime_type: sanitized.mime_type,
                width: sanitized.width,
                height: sanitized.height,
                privacy_tier: ReferencePrivacyTier::Private,
            });
        }

        for (idx, up) in input.reference_uploads.iter().enumerate() {
            let raw = decode_base64_payload(&up.data_base64)?;
            let sanitized = validate_and_sanitize_image(&raw, max_bytes, strip_exif)?;
            let filename = sanitize_filename(&up.filename, sanitized.extension);
            let id = format!("upload-{}-{idx}", now_unix());
            let rel = format!("references/_adhoc/{id}-{filename}");
            let preview_path = resolve_safe_asset_path(&cfg.paths.assets_dir(), &rel)?;
            std::fs::write(&preview_path, &sanitized.bytes)?;
            out.push(PreparedReference {
                id,
                filename,
                preview_path,
                bytes: sanitized.bytes,
                mime_type: sanitized.mime_type,
                width: sanitized.width,
                height: sanitized.height,
                privacy_tier: ReferencePrivacyTier::Private,
            });
        }

        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_image_transfer_approval(
        &self,
        run_id: &str,
        agent_name: &str,
        model_spec: &str,
        count: u8,
        exif_stripped: bool,
        prepared: &[PreparedReference],
        input: &GenerateVariantsInput,
    ) -> Result<ApprovalRecord, crate::NexusError> {
        let private_images: Vec<&PreparedReference> = prepared
            .iter()
            .filter(|r| r.privacy_tier == ReferencePrivacyTier::Private)
            .collect();

        let image_meta: Vec<Value> = private_images
            .iter()
            .map(|r| {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&r.bytes);
                let data_url = format!("data:{};base64,{b64}", r.mime_type);
                json!({
                    "id": r.id,
                    "filename": r.filename,
                    "previewPath": r.preview_path.display().to_string(),
                    "previewDataUrl": data_url,
                    "mimeType": r.mime_type,
                    "width": r.width,
                    "height": r.height,
                    "sizeBytes": r.bytes.len(),
                    "privacyTier": r.privacy_tier.as_str(),
                })
            })
            .collect();

        let mut resume_input = input.clone();
        // Store staged preview paths so approval resolution never depends on ephemeral uploads.
        let mut staged_paths: Vec<String> = input.reference_paths.clone();
        for r in prepared {
            if (r.id.starts_with("adhoc-") || r.id.starts_with("upload-"))
                && !staged_paths.contains(&r.preview_path.display().to_string())
            {
                staged_paths.push(r.preview_path.display().to_string());
            }
        }
        resume_input.reference_paths = staged_paths;
        resume_input.reference_uploads.clear();
        resume_input.bypass_approval = Some(true);

        let provider = model_spec.split('/').next().unwrap_or("cloud");
        let payload_json = serde_json::to_string_pretty(&json!({
            "kind": "cloud_image_transfer",
            "agentId": agent_name,
            "provider": provider,
            "model": model_spec,
            "variantCount": count,
            "exifStripped": exif_stripped,
            "images": image_meta,
            "excludedSecrets": ["API keys", "EXIF metadata", "GPS coordinates"],
            "resumeInput": resume_input,
        }))
        .unwrap_or_else(|_| "{}".into());

        let rec = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let rec = create_approval(
                &db,
                NewApproval {
                    run_id: run_id.to_string(),
                    agent_id: agent_name.to_string(),
                    project_name: "Generative Assets".into(),
                    server_id: "cloud_image_transfer".into(),
                    tool_name: "transfer_reference_images".into(),
                    action_label: format!(
                        "Transfer {} private reference image(s) to {}",
                        private_images.len(),
                        model_spec
                    ),
                    destination: model_spec.to_string(),
                    risk_level: RiskLevel::Medium,
                    payload_json,
                },
            )?;
            let _ = record_activity(
                &db,
                "approval_required",
                agent_name,
                "Cloud Image Transfer Approval Required",
                &format!(
                    "{} private image(s) awaiting approval for {}",
                    private_images.len(),
                    model_spec
                ),
                "pending",
            );
            rec
        };
        self.events.emit(RuntimeEvent::ApprovalCreated(&rec));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(rec)
    }

    pub(crate) async fn resolve_cloud_image_transfer_approval(
        &self,
        id: i64,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        let approval = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            get_approval(&db, id)?
                .ok_or_else(|| format!("approval `{id}` not found"))?
        };
        if approval.status != ApprovalStatus::Pending {
            return Err(format!("approval `{id}` has already been resolved").into());
        }

        if decision == ApprovalDecision::Deny {
            let updated = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                let rec = mark_approval_resolved(&db, id, ApprovalStatus::Denied)?;
                let _ = record_audit_log(
                    &db,
                    Some(id),
                    &rec.agent_id,
                    "cloud_image_transfer:transfer_reference_images",
                    "denied",
                    "User denied transfer of private reference images to cloud model.",
                );
                let _ = record_activity(
                    &db,
                    "cloud_image_transfer",
                    &rec.agent_id,
                    "Denied Cloud Image Transfer",
                    "User denied private reference image transfer.",
                    "denied",
                );
                rec
            };
            self.events.emit(RuntimeEvent::ApprovalResolved(&updated));
            self.events.emit(RuntimeEvent::ActivityUpdated);
            return Ok(ApprovalResolutionResult {
                approval: updated,
                executed: false,
                execution_outcome: "Cancelled cloud image transfer.".into(),
                tool_result: None,
            });
        }

        if decision == ApprovalDecision::ApproveScoped {
            let agents_dir = self.config.paths.agents_dir();
            let mut updated_agent_flag = false;
            if let Ok((reg, _)) = AgentRegistry::load_dir(&agents_dir)
                && let Ok(agent) = reg.get(&approval.agent_id)
            {
                let mut next_agent = agent.clone();
                next_agent.meta.reference_transfer_policy = Some(ToolPermission::Allow);
                if AgentRegistry::save_agent(&agents_dir, &next_agent).is_ok() {
                    updated_agent_flag = true;
                }
            }
            if !updated_agent_flag {
                let cfg = self.reload();
                let mut gov = cfg.config.governance;
                gov.action_matrix
                    .insert("transferPrivateReferenceImages".into(), ToolPermission::Allow);
                let _ = update_privacy_settings_in_file(
                    &self.config.paths.config_file(),
                    &gov,
                    &cfg.config.budget,
                );
                let _ = self.refresh();
            }
        }

        let payload_val: Value =
            serde_json::from_str(&approval.payload_json).unwrap_or_else(|_| json!({}));
        let mut resume_input: GenerateVariantsInput = serde_json::from_value(
            payload_val.get("resumeInput").cloned().unwrap_or(Value::Null),
        )
        .map_err(|e| format!("Invalid cloud image transfer resume payload: {e}"))?;
        resume_input.bypass_approval = Some(true);

        let gen_out = self.generate_asset_variants(resume_input).await?;
        let summary = format!(
            "Generated {} asset variant(s) via {} (${:.4})",
            gen_out.variants.len(),
            gen_out.model,
            gen_out.cost_usd
        );
        let outcome_payload = serde_json::to_string(&gen_out).unwrap_or_else(|_| summary.clone());

        let updated = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let rec = mark_approval_resolved(&db, id, decision.target_status())?;
            let outcome = if decision == ApprovalDecision::ApproveScoped {
                "approved_scoped"
            } else {
                "approved_once"
            };
            let _ = record_audit_log(
                &db,
                Some(id),
                &rec.agent_id,
                "cloud_image_transfer:transfer_reference_images",
                outcome,
                &redact(&summary),
            );
            rec
        };
        self.events.emit(RuntimeEvent::ApprovalResolved(&updated));
        self.events.emit(RuntimeEvent::ActivityUpdated);

        Ok(ApprovalResolutionResult {
            approval: updated,
            executed: true,
            execution_outcome: outcome_payload,
            tool_result: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::config::NexusPaths;
    use crate::scheduler::EventEmitter;
    use crate::services::image_sanitizer::tests::minimal_png;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[derive(Default)]
    struct NoopEvents;
    impl EventEmitter for NoopEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn setup_runtime(dir: &TempDir, openai_url: &str, local_only: bool) -> NexusRuntime {
        let paths = NexusPaths::from_root(dir.path());
        paths.ensure_dirs().unwrap();
        std::fs::write(
            paths.config_file(),
            format!(
                r#"{{
                    "providers": {{
                        "openai": {{ "apiKey": "sk-test-variant-123456", "baseUrl": "{openai_url}" }}
                    }},
                    "privacy": {{
                        "cloudModelUsage": {},
                        "localOnlyRequests": {}
                    }}
                }}"#,
                !local_only, local_only
            ),
        )
        .unwrap();
        NexusRuntime::at(paths, Arc::new(NoopEvents)).unwrap()
    }

    #[tokio::test]
    async fn local_only_blocks_variant_generation_strictly() {
        let dir = TempDir::new().unwrap();
        let rt = setup_runtime(&dir, "http://127.0.0.1:9", true);
        let err = rt
            .generate_asset_variants(GenerateVariantsInput {
                prompt: "Pixel mage".into(),
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert!(matches!(err, crate::NexusError::LocalOnlyPolicyBlocked(_)), "{err:?}");
    }

    #[tokio::test]
    async fn private_reference_pauses_at_approval_gate_resumes_and_records_lineage() {
        let dir = TempDir::new().unwrap();
        let server = MockServer::start().await;
        let out_png = minimal_png(32, 32, false);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&out_png);

        Mock::given(method("POST"))
            .and(path("/images/edits"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "output_format": "png",
                "data": [
                    { "b64_json": b64, "revised_prompt": "variant 1" },
                    { "b64_json": b64, "revised_prompt": "variant 2" }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let rt = setup_runtime(&dir, &server.uri(), false);
        let ref_png = minimal_png(48, 48, true);
        let ref_b64 = base64::engine::general_purpose::STANDARD.encode(&ref_png);
        let uploaded = rt
            .upload_agent_reference_image(UploadReferenceImageInput {
                agent_id: "pixel-gen-style".into(),
                filename: "mage-ref.png".into(),
                data_base64: Some(ref_b64),
                source_path: None,
                privacy_tier: Some(ReferencePrivacyTier::Private),
            })
            .unwrap();
        assert_eq!(uploaded.privacy_tier, ReferencePrivacyTier::Private);
        assert_eq!((uploaded.width, uploaded.height), (48, 48));

        // 1. First invocation halts at Approval Gate before calling OpenAI /images/edits.
        let paused = rt
            .generate_asset_variants(GenerateVariantsInput {
                agent_name: Some("pixel-gen-style".into()),
                prompt: "Ice wizard variants".into(),
                count: Some(2),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(paused.variants.is_empty());
        assert_eq!(paused.pending_approvals.len(), 1);
        let approval_id = paused.pending_approvals[0].id;
        assert_eq!(paused.pending_approvals[0].server_id, "cloud_image_transfer");
        assert!(paused.exif_stripped);

        // 2. Approving executes /images/edits once and writes SQLite artifact lineage.
        let resolved = rt
            .resolve_approval(approval_id, "approve_once".into())
            .await
            .unwrap();
        assert_eq!(resolved.approval.status, ApprovalStatus::ApprovedOnce);
        let resumed: GenerateVariantsOutput =
            serde_json::from_str(&resolved.execution_outcome).unwrap();
        assert_eq!(resumed.variants.len(), 2);

        let artifacts = rt
            .list_artifacts(Some("pixel-gen-style".into()), Some(10))
            .unwrap();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(artifacts[0].kind, "variant");
        assert!(artifacts[0].reference_ids_json.contains(&uploaded.id));
    }

    #[tokio::test]
    async fn denying_cloud_image_transfer_logs_activity_and_never_calls_provider() {
        let dir = TempDir::new().unwrap();
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/images/edits"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        let rt = setup_runtime(&dir, &server.uri(), false);
        let ref_png = minimal_png(24, 24, false);
        let ref_b64 = base64::engine::general_purpose::STANDARD.encode(&ref_png);
        let paused = rt
            .generate_asset_variants(GenerateVariantsInput {
                agent_name: Some("pixel-gen-style".into()),
                prompt: "Denied variant".into(),
                reference_uploads: vec![AdHocReferenceUpload {
                    filename: "secret.png".into(),
                    data_base64: ref_b64,
                }],
                ..Default::default()
            })
            .await
            .unwrap();
        let approval_id = paused.pending_approvals[0].id;

        let resolved = rt
            .resolve_approval(approval_id, "deny".into())
            .await
            .unwrap();
        assert_eq!(resolved.approval.status, ApprovalStatus::Denied);
        assert!(rt.list_artifacts(None, None).unwrap().is_empty());
    }
}
