use std::sync::Arc;

use nexus_core::NexusRuntime;
use nexus_core::bridge::{
    RemoteServeOptions, RemoteTlsConfig, generate_remote_token, is_loopback_bind_host,
    notify_running_bridge_emergency_stop, read_remote_token_file, remote_token_fingerprint,
    start_remote_worker_server_with_options, write_remote_token_file,
};
use nexus_core::config::NexusPaths;
use nexus_core::domain::agent::VariantFidelity;
use nexus_core::domain::approval::ScopedApprovalConfigInput;
use nexus_core::domain::brain::BrainScope;
use nexus_core::domain::usage::BudgetLevel;
use nexus_core::mcp::StartGoogleOAuthInput;
use nexus_core::orchestrator::worktree::Strategy;
use nexus_core::providers::router::ChatMessage;
use nexus_core::services::doctor::{DiagnosticStatus, run_core_diagnostics};
use nexus_core::services::{ChatInput, GenerateVariantsInput, SearchBrainInput};
use serde_json::{Value, json};

use crate::cli::{
    AgentsCommand, ApprovalsCommand, AuditCommand, AuthCommand, BackupCommand, BrainCommand,
    BrainScopeArg, ChatArgs, Command, ExportArgs, FidelityArg, GenerateArgs, SandboxCommand,
    ScopesCommand, ServeArgs, TasksCommand, WorktreeStrategyArg,
};
use crate::output::{print_json, print_redacted};

pub async fn dispatch(
    runtime: &Arc<NexusRuntime>,
    command: Command,
    as_json: bool,
) -> Result<(), String> {
    match command {
        Command::Status => Box::pin(run_status(runtime, as_json)).await,
        Command::Budget => run_budget(runtime, as_json),
        Command::Chat(args) => Box::pin(run_chat(runtime, args, as_json)).await,
        Command::Brain(args) => match args.command {
            BrainCommand::Search {
                query,
                scope,
                top_k,
            } => Box::pin(run_brain_search(runtime, query, scope, top_k, as_json)).await,
            BrainCommand::Reindex => Box::pin(run_brain_reindex(runtime, as_json)).await,
        },
        Command::Agents(args) => match args.command {
            AgentsCommand::List => run_agents_list(runtime, as_json),
            AgentsCommand::Reindex { local_only } => {
                let report = Box::pin(runtime.reindex_agents(local_only))
                    .await
                    .map_err(|e| e.to_string())?;
                if as_json {
                    print_json(&json!(report))
                } else {
                    print_redacted(&format!(
                        "{} documents changed; {} vectors added",
                        report.documents_changed, report.vectors_added
                    ));
                    Ok(())
                }
            }
            AgentsCommand::Route { prompt, local_only } => {
                let decision = Box::pin(runtime.preview_agent_route(&prompt, local_only))
                    .await
                    .map_err(|e| e.to_string())?;
                if as_json {
                    print_json(&json!(decision))
                } else {
                    for candidate in &decision.candidates {
                        print_redacted(&format!(
                            "RAG {}: {:.2}",
                            candidate.agent_id, candidate.retrieval_score
                        ));
                    }
                    let mut scores = Vec::new();
                    if let Some(score) = decision.general_chat_score {
                        scores.push(format!("general_chat: {score:.2}"));
                    }
                    scores.extend(
                        decision
                            .scores
                            .iter()
                            .map(|entry| format!("{}: {:.2}", entry.agent_id, entry.score)),
                    );
                    let intent = json!(decision.user_intent);
                    if let Some(intent) = intent.as_str() {
                        scores.push(format!("intent: {intent}"));
                    }
                    let outcome = format!(
                        "→ {} · {}",
                        decision
                            .selected_agent_id
                            .as_deref()
                            .unwrap_or("general_chat"),
                        decision.reason
                    );
                    if scores.is_empty() {
                        print_redacted(&outcome);
                    } else {
                        print_redacted(&format!("{} {outcome}", scores.join(" | ")));
                    }
                    Ok(())
                }
            }
            AgentsCommand::Detect { verbose } => {
                Box::pin(run_agents_detect(runtime, verbose, as_json)).await
            }
        },
        Command::Approvals(args) => match args.command {
            ApprovalsCommand::List { status, origin } => {
                run_approvals_list(runtime, status, origin, as_json)
            }
            ApprovalsCommand::Show { id } => run_approvals_show(runtime, id, as_json),
            ApprovalsCommand::Approve {
                id,
                strategy,
                scoped,
                max_uses,
                expires_at,
            } => {
                let scope = scoped.then_some(ScopedApprovalConfigInput {
                    max_uses,
                    expires_at,
                    ..Default::default()
                });
                Box::pin(run_approvals_approve(runtime, id, strategy, scope, as_json)).await
            }
            ApprovalsCommand::Deny { id } => {
                Box::pin(run_approvals_deny(runtime, id, as_json)).await
            }
            ApprovalsCommand::Scopes(scopes) => match scopes.command {
                ScopesCommand::List { all } => run_scopes_list(runtime, all, as_json),
                ScopesCommand::Revoke { id } => run_scopes_revoke(runtime, id, as_json),
                ScopesCommand::RevokeAll => run_scopes_revoke_all(runtime, as_json),
            },
        },
        Command::Auth(args) => match args.command {
            AuthCommand::Google {
                client_id,
                client_secret,
                no_browser,
            } => {
                Box::pin(run_auth_google(
                    runtime,
                    client_id,
                    client_secret,
                    no_browser,
                    as_json,
                ))
                .await
            }
            AuthCommand::Status => run_auth_status(runtime, as_json),
            AuthCommand::Revoke => Box::pin(run_auth_revoke(runtime, as_json)).await,
        },
        Command::Stop => Box::pin(run_stop(runtime, as_json)).await,
        Command::Doctor => unreachable!("handled prior to runtime initialization"),
        Command::Serve(args) => Box::pin(run_serve(runtime, args, as_json)).await,
        Command::Sandbox(args) => match args.command {
            SandboxCommand::Check => Box::pin(run_sandbox_check(runtime, as_json)).await,
        },
        Command::Generate(args) => Box::pin(run_generate(runtime, args, as_json)).await,
        Command::Audit(args) => match args.command {
            AuditCommand::List {
                agent,
                outcome,
                limit,
            } => run_audit_list(runtime, agent, outcome, limit, as_json),
            AuditCommand::Export { format, out } => run_audit_export(runtime, format, out, as_json),
        },
        Command::Tasks(args) => match args.command {
            TasksCommand::List {
                project,
                sprint,
                status,
            } => run_tasks_list(runtime, project, sprint, status, as_json),
        },
        Command::Backup(args) => match args.command {
            BackupCommand::Create { out } => run_backup_create(runtime, out, as_json),
            BackupCommand::List => run_backup_list(runtime, as_json),
            BackupCommand::Restore { archive_path, yes } => {
                Box::pin(run_backup_restore(runtime, archive_path, yes, as_json)).await
            }
        },
        Command::Export(args) => run_export(runtime, args, as_json),
    }
}

