//! Phase 2A creative built-in tools (`image_generate`, `image_edit`) for General Chat.

use std::path::Path;

use base64::Engine;
use serde_json::{Value, json};

use crate::config::{ToolPermission, resolve_model_id};
use crate::domain::approval::{ApprovalRecord, NewApproval, RiskLevel};
use crate::domain::chat::{
    ChatMessage, ImageRequest, ImageResponse, ImageVariantRequest, ModelRef, ReferenceImageInput,
};
use crate::governance::approvals::{ApprovalExecution, queue_execution_in_generation};
use crate::providers::router::{Router, RouterError, save_image_artifact};
use crate::redact::redact;
use crate::scheduler::{RuntimeEvent, record_activity};
use crate::services::artifact_service::{
    ConversationalEdit, GenerateVariantsInput, IMAGE_TRANSFER_ACTION, IMAGE_TRANSFER_PROJECT,
    IMAGE_TRANSFER_SERVER, IMAGE_TRANSFER_TOOL, ImageTransferArgs, ImageTransferPurpose,
    image_scope_target,
};
use crate::services::chat_service::{ChatToolProgressEvent, GENERAL_CHAT_AGENT_ID, short_prompt};
use crate::services::image_sanitizer::{sha256_hex, validate_and_sanitize_image};
use crate::services::image_target::{ImageTargetResolution, resolve_edit_image_target};
use crate::services::raster_prompt::{
    IMAGE_PROMPT_FORMAT, enhancement_request, select_raster_prompt,
};
use crate::storage::artifact_repo::NewArtifact;
use crate::storage::safe_fs;

use super::builtins::{
    BuiltinImageArtifact, BuiltinToolContext, BuiltinToolError, BuiltinToolOutput, arg_str,
    effective_builtin_permission_with_config, find_builtin_tool,
};

pub(super) const GENERAL_ARTIFACTS_SUBDIR: &str = "general";

fn image_prompt(args: &Value) -> Result<&str, BuiltinToolError> {
    ["prompt", "image_prompt", "imagePrompt", "description"]
        .into_iter()
        .find_map(|key| arg_str(args, key))
        .ok_or_else(|| {
            BuiltinToolError::InvalidArguments("Invalid arguments: missing prompt".into())
        })
}

fn image_dimensions(args: &Value) -> Result<(&'static str, &'static str), BuiltinToolError> {
    let ratio = arg_str(args, "aspect_ratio")
        .or_else(|| arg_str(args, "aspectRatio"))
        .or_else(|| arg_str(args, "size"));
    let key = ratio
        .unwrap_or("1:1")
        .to_ascii_lowercase()
        .replace(' ', "")
        .replace(['×', '/', 'x'], ":");
    match key.as_str() {
        "auto" | "default" | "square" | "1:1" | "512:512" | "1024:1024" => Ok(("1024x1024", "1:1")),
        "landscape" | "wide" | "16:9" | "3:2" | "1536:1024" => Ok(("1536x1024", "16:9")),
        "4:3" => Ok(("1536x1024", "4:3")),
        "portrait" | "vertical" | "9:16" | "2:3" | "3:4" | "1024:1536" => Ok(("1024x1536", "9:16")),
        _ => Err(BuiltinToolError::InvalidArguments(
            "Invalid arguments: unsupported aspect_ratio or size (use 1:1, 16:9, 4:3 or 9:16)"
                .into(),
        )),
    }
}

fn validate_format(format: Option<&str>) -> Result<(), BuiltinToolError> {
    match format
        .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
        .as_deref()
    {
        None | Some("png" | "webp" | "image/png" | "image/webp" | "auto") => Ok(()),
        _ => Err(BuiltinToolError::InvalidArguments(
            "Invalid arguments: unsupported format (use png or webp)".into(),
        )),
    }
}

fn missing_image_model_err() -> BuiltinToolError {
    BuiltinToolError::Message(
        "No image generation model is configured. Configure routing.imageGen in Settings → Models & Providers."
            .into(),
    )
}