pub async fn run_doctor(as_json: bool) -> Result<bool, String> {
    let paths = NexusPaths::resolve().map_err(|e| e.to_string())?;
    let report = run_core_diagnostics(&paths, None).await;
    let all_ok = report.failed == 0;

    if as_json {
        print_json(&json!(report))?;
        return Ok(all_ok);
    }

    print_redacted(&format!(
        "NEXUS v{} — System Doctor ({} passed, {} warned, {} failed)",
        nexus_core::VERSION,
        report.passed,
        report.warned,
        report.failed
    ));
    for check in &report.checks {
        let badge = match check.status {
            DiagnosticStatus::Pass => "PASS",
            DiagnosticStatus::Warn => "WARN",
            DiagnosticStatus::Fail => "FAIL",
        };
        print_redacted(&format!(
            "  [{badge}] {} ({}) — {}",
            check.label, check.id, check.detail
        ));
        if let Some(hint) = &check.remediation_hint {
            print_redacted(&format!("         hint: {hint}"));
        }
    }
    Ok(all_ok)
}

async fn run_status(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let providers = runtime.get_providers_status().map_err(|e| e.to_string())?;
    let rt_status = runtime.get_runtime_status().map_err(|e| e.to_string())?;
    let pending_approvals = runtime
        .get_pending_approval_count()
        .map_err(|e| e.to_string())?;
    let worktrees = runtime.list_worktrees().map_err(|e| e.to_string())?;
    let ollama = runtime.list_ollama_models().await.ok();

    if as_json {
        return print_json(&json!({
            "version": nexus_core::VERSION,
            "configDir": providers.config_dir,
            "configPath": providers.config_path,
            "authExists": providers.auth_exists,
            "authPermissionsOk": providers.auth_permissions_ok,
            "runtime": rt_status,
            "privacy": providers.privacy,
            "providers": providers.providers,
            "ollama": ollama,
            "pendingApprovals": pending_approvals,
            "activeWorktrees": worktrees,
        }));
    }

    print_redacted(&format!("NEXUS v{} — Status", nexus_core::VERSION));
    print_redacted(&format!("Config Path: {}", providers.config_path));
    print_redacted(&format!(
        "Runtime: {} (active tasks: {}, local-only: {})",
        if rt_status.running {
            "healthy"
        } else {
            "stopped"
        },
        rt_status.active_tasks,
        providers.privacy.is_local_only_enforced()
    ));
    print_redacted(&format!("Pending Approvals: {pending_approvals}"));
    print_redacted(&format!("Active Worktrees: {}", worktrees.len()));

    print_redacted("\nProviders:");
    for p in &providers.providers {
        if p.id == "ollama" {
            let detail = match &ollama {
                Some(o) if o.available => {
                    format!("online ({} models at {})", o.models.len(), o.base_url)
                }
                Some(o) => format!("offline ({})", o.message),
                None => p.status.clone(),
            };
            print_redacted(&format!("  - {} ({}): {}", p.label, p.id, detail));
        } else {
            let key_info = p
                .key_source
                .as_deref()
                .map(|s| format!("via {s}"))
                .unwrap_or_else(|| "no key".to_string());
            print_redacted(&format!(
                "  - {} ({}): {} [{}]",
                p.label, p.id, p.status, key_info
            ));
        }
    }

    if !worktrees.is_empty() {
        print_redacted("\nWorktrees:");
        for w in &worktrees {
            print_redacted(&format!(
                "  - {} [{}] branch={} (+{}/-{})",
                w.run_id, w.status, w.branch_name, w.insertions, w.deletions
            ));
        }
    }
    Ok(())
}

fn budget_level_label(level: BudgetLevel) -> &'static str {
    match level {
        BudgetLevel::Normal => "normal",
        BudgetLevel::Downgrade => "auto-downgrade (planning -> primary)",
        BudgetLevel::Pause => "paused (chat -> triage)",
        BudgetLevel::Exhausted => "exhausted",
    }
}

fn run_budget(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let items = runtime.get_budget_status().map_err(|e| e.to_string())?;
    if as_json {
        let enriched: Vec<Value> = items
            .iter()
            .map(|b| {
                let remaining = b.cap_usd.map(|cap| (cap - b.spent_usd).max(0.0));
                json!({
                    "provider": b.provider,
                    "month": b.month,
                    "spentUsd": b.spent_usd,
                    "capUsd": b.cap_usd,
                    "remainingUsd": remaining,
                    "percentage": b.percentage(),
                    "fraction": b.fraction,
                    "level": b.level,
                    "statusLabel": budget_level_label(b.level),
                })
            })
            .collect();
        return print_json(&json!({ "budgets": enriched }));
    }

    print_redacted("Monthly Provider Budgets:");
    for b in &items {
        let cap_str = b
            .cap_usd
            .map(|c| format!("${c:.2}"))
            .unwrap_or_else(|| "No limit".into());
        let rem_str = b
            .cap_usd
            .map(|c| format!("${:.2}", (c - b.spent_usd).max(0.0)))
            .unwrap_or_else(|| "n/a".into());
        print_redacted(&format!(
            "  - {} ({}): ${:.4} / {} ({:.1}%) · remaining {} · {}",
            b.provider,
            b.month,
            b.spent_usd,
            cap_str,
            b.percentage(),
            rem_str,
            budget_level_label(b.level)
        ));
    }
    Ok(())
}

async fn run_chat(runtime: &NexusRuntime, args: ChatArgs, as_json: bool) -> Result<(), String> {
    let manual = args.agent.as_deref().is_some_and(|id| id != "auto");
    let conv_id = if args.temp {
        "cli-temp".to_string()
    } else {
        "cli-default".to_string()
    };

    let res = runtime
        .chat(ChatInput {
            conversation_id: conv_id,
            messages: vec![ChatMessage::user(args.prompt)],
            tier: None,
            model: args.model,
            temporary: args.temp,
            local_only: args.local_only,
            auto_route: Some(!args.no_auto_route),
            agent_name: args.agent,
            project_id: args.project,
            ..Default::default()
        })
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        if manual && let Some(run) = &res.agent_run {
            let mut value = serde_json::to_value(run).map_err(|e| e.to_string())?;
            value["routingDecision"] = json!(res.routing_decision);
            return print_json(&value);
        }
        return print_json(&json!(res));
    }

    print_redacted(&res.content);
    if let Some(path) = res
        .agent_run
        .as_ref()
        .and_then(|run| run.artifact_path.as_deref())
        .or_else(|| {
            res.goal_result
                .as_ref()
                .and_then(|run| run.artifact_path.as_deref())
        })
    {
        print_redacted(&format!("[artifact] {path}"));
    }
    if let Some(run) = &res.variants_run {
        for variant in &run.variants {
            print_redacted(&format!("[artifact] {}", variant.file_path));
        }
    }
    let approvals = res
        .agent_run
        .iter()
        .flat_map(|run| &run.pending_approvals)
        .chain(
            res.variants_run
                .iter()
                .flat_map(|run| &run.pending_approvals),
        )
        .chain(
            res.goal_result
                .iter()
                .filter_map(|run| run.pending_approval.as_ref()),
        );
    for approval in approvals {
        print_redacted(&format!(
            "[approval #{}] {} → {}",
            approval.id, approval.action_label, approval.destination
        ));
    }
    if !res.model.is_empty() {
        print_redacted(&format!(
            "\n[{}] cost=${:.6} tokens=in:{} cached:{} out:{}",
            res.model, res.cost_usd, res.input_tokens, res.cached_tokens, res.output_tokens
        ));
    }
    Ok(())
}