fn enforce_cloud_image_allowed(
    ctx: &BuiltinToolContext<'_>,
    action: &str,
) -> Result<(), BuiltinToolError> {
    if ctx.local_only || ctx.config.config.privacy.is_local_only_enforced() {
        return Err(BuiltinToolError::LocalOnly(format!(
            "Cloud {action} is blocked while Local-only privacy mode is active."
        )));
    }
    Ok(())
}

async fn enhance_prompt_safely(
    ctx: &BuiltinToolContext<'_>,
    raw_prompt: &str,
    system_guidance: &str,
) -> Result<(String, f64, u64, u64, u64), BuiltinToolError> {
    let messages = vec![
        ChatMessage::system(format!("{IMAGE_PROMPT_FORMAT}\n\n{system_guidance}")),
        ChatMessage::user(raw_prompt),
    ];
    let enhancer_req = enhancement_request(messages, None, ctx.local_only);
    match ctx.router.enhance_image_prompt(enhancer_req).await {
        Ok(enhanced) => {
            let text =
                select_raster_prompt(Some(&enhanced.content), || raw_prompt.trim()).to_owned();
            Ok((
                text,
                enhanced.cost_usd,
                enhanced.usage.input_tokens,
                enhanced.usage.cached_tokens,
                enhanced.usage.output_tokens,
            ))
        }
        Err(RouterError::LocalOnlyPolicyBlocked(msg)) => Err(BuiltinToolError::LocalOnly(msg)),
        Err(RouterError::BudgetExhausted { provider }) => Err(BuiltinToolError::Message(format!(
            "Monthly budget exhausted for `{provider}`."
        ))),
        Err(RouterError::BudgetPaused { provider }) => Err(BuiltinToolError::Message(format!(
            "Budget is at pause threshold for `{provider}`."
        ))),
        Err(RouterError::MissingModel(_)) => Ok((raw_prompt.trim().to_owned(), 0.0, 0, 0, 0)),
        Err(_) => Ok((raw_prompt.trim().to_owned(), 0.0, 0, 0, 0)),
    }
}

fn emit_image_progress(
    ctx: &BuiltinToolContext<'_>,
    tool_name: &str,
    model: &str,
    count: u32,
    aspect_ratio: Option<&str>,
) {
    if let (Some(events), Some(thread_id)) = (
        ctx.events,
        ctx.thread_id.map(str::trim).filter(|id| !id.is_empty()),
    ) {
        let safe_model = redact(model);
        crate::services::activity::image(tool_name == "image_edit");
        events.emit(RuntimeEvent::ChatToolProgress(ChatToolProgressEvent {
            request_id: crate::services::activity::id(),
            thread_id,
            phase: "generating_image",
            tool_name,
            model: safe_model.as_ref(),
            count,
            aspect_ratio,
        }));
    }
}

pub(super) async fn exec_image_generate(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, BuiltinToolError> {
    // Privacy check MUST happen before any prompt enhancement or outbound HTTP request.
    enforce_cloud_image_allowed(ctx, "image generation")?;

    let raw_prompt = image_prompt(args)?;
    // One call always produces one image. Never forward model-supplied counts or quality.
    let (size, aspect_ratio) = image_dimensions(args)?;
    validate_format(arg_str(args, "format"))?;

    let image_model = ctx
        .config
        .config
        .effective_image_gen()
        .map(str::to_owned)
        .ok_or_else(missing_image_model_err)?;
    let resolved_model = resolve_model_id(&ctx.config.config, &image_model).to_string();

    emit_image_progress(
        ctx,
        "image_generate",
        &resolved_model,
        1,
        Some(aspect_ratio),
    );

    let (final_prompt, enhancer_cost, in_tok, cached_tok, out_tok) = enhance_prompt_safely(
        ctx,
        raw_prompt,
        "Refine this user request into one concise plain-text visual prompt.",
    )
    .await?;

    let img = ctx
        .router
        .generate_image_once(ImageRequest {
            prompt: final_prompt.clone(),
            model: Some(resolved_model),
            size: Some(size.to_string()),
            background: false,
            local_only: ctx.local_only,
        })
        .await
        .map_err(|err| match err {
            RouterError::LocalOnlyPolicyBlocked(msg) => BuiltinToolError::LocalOnly(msg),
            other => BuiltinToolError::Message(redact(&other.to_string()).into_owned()),
        })?;

    let artifacts_root = ctx.paths.artifacts_dir();
    let artifact_dir = artifacts_root.join(GENERAL_ARTIFACTS_SUBDIR);
    safe_fs::check(&artifacts_root, &artifact_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    safe_fs::mkdir(&artifact_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let saved_path = save_image_artifact(&artifact_dir, &img, GENERAL_ARTIFACTS_SUBDIR)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let file_path_str = saved_path.display().to_string();
    let artifact_id = format!("art-image-{:032x}", rand::random::<u128>());
    let provider = img.model.split('/').next().unwrap_or_default().to_string();

    {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.insert_artifact(NewArtifact {
            id: artifact_id.clone(),
            run_id: artifact_id.clone(),
            agent_id: GENERAL_CHAT_AGENT_ID.into(),
            kind: "image".into(),
            parent_artifact_id: None,
            edited_from: None,
            variant_index: 0,
            file_path: file_path_str.clone(),
            prompt_used: short_prompt(raw_prompt),
            provider,
            model: img.model.clone(),
            reference_ids_json: "[]".into(),
            cost_usd: img.cost_usd,
        })
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&img.bytes);
    let data_url = format!("data:{};base64,{b64}", img.mime_type);
    let total_cost = enhancer_cost + img.cost_usd;

    Ok(BuiltinToolOutput {
        payload: json!({
            "artifactId": artifact_id,
            "imageModel": img.model,
            "status": "generated",
            "note": "The generated image is already displayed in ChatImageShowcase. Do not repeat file paths or say 'Generated image via ...'.",
        }),
        summary: format!("Generated image via {}", redact(&img.model)),
        generated_image: Some(BuiltinImageArtifact {
            artifact_id: artifact_id.clone(),
            run_id: artifact_id,
            parent_artifact_id: None,
            edited_from: None,
            artifact_path: file_path_str,
            image_model: img.model,
            image_mime_type: img.mime_type,
            enhanced_prompt: Some(final_prompt),
            image_data_url: data_url,
            exif_stripped: false,
            cost_usd: total_cost,
            input_tokens: in_tok,
            cached_tokens: cached_tok,
            output_tokens: out_tok,
        }),
        ..Default::default()
    })
}

fn metadata_references_artifact(meta: &Value, target_id: &str) -> bool {
    if meta["artifactId"].as_str() == Some(target_id) {
        return true;
    }
    if meta["variants"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|v| v["artifactId"].as_str() == Some(target_id))
    }) {
        return true;
    }
    false
}

enum ResolvedEditTarget {
    Selected { id: String, file_path: String },
    Ambiguous(Vec<String>),
}

fn validate_target_belongs_to_thread(
    ctx: &BuiltinToolContext<'_>,
    id: &str,
) -> Result<(), BuiltinToolError> {
    let in_recent = ctx.recent_artifacts.iter().any(|a| a.artifact_id == id);
    let in_thread_db = if !in_recent && !ctx.temporary {
        if let Some(thread_id) = ctx.thread_id {
            let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
            db.recent_assistant_visual_metadata(thread_id)
                .map(|rows| {
                    rows.iter()
                        .any(|(_, meta)| metadata_references_artifact(meta, id))
                })
                .unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    };
    if !in_recent && !in_thread_db {
        return Err(BuiltinToolError::Message(format!(
            "target_artifact_id `{id}` does not belong to the active chat thread."
        )));
    }
    Ok(())
}

fn resolve_thread_target_artifact(
    ctx: &BuiltinToolContext<'_>,
    llm_target: Option<&str>,
    user_prompt: &str,
) -> Result<ResolvedEditTarget, BuiltinToolError> {
    if let Some(id) = llm_target {
        validate_target_belongs_to_thread(ctx, id)?;
    }

    let target_id = if !ctx.recent_artifacts.is_empty() {
        // Never pass LLM-guessed `llm_target` as `explicit_user_target`:
        // only user-clicked / active selections bypass ambiguity detection.
        match resolve_edit_image_target(
            user_prompt,
            ctx.recent_artifacts,
            ctx.explicit_source_artifact_id,
        ) {
            ImageTargetResolution::NoImages => {
                return Err(BuiltinToolError::Message(
                    "No image artifact found in this chat thread to edit. Generate or attach an image first."
                        .into(),
                ));
            }
            ImageTargetResolution::Ambiguous(choices) => {
                return Ok(ResolvedEditTarget::Ambiguous(choices));
            }
            ImageTargetResolution::Resolved(id) => id,
        }
    } else if let Some(id) = ctx.explicit_source_artifact_id.or(llm_target) {
        validate_target_belongs_to_thread(ctx, id)?;
        id.to_string()
    } else {
        return Err(BuiltinToolError::Message(
            "No image artifact found in this chat thread to edit. Generate or attach an image first."
                .into(),
        ));
    };

    let artifact = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.get_artifact(&target_id)
            .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?
            .ok_or_else(|| {
                BuiltinToolError::Message(format!("artifact `{target_id}` was not found."))
            })?
    };

    if !matches!(artifact.kind.as_str(), "image" | "variant") {
        return Err(BuiltinToolError::Message(format!(
            "artifact `{target_id}` is not an image artifact."
        )));
    }
    let artifacts_root = ctx.paths.artifacts_dir();
    let src_path = Path::new(&artifact.file_path);
    safe_fs::check(&artifacts_root, src_path)
        .map_err(|_| {
            BuiltinToolError::Message(
                "The target image is outside the NEXUS artifacts directory.".into(),
            )
        })?
        .filter(std::fs::Metadata::is_file)
        .ok_or_else(|| {
            BuiltinToolError::Message("The target image file is unavailable on disk.".into())
        })?;

    Ok(ResolvedEditTarget::Selected {
        id: artifact.id,
        file_path: artifact.file_path,
    })
}

struct ImageEditApprovalRequest<'a> {
    run_id: &'a str,
    source_id: &'a str,
    source_name: &'a str,
    prompt: &'a str,
    model_spec: &'a str,
    base_url: &'a str,
    sanitized: &'a crate::services::image_sanitizer::SanitizedImage,
}