async fn run_brain_search(
    runtime: &NexusRuntime,
    query: String,
    scope: Option<BrainScopeArg>,
    top_k: usize,
    as_json: bool,
) -> Result<(), String> {
    let scopes = scope.map(|s| {
        vec![match s {
            BrainScopeArg::Personal => BrainScope::Personal,
            BrainScopeArg::Agents => BrainScope::Agents,
            BrainScopeArg::Projects => BrainScope::Projects,
        }]
    });
    let hits = runtime
        .search_brain(SearchBrainInput {
            query: query.clone(),
            scopes,
            top_k: Some(top_k),
        })
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!({ "query": query, "hits": hits }));
    }

    if hits.is_empty() {
        print_redacted(&format!("No Personal Brain matches for \"{query}\"."));
        return Ok(());
    }

    for (idx, hit) in hits.iter().enumerate() {
        print_redacted(&format!(
            "{}. [{}] {} — {} (score={:.3}, mode={:?})",
            idx + 1,
            hit.scope.dir_name(),
            hit.file_path,
            hit.heading,
            hit.score,
            hit.match_mode
        ));
        print_redacted(&format!("   {}", hit.snippet.trim()));
    }
    Ok(())
}

async fn run_brain_reindex(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let report = runtime.reindex_brain().await.map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!(report));
    }

    print_redacted(&format!(
        "Brain reindex complete: scanned={} updated={} removed={} chunks={} (source={})",
        report.files_scanned,
        report.files_updated,
        report.files_removed,
        report.chunks_indexed,
        report.status.active_source
    ));
    Ok(())
}

fn run_agents_list(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let agents = runtime.list_agents().map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "agents": agents }));
    }

    if agents.is_empty() {
        print_redacted("No agents configured.");
        return Ok(());
    }

    for a in &agents {
        let model_or_adapter = a
            .adapter
            .map(|ad| format!("adapter={}", ad.as_str()))
            .or_else(|| a.model.as_deref().map(|m| format!("model={m}")))
            .unwrap_or_else(|| "default".into());
        print_redacted(&format!(
            "  - @{} [{} | {} | {}] — {}",
            a.name,
            a.archetype,
            if a.enabled { "enabled" } else { "disabled" },
            model_or_adapter,
            a.description
        ));
    }
    Ok(())
}

async fn run_agents_detect(
    runtime: &NexusRuntime,
    verbose: bool,
    as_json: bool,
) -> Result<(), String> {
    let results = runtime
        .run_adapter_preflight(None, None, false)
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!({ "adapters": results }));
    }

    print_redacted("External Coding Agent Pre-flight Diagnostics:");
    for r in &results {
        let path = r
            .binary_path
            .as_deref()
            .or(r.executable_path.as_deref())
            .unwrap_or("-");
        let ver = r.version.as_deref().unwrap_or("-");
        print_redacted(&format!(
            "  - {} ({}): status={:?} installed={} path={} version={} auth={} — {}",
            r.adapter.display_name(),
            r.adapter.as_str(),
            r.status,
            r.installed,
            path,
            ver,
            r.auth_status,
            r.message
        ));
        if verbose {
            let extra = if r.extra_args.is_empty() {
                "-".to_string()
            } else {
                r.extra_args.join(" ")
            };
            print_redacted(&format!(
                "      executable_ok={} latency={}ms grace={}s extra_args=[{}] auth_detail={}",
                r.executable_ok, r.latency_ms, r.graceful_shutdown_secs, extra, r.auth_detail
            ));
            if let Some(hint) = &r.remediation_hint {
                print_redacted(&format!("      hint: {hint}"));
            }
        }
    }
    Ok(())
}

fn run_approvals_list(
    runtime: &NexusRuntime,
    status: String,
    origin: String,
    as_json: bool,
) -> Result<(), String> {
    let origin_filter = nexus_core::domain::approval::ApprovalOrigin::parse_filter(&origin)?;
    let filter = match status.trim().to_ascii_lowercase().as_str() {
        "all" => None,
        "history" => Some("history".to_string()),
        _ => Some("pending".to_string()),
    };
    let items = runtime
        .list_approvals_filtered(filter, origin_filter)
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "approvals": items }));
    }

    if items.is_empty() {
        print_redacted(&format!(
            "No approvals matching status `{status}` and origin `{origin}`."
        ));
        return Ok(());
    }

    for a in &items {
        print_redacted(&format!(
            "  #{} [{} | {} | {}] {} -> {} (agent=@{}, run={})",
            a.id,
            a.status.as_str(),
            a.risk_level.as_str(),
            a.origin.as_str(),
            a.action_label,
            a.destination,
            a.agent_id,
            a.run_id
        ));
    }
    Ok(())
}