fn queue_image_edit_approval(
    ctx: &BuiltinToolContext<'_>,
    req: ImageEditApprovalRequest<'_>,
) -> Result<ApprovalRecord, BuiltinToolError> {
    let ImageEditApprovalRequest {
        run_id,
        source_id,
        source_name,
        prompt,
        model_spec,
        base_url,
        sanitized,
    } = req;
    let assets_dir = ctx.paths.assets_dir();
    safe_fs::mkdir(&assets_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let assets_root = assets_dir
        .canonicalize()
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let adhoc_dir = assets_root.join("references").join("_adhoc");
    safe_fs::mkdir(&adhoc_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let staged_name = format!("edit-{run_id}.{}", sanitized.extension);
    let staged_path = adhoc_dir.join(&staged_name);
    safe_fs::write(&assets_root, &staged_path, &sanitized.bytes)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;

    let resume_input = GenerateVariantsInput {
        conversation_id: ctx.thread_id.map(str::to_owned),
        agent_name: None,
        prompt: prompt.to_string(),
        count: Some(1),
        fidelity: None,
        preserve_palette: None,
        aspect_ratio: None,
        image_model: Some(model_spec.to_string()),
        reference_ids: Some(Vec::new()),
        reference_paths: vec![staged_path.display().to_string()],
        reference_uploads: Vec::new(),
        parent_artifact_id: Some(source_id.to_string()),
        reference_artifact_ids: Vec::new(),
        local_only: Some(false),
        temporary: Some(ctx.temporary),
    };

    let arguments = serde_json::to_value(ImageTransferArgs {
        transfer_purpose: ImageTransferPurpose::ImageEdit,
        edit: Some(ConversationalEdit {
            source_name: source_name.to_string(),
        }),
        edited_from: Some(source_name.to_string()),
        input: resume_input,
        reference_hashes: vec![sanitized.sha256.clone()],
        base_url: base_url.to_string(),
    })
    .map_err(|_| {
        BuiltinToolError::Message("Could not prepare image edit approval payload.".into())
    })?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&sanitized.bytes);
    let data_url = format!("data:{};base64,{b64}", sanitized.mime_type);
    let provider = model_spec.split('/').next().unwrap_or("cloud");
    let estimated_cost = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.pricing().known_image_cost(model_spec, 1)
    };
    let payload_json = serde_json::to_string_pretty(&json!({
        "kind": "cloud_image_transfer",
        "transferPurpose": ImageTransferPurpose::ImageEdit.as_str(),
        "agentId": GENERAL_CHAT_AGENT_ID,
        "provider": provider,
        "model": model_spec,
        "variantCount": 1,
        "estimatedCostUsd": estimated_cost,
        "exifStripped": true,
        "editedFrom": source_name,
        "images": [{
            "id": source_id,
            "filename": source_name,
            "previewPath": staged_path.display().to_string(),
            "previewDataUrl": data_url,
            "mimeType": sanitized.mime_type,
            "width": sanitized.width,
            "height": sanitized.height,
            "sizeBytes": sanitized.bytes.len(),
            "privacyTier": "private",
        }],
        "excludedSecrets": ["API keys", "EXIF metadata", "GPS coordinates"],
    }))
    .unwrap_or_else(|_| "{}".into());

    let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
    let rec = queue_execution_in_generation(
        &db,
        NewApproval {
            origin: crate::domain::approval::ApprovalOrigin::ChatInline,
            source_label: None,
            run_id: run_id.to_string(),
            agent_id: GENERAL_CHAT_AGENT_ID.into(),
            project_name: IMAGE_TRANSFER_PROJECT.into(),
            server_id: IMAGE_TRANSFER_SERVER.into(),
            tool_name: IMAGE_TRANSFER_TOOL.into(),
            action_label: IMAGE_TRANSFER_ACTION.into(),
            destination: model_spec.to_string(),
            risk_level: RiskLevel::Medium,
            payload_json,
        },
        ApprovalExecution::ImageTransfer {
            arguments,
            target_key: image_scope_target(model_spec, base_url),
            project_id: None,
        },
        ctx.stop_generation,
    )
    .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let _ = record_activity(
        &db,
        "approval_required",
        GENERAL_CHAT_AGENT_ID,
        "Cloud Image Transfer Approval Required",
        &format!("1 private image awaiting approval for {model_spec}"),
        "requested",
    );
    Ok(rec)
}