fn run_approvals_show(runtime: &NexusRuntime, id: i64, as_json: bool) -> Result<(), String> {
    let items = runtime.list_approvals(None).map_err(|e| e.to_string())?;
    let record = items
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| format!("approval #{id} not found"))?;
    let parsed_payload: Value =
        serde_json::from_str(&record.payload_json).unwrap_or_else(|_| json!({}));

    if as_json {
        return print_json(&json!({
            "approval": record,
            "payload": parsed_payload,
        }));
    }

    print_redacted(&format!(
        "Approval #{} [{} | {}]",
        record.id,
        record.status.as_str(),
        record.risk_level.as_str()
    ));
    print_redacted(&format!("  Action:      {}", record.action_label));
    print_redacted(&format!("  Destination: {}", record.destination));
    print_redacted(&format!(
        "  Agent / Run: @{} ({})",
        record.agent_id, record.run_id
    ));
    print_redacted(&format!(
        "  Tool:        {}:{}",
        record.server_id, record.tool_name
    ));

    if record.server_id == "worktree" && record.tool_name == "git_diff" {
        if let Some(files) = parsed_payload.get("files").and_then(Value::as_array) {
            print_redacted(&format!("\nChanged Files ({}):", files.len()));
            for f in files {
                let path = f.get("path").and_then(Value::as_str).unwrap_or("?");
                let status = f.get("status").and_then(Value::as_str).unwrap_or("?");
                let ins = f.get("insertions").and_then(Value::as_u64).unwrap_or(0);
                let del = f.get("deletions").and_then(Value::as_u64).unwrap_or(0);
                print_redacted(&format!("  - [{status}] {path} (+{ins}/-{del})"));
            }
        }
        if let Some(preview) = parsed_payload.get("preview").and_then(Value::as_str) {
            print_redacted("\nGit Diff Preview:");
            print_redacted(preview);
        }
    } else if let Some(rows) = parsed_payload.get("previewRows").and_then(Value::as_array) {
        print_redacted("\nDATA PREVIEW:");
        for row in rows {
            if let Some(cols) = row.as_array() {
                let cells: Vec<String> = cols
                    .iter()
                    .map(|c| {
                        c.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| c.to_string())
                    })
                    .collect();
                print_redacted(&format!("  {}", cells.join(" | ")));
            } else {
                print_redacted(&format!("  {row}"));
            }
        }
    } else {
        print_redacted(&format!("\nPayload:\n{}", record.payload_json));
    }
    Ok(())
}

async fn run_approvals_approve(
    runtime: &NexusRuntime,
    id: i64,
    strategy: Option<WorktreeStrategyArg>,
    scoped: Option<ScopedApprovalConfigInput>,
    as_json: bool,
) -> Result<(), String> {
    let decision = if scoped.is_some() {
        "approve_scoped"
    } else {
        "approve_once"
    };
    let mapped_strategy = strategy.map(|s| match s {
        WorktreeStrategyArg::KeepBranch => Strategy::KeepBranch,
        WorktreeStrategyArg::ApplyPatch => Strategy::ApplyPatch,
    });
    let res = runtime
        .resolve_approval_with_options(id, decision.to_string(), mapped_strategy, scoped)
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!(res));
    }

    print_redacted(&format!(
        "Approval #{}: {} (executed={})",
        res.approval.id, res.execution_outcome, res.executed
    ));
    Ok(())
}

async fn run_approvals_deny(runtime: &NexusRuntime, id: i64, as_json: bool) -> Result<(), String> {
    let res = runtime
        .resolve_approval_with_strategy(id, "deny".to_string(), None)
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!(res));
    }

    print_redacted(&format!(
        "Approval #{}: {}",
        res.approval.id, res.execution_outcome
    ));
    Ok(())
}

async fn run_stop(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let via_bridge = notify_running_bridge_emergency_stop(runtime.paths().root()).await;
    let report = match via_bridge {
        Some(r) => r,
        None => runtime.emergency_stop_all().map_err(|e| e.to_string())?,
    };

    if as_json {
        return print_json(&json!(report));
    }

    print_redacted(&report.message);
    Ok(())
}

async fn run_auth_google(
    runtime: &NexusRuntime,
    client_id: Option<String>,
    client_secret: Option<String>,
    no_browser: bool,
    as_json: bool,
) -> Result<(), String> {
    let flow = runtime
        .prepare_google_oauth(StartGoogleOAuthInput {
            client_id,
            client_secret,
        })
        .await
        .map_err(|e| e.to_string())?;
    let info = flow.start_response();

    if !as_json {
        print_redacted("Open this URL in your browser to authorize NEXUS with Google Workspace:");
        print_redacted(&format!("  {}", info.authorization_url));
        print_redacted(&format!(
            "Waiting up to 3 minutes for loopback callback on {} ...",
            info.redirect_uri
        ));
    }

    if !no_browser {
        open_url_best_effort(&info.authorization_url);
    }

    let status = runtime
        .complete_google_oauth(flow)
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!({
            "ok": true,
            "status": status,
        }));
    }

    let who = status
        .account_email
        .as_deref()
        .unwrap_or("connected account");
    print_redacted(&format!(
        "Google Workspace connected ({who}) with {} scope(s).",
        status.granted_scopes.len()
    ));
    Ok(())
}

fn run_auth_status(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let status = runtime
        .get_google_auth_status()
        .map_err(|e| e.to_string())?;
    let servers: Vec<_> = runtime
        .list_mcp_servers()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|s| {
            matches!(
                s.id.as_str(),
                "gmail" | "google-sheets" | "google-drive" | "google-calendar"
            )
        })
        .collect();

    if as_json {
        return print_json(&json!({
            "googleAuth": status,
            "googlePlugins": servers,
        }));
    }

    let state_label = if status.reauth_required {
        "re-authentication required"
    } else if status.connected {
        "connected"
    } else {
        "not connected"
    };
    print_redacted(&format!("Google Workspace OAuth: {state_label}"));
    if let Some(email) = status.account_email.as_deref() {
        print_redacted(&format!("  Account: {email}"));
    }
    if let Some(cid) = status.client_id.as_deref() {
        print_redacted(&format!("  Client ID: {cid}"));
    }
    if !status.granted_scopes.is_empty() {
        print_redacted(&format!("  Scopes: {}", status.granted_scopes.join(", ")));
    }
    print_redacted("\nGoogle Plugins:");
    for srv in servers {
        print_redacted(&format!(
            "  - {} ({}): mode={} status={}",
            srv.label,
            srv.id,
            srv.mode.as_str(),
            srv.status
        ));
    }
    Ok(())
}

async fn run_auth_revoke(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let status = runtime
        .disconnect_google_oauth()
        .await
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({
            "ok": true,
            "status": status,
        }));
    }
    print_redacted("Disconnected Google Workspace OAuth and cleared credentials from auth.json.");
    Ok(())
}

async fn run_serve(
    runtime: &Arc<NexusRuntime>,
    args: ServeArgs,
    as_json: bool,
) -> Result<(), String> {
    let tls = match (
        args.tls_cert
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        args.tls_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        (Some(cert), Some(key)) => Some(RemoteTlsConfig {
            cert_path: std::path::PathBuf::from(cert),
            key_path: std::path::PathBuf::from(key),
        }),
        (None, None) => None,
        _ => {
            return Err("Both --tls-cert and --tls-key must be provided together.".into());
        }
    };

    let options = RemoteServeOptions {
        tls: tls.clone(),
        bind_non_loopback: args.bind_non_loopback,
        allow_insecure_remote_behind_proxy: args.allow_insecure_remote_behind_proxy,
    };

    // Validate bind transport policy before generating or touching credential files.
    nexus_core::bridge::validate_remote_bind_policy(&args.host, &options)
        .map_err(|e| e.to_string())?;

    if !is_loopback_bind_host(&args.host) && tls.is_none() {
        eprintln!(
            "WARNING: Binding plaintext HTTP on non-loopback host `{}` because both --bind-non-loopback and --allow-insecure-remote-behind-proxy were set. Ensure TLS termination is enforced by a trusted reverse proxy.",
            args.host
        );
    }

    let (token, token_source, token_file_path) = if let Some(path) = args
        .token_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let p = std::path::PathBuf::from(path);
        let tok = read_remote_token_file(&p).map_err(|e| e.to_string())?;
        (tok, "token_file", Some(p.display().to_string()))
    } else if let Ok(env_tok) = std::env::var("NEXUS_REMOTE_TOKEN")
        && !env_tok.trim().is_empty()
    {
        let tok = nexus_core::bridge::remote::validate_remote_worker_token(&env_tok)
            .map_err(|e| e.to_string())?;
        (tok, "env", None)
    } else if let Some(flag_tok) = args
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        eprintln!(
            "WARNING: Passing --token via CLI arguments exposes secrets in process listings; prefer NEXUS_REMOTE_TOKEN or --token-file."
        );
        let tok = nexus_core::bridge::remote::validate_remote_worker_token(flag_tok)
            .map_err(|e| e.to_string())?;
        (tok, "flag", None)
    } else {
        let tok = generate_remote_token();
        let saved =
            write_remote_token_file(runtime.paths().root(), &tok).map_err(|e| e.to_string())?;
        (tok, "generated_file", Some(saved.display().to_string()))
    };

    let fingerprint = remote_token_fingerprint(&token);
    let handle = start_remote_worker_server_with_options(
        &args.host,
        args.port,
        token,
        Arc::clone(runtime),
        options,
    )
    .await
    .map_err(|e| e.to_string())?;

    let scheme = if handle.tls { "https" } else { "http" };
    if as_json {
        let mut payload = json!({
            "status": "listening",
            "service": "nexus-server",
            "scheme": scheme,
            "tls": handle.tls,
            "addr": handle.addr.to_string(),
            "maskedToken": handle.masked_token(),
            "tokenFingerprint": fingerprint,
            "tokenSource": token_source,
        });
        if let Some(ref file) = token_file_path
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("tokenFile".into(), Value::String(file.clone()));
        }
        print_json(&payload)?;
    } else {
        print_redacted(&format!(
            "NEXUS Server listening on {}://{} (token={} fingerprint={} source={})",
            scheme,
            handle.addr,
            handle.masked_token(),
            fingerprint,
            token_source
        ));
        if let Some(ref file) = token_file_path {
            print_redacted(&format!("Worker bearer token file (0600): {file}"));
        }
        print_redacted("Press Ctrl-C to stop the worker and terminate active containers.");
    }

    tokio::signal::ctrl_c()
        .await
        .map_err(|e| format!("failed waiting for Ctrl-C: {e}"))?;

    handle.shutdown();
    let _ = runtime.emergency_stop_all();
    if !as_json {
        print_redacted("NEXUS Server stopped cleanly.");
    }
    Ok(())
}