pub(super) async fn exec_image_edit(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, BuiltinToolError> {
    // Privacy check MUST happen before any prompt enhancement or outbound HTTP request.
    enforce_cloud_image_allowed(ctx, "image editing")?;

    let raw_prompt = image_prompt(args)?;
    let explicit_target = arg_str(args, "target_artifact_id");

    let image_model = ctx
        .config
        .config
        .effective_image_gen()
        .map(str::to_owned)
        .ok_or_else(missing_image_model_err)?;
    let resolved_model = resolve_model_id(&ctx.config.config, &image_model).to_string();
    let model = ModelRef::parse(&resolved_model)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let destination = model.to_string();

    let user_prompt = ctx.user_prompt.unwrap_or(raw_prompt);
    let (source_id, source_file_path) = match resolve_thread_target_artifact(
        ctx,
        explicit_target,
        user_prompt,
    )? {
        ResolvedEditTarget::Selected { id, file_path } => (id, file_path),
        ResolvedEditTarget::Ambiguous(choices) => {
            return Ok(BuiltinToolOutput {
                payload: json!({
                    "error": "ambiguous_target",
                    "message": "Multiple images exist in this thread; user must select which image to edit.",
                }),
                summary: "Needs image selection".into(),
                edit_source_choices: choices,
                ..Default::default()
            });
        }
    };
    let source_path = Path::new(&source_file_path);
    let source_name = source_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| redact(n).into_owned())
        .unwrap_or_else(|| "previous-image.png".into());

    let max_bytes = ctx.config.config.generative.max_reference_image_bytes;
    let raw_bytes = safe_fs::read_bounded(&ctx.paths.artifacts_dir(), source_path, max_bytes)
        .map_err(|_| {
            BuiltinToolError::Message(
                "The target image is missing, invalid, or exceeds size limits.".into(),
            )
        })?;
    // Always strip EXIF/metadata before hashing or uploading.
    let sanitized = validate_and_sanitize_image(&raw_bytes, max_bytes, true)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;

    let router = Router::without_redirects(ctx.config, ctx.db.clone())
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let base_url = router
        .base_url(&model.provider)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;

    let effective_policy = find_builtin_tool("image_edit")
        .map(|spec| {
            effective_builtin_permission_with_config(
                spec,
                &ctx.config.config,
                &ctx.config.config.chat.builtin_tool_policies,
            )
        })
        .unwrap_or(ToolPermission::Ask);

    if effective_policy == ToolPermission::Deny {
        return Err(BuiltinToolError::Message(
            "image_edit is denied by policy.".into(),
        ));
    }

    let run_id = format!(
        "edit-{}-{:016x}",
        crate::storage::sqlite::now_unix(),
        rand::random::<u64>()
    );
    let mut scoped_use = None;
    if effective_policy == ToolPermission::Ask {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        scoped_use = if ctx.mcp.autonomy.allows_scopes() {
            crate::governance::scoped::evaluate_scoped_approval(
                &db,
                crate::governance::scoped::ScopedEvalRequest {
                    agent_id: GENERAL_CHAT_AGENT_ID,
                    project_id: None,
                    server_id: IMAGE_TRANSFER_SERVER,
                    tool_name: IMAGE_TRANSFER_TOOL,
                    action_label: IMAGE_TRANSFER_ACTION,
                    destination: &destination,
                    risk_level: RiskLevel::Medium,
                    effective_policy,
                    local_only: false,
                    is_cloud_action: true,
                    run_id: Some(&run_id),
                },
                &image_scope_target(&destination, &base_url),
            )
            .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?
        } else {
            None
        };
        drop(db);

        if scoped_use.is_none() {
            let approval = queue_image_edit_approval(
                ctx,
                ImageEditApprovalRequest {
                    run_id: &run_id,
                    source_id: &source_id,
                    source_name: &source_name,
                    prompt: raw_prompt,
                    model_spec: &destination,
                    base_url: &base_url,
                    sanitized: &sanitized,
                },
            )?;
            return Ok(BuiltinToolOutput {
                payload: json!({
                    "error": "approval_required",
                    "approvalId": approval.id,
                    "message": format!("Cloud Image Transfer approval #{} required before editing `{source_name}`.", approval.id),
                }),
                summary: format!(
                    "Paused — queued Cloud Image Transfer Approval #{}",
                    approval.id
                ),
                pending_approval: Some(approval),
                ..Default::default()
            });
        }
    }

    emit_image_progress(ctx, "image_edit", &destination, 1, None);

    let (change, enhancer_cost, in_tok, cached_tok, out_tok) = enhance_prompt_safely(
        ctx,
        raw_prompt,
        "Describe only the requested visual change cleanly for an image-editing model.",
    )
    .await?;
    let prompt_used = format!(
        "Edit the attached image. Preserve its subject, composition, and pose. Preserve details outside the requested change.\nRequested change: {change}"
    );
    let request = ImageVariantRequest {
        prompt: prompt_used.clone(),
        model: Some(destination.clone()),
        size: Some("1024x1024".into()),
        count: 1,
        references: vec![ReferenceImageInput {
            bytes: sanitized.bytes.clone(),
            mime_type: sanitized.mime_type.clone(),
            filename: source_name.clone(),
        }],
        background: false,
        local_only: false,
    };

    let expected_hash = sanitized.sha256.clone();
    let cfg_paths = ctx.paths.clone();
    let expected_base_url = base_url.clone();
    let db_arc = ctx.db.clone();
    let variant_res = router
        .generate_private_image_variants(&model, request, |references| {
            let blocked = |message: &str| RouterError::ImageTransferBlocked(message.into());
            let latest = crate::config::Config::load(cfg_paths.clone())
                .map_err(|_| blocked("Could not verify current privacy configuration"))?;
            if latest.config.privacy.is_local_only_enforced() {
                return Err(blocked("Local-only privacy mode is active"));
            }
            if latest
                .config
                .provider_base_url(&model.provider)
                .map(|url| url.trim_end_matches('/'))
                != Some(expected_base_url.as_str())
            {
                return Err(blocked("The provider endpoint has changed"));
            }
            let latest_policy = find_builtin_tool("image_edit")
                .map(|spec| {
                    effective_builtin_permission_with_config(
                        spec,
                        &latest.config,
                        &latest.config.chat.builtin_tool_policies,
                    )
                })
                .unwrap_or(ToolPermission::Ask);
            if latest_policy == ToolPermission::Deny {
                return Err(blocked("Current policy denies image editing"));
            }
            if !references
                .iter()
                .map(|img| sha256_hex(&img.bytes))
                .eq(std::iter::once(expected_hash.clone()))
            {
                return Err(blocked("The sanitized reference bytes changed"));
            }
            if let Some(scope) = scoped_use.take() {
                if latest.config.governance.autonomy_level == crate::config::AutonomyLevel::Manual {
                    return Err(blocked("Current autonomy level requires approval"));
                }
                let db = db_arc.lock().unwrap_or_else(|e| e.into_inner());
                if !scope.consume(&db)? {
                    return Err(blocked("The scoped approval is no longer available"));
                }
            } else if latest_policy == ToolPermission::Ask {
                return Err(blocked("Current policy requires approval"));
            }
            Ok(())
        })
        .await
        .map_err(|err| match err {
            RouterError::LocalOnlyPolicyBlocked(msg) => BuiltinToolError::LocalOnly(msg),
            other => BuiltinToolError::Message(redact(&other.to_string()).into_owned()),
        })?;

    let first = variant_res
        .images
        .into_iter()
        .next()
        .ok_or_else(|| BuiltinToolError::Message("Image edit returned no images.".into()))?;
    let img_resp = ImageResponse {
        bytes: first.bytes,
        mime_type: first.mime_type,
        model: variant_res.model.clone(),
        revised_prompt: first.revised_prompt,
        cost_usd: variant_res.cost_usd,
        fell_back: variant_res.fell_back,
    };

    let artifacts_root = ctx.paths.artifacts_dir();
    let artifact_dir = artifacts_root.join(GENERAL_ARTIFACTS_SUBDIR);
    safe_fs::check(&artifacts_root, &artifact_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    safe_fs::mkdir(&artifact_dir)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let stem = format!("{run_id}-v1");
    let saved_path = save_image_artifact(&artifact_dir, &img_resp, &stem)
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    let file_path_str = saved_path.display().to_string();
    let artifact_id = format!("art-{run_id}-1");
    let provider = img_resp
        .model
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string();

    {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.insert_artifact(NewArtifact {
            id: artifact_id.clone(),
            run_id: run_id.clone(),
            agent_id: GENERAL_CHAT_AGENT_ID.into(),
            kind: "variant".into(),
            parent_artifact_id: Some(source_id.clone()),
            edited_from: Some(source_name.clone()),
            variant_index: 0,
            file_path: file_path_str.clone(),
            prompt_used: short_prompt(raw_prompt),
            provider,
            model: img_resp.model.clone(),
            reference_ids_json: json!([source_id]).to_string(),
            cost_usd: img_resp.cost_usd,
        })
        .map_err(|e| BuiltinToolError::Message(redact(&e.to_string()).into_owned()))?;
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&img_resp.bytes);
    let data_url = format!("data:{};base64,{b64}", img_resp.mime_type);
    let total_cost = enhancer_cost + img_resp.cost_usd;

    Ok(BuiltinToolOutput {
        payload: json!({
            "artifactId": artifact_id,
            "parentArtifactId": source_id,
            "editedFrom": source_name,
            "imageModel": img_resp.model,
            "exifStripped": true,
            "status": "edited",
            "note": "The edited image is already displayed in ChatImageShowcase. Do not repeat file paths or say 'Edited image via ...'.",
        }),
        summary: format!("Edited image {source_name} via {}", redact(&img_resp.model)),
        generated_image: Some(BuiltinImageArtifact {
            artifact_id,
            run_id,
            parent_artifact_id: Some(source_id),
            edited_from: Some(source_name),
            artifact_path: file_path_str,
            image_model: img_resp.model,
            image_mime_type: img_resp.mime_type,
            enhanced_prompt: Some(prompt_used),
            image_data_url: data_url,
            exif_stripped: true,
            cost_usd: total_cost,
            input_tokens: in_tok,
            cached_tokens: cached_tok,
            output_tokens: out_tok,
        }),
        ..Default::default()
    })
}