async fn run_sandbox_check(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let res = runtime
        .get_sandbox_status()
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!({
            "engine": res.status.engine,
            "available": res.status.available,
            "daemonResponsive": res.status.daemon_responsive,
            "version": res.status.version,
            "binaryPath": res.status.binary_path,
            "message": res.status.message,
            "remediationHint": res.status.remediation_hint,
            "config": res.config,
        }));
    }

    print_redacted(&format!(
        "Container Sandbox ({}): available={} daemonResponsive={} enabled={}",
        res.status.engine.as_str(),
        res.status.available,
        res.status.daemon_responsive,
        res.config.enabled
    ));
    if let Some(ver) = res.status.version.as_deref() {
        print_redacted(&format!("  Server Version: {ver}"));
    }
    if let Some(bin) = res.status.binary_path.as_deref() {
        print_redacted(&format!("  Binary Path: {bin}"));
    }
    print_redacted(&format!("  Detail: {}", res.status.message));
    if let Some(hint) = res.status.remediation_hint.as_deref() {
        print_redacted(&format!("  Hint: {hint}"));
    }
    Ok(())
}

async fn run_generate(
    runtime: &NexusRuntime,
    args: GenerateArgs,
    as_json: bool,
) -> Result<(), String> {
    let fidelity = args.fidelity.map(|f| match f {
        FidelityArg::Strict => VariantFidelity::Strict,
        FidelityArg::Balanced => VariantFidelity::Balanced,
        FidelityArg::Creative => VariantFidelity::Creative,
    });
    let out = runtime
        .generate_asset_variants(GenerateVariantsInput {
            agent_name: Some(args.agent),
            prompt: args.prompt,
            count: args.variants,
            fidelity,
            reference_paths: args.reference,
            ..Default::default()
        })
        .await
        .map_err(|e| e.to_string())?;

    if as_json {
        return print_json(&json!(out));
    }

    if !out.pending_approvals.is_empty() {
        let ap = &out.pending_approvals[0];
        print_redacted(&format!(
            "Paused at Cloud Image Transfer Approval Gate (Approval #{}): {}",
            ap.id, ap.action_label
        ));
        print_redacted(&format!(
            "Inspect with `nexus approvals show {}` or approve with `nexus approvals approve {}`.",
            ap.id, ap.id
        ));
        return Ok(());
    }

    print_redacted(&format!(
        "Generated {} variant(s) via {} (${:.4}):",
        out.variants.len(),
        out.model,
        out.cost_usd
    ));
    for v in &out.variants {
        print_redacted(&format!("  [{}] {}", v.variant_index + 1, v.file_path));
    }
    Ok(())
}

fn run_scopes_list(runtime: &NexusRuntime, all: bool, as_json: bool) -> Result<(), String> {
    let rules = runtime
        .list_scoped_approvals(all)
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "scopes": rules }));
    }
    if rules.is_empty() {
        print_redacted("No scoped approval rules found.");
        return Ok(());
    }
    for r in &rules {
        let uses = match r.max_uses {
            Some(m) => format!("{}/{}", r.uses_count, m),
            None => format!("{}/∞", r.uses_count),
        };
        let state = if r.active { "active" } else { "inactive" };
        print_redacted(&format!(
            "  {} [{}] agent=@{} tool={} dest={} uses={} expires={}",
            r.id,
            state,
            r.agent_id,
            r.tool_name,
            r.destination_pattern,
            uses,
            r.expires_at.as_deref().unwrap_or("until-revoked")
        ));
    }
    Ok(())
}

fn run_scopes_revoke(runtime: &NexusRuntime, id: String, as_json: bool) -> Result<(), String> {
    let rule = runtime
        .revoke_scoped_approval(id)
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "revoked": rule }));
    }
    print_redacted(&format!("Revoked scoped approval rule {}.", rule.id));
    Ok(())
}

fn run_scopes_revoke_all(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let count = runtime
        .revoke_all_scoped_approvals()
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "revokedCount": count }));
    }
    print_redacted(&format!("Revoked {count} active scoped approval rule(s)."));
    Ok(())
}

fn run_audit_list(
    runtime: &NexusRuntime,
    agent: Option<String>,
    outcome: Option<String>,
    limit: usize,
    as_json: bool,
) -> Result<(), String> {
    let page = runtime
        .query_audit_log(nexus_core::domain::approval::AuditLogQuery {
            actor: agent,
            outcome,
            limit: Some(limit),
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!(page));
    }
    if page.entries.is_empty() {
        print_redacted("No audit log entries matched.");
        return Ok(());
    }
    for e in &page.entries {
        print_redacted(&format!(
            "  #{} [{} | {}] {} {} -> {} ({})",
            e.id,
            e.risk_level,
            e.outcome,
            e.actor,
            e.action,
            e.destination.as_deref().unwrap_or("-"),
            e.timestamp
        ));
    }
    Ok(())
}

fn run_audit_export(
    runtime: &NexusRuntime,
    format: String,
    out: String,
    as_json: bool,
) -> Result<(), String> {
    let payload = runtime
        .export_audit_log(
            nexus_core::domain::approval::AuditLogQuery::default(),
            format.clone(),
        )
        .map_err(|e| e.to_string())?;
    std::fs::write(&out, &payload).map_err(|e| format!("failed writing {out}: {e}"))?;
    if as_json {
        return print_json(
            &json!({ "ok": true, "format": format, "out": out, "bytes": payload.len() }),
        );
    }
    print_redacted(&format!("Exported redacted audit log ({format}) to {out}"));
    Ok(())
}

fn run_tasks_list(
    runtime: &NexusRuntime,
    project: Option<String>,
    sprint: Option<String>,
    status: Option<String>,
    as_json: bool,
) -> Result<(), String> {
    let tasks = runtime
        .list_tasks_filtered(project, sprint, status)
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "tasks": tasks }));
    }
    if tasks.is_empty() {
        print_redacted("No tasks matched.");
        return Ok(());
    }
    for t in &tasks {
        print_redacted(&format!(
            "  {} [{} | {}] {} (sprint={}, due={})",
            t.id,
            t.status.as_str(),
            t.priority.as_str(),
            t.title,
            t.sprint_id.as_deref().unwrap_or("backlog"),
            t.due_date.as_deref().unwrap_or("-")
        ));
    }
    Ok(())
}

fn run_backup_create(
    runtime: &NexusRuntime,
    out: Option<String>,
    as_json: bool,
) -> Result<(), String> {
    let dest = out
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from);
    let res = runtime.create_backup_at(dest).map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!(res));
    }
    print_redacted(&format!(
        "Created verified backup {} ({} files, {} bytes; auth.json excluded).",
        res.archive_path, res.files_included, res.bytes
    ));
    Ok(())
}

fn run_backup_list(runtime: &NexusRuntime, as_json: bool) -> Result<(), String> {
    let backups = runtime.list_backups().map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!({ "backups": backups }));
    }
    if backups.is_empty() {
        print_redacted("No backups found.");
        return Ok(());
    }
    for b in &backups {
        print_redacted(&format!(
            "  {} [v{}] {} files, {} bytes ({})",
            b.filename,
            b.nexus_version.as_deref().unwrap_or("?"),
            b.files_included,
            b.bytes,
            b.created_at
        ));
    }
    Ok(())
}

async fn run_backup_restore(
    runtime: &NexusRuntime,
    archive_path: String,
    yes: bool,
    as_json: bool,
) -> Result<(), String> {
    if !yes {
        return Err(
            "refusing to restore without --yes (restore overwrites local config.jsonc, brain/, agents/, and nexus.db while preserving auth.json)".into(),
        );
    }
    let res = runtime
        .restore_backup(archive_path)
        .await
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!(res));
    }
    print_redacted(&format!(
        "Restored {} item(s) from {}. Safety snapshot saved to {}. auth.json preserved={}.",
        res.files_restored, res.archive_path, res.safety_snapshot_path, res.preserved_auth_json
    ));
    Ok(())
}

fn run_export(runtime: &NexusRuntime, args: ExportArgs, as_json: bool) -> Result<(), String> {
    let res = runtime
        .export_personal_data(Some(args.out))
        .map_err(|e| e.to_string())?;
    if as_json {
        return print_json(&json!(res));
    }
    print_redacted(&format!(
        "Exported {} portable item(s) ({} bytes) to {}. Zero credentials included.",
        res.files_included, res.bytes, res.archive_path
    ));
    Ok(())
}

fn open_url_best_effort(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
}
