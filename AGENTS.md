# AGENTS.md — AI Coding Agent Instructions for NEXUS

This file provides strict architectural rules, coding conventions, and workflow instructions for AI coding agents (Claude Code, Codex, Antigravity, etc.) working on the **NEXUS** repository.

Always read `docs/SRS.md` before implementing any new module.

---

## 1. Non-Negotiable Architecture Rules

1. **100% Rust Backend (No Node/Bun Sidecar):**
   - All core logic (Config, Personal Brain, Agent Registry, Multi-Provider Router, Budget Guard, SQLite DB, MCP Client/Server, Proactive Scheduler, External Agent Orchestrator) **MUST** live in `crates/nexus-core`.
   - `apps/desktop/src-tauri` is a thin Tauri 2 shell responsible only for OS integration (System Tray, Global Shortcuts, Autostart, Native Notifications, Window Management) and exposing `#[tauri::command]` / `tauri::ipc::Channel` endpoints that delegate to `nexus-core`.
   - **NEVER** put background workers, API keys, LLM calls, or database logic inside the React WebView.
2. **Data Sovereignty & Plaintext Config (OpenCode Style):**
   - **DO NOT** use OS Keychain (`keyring`) for API keys. Store keys in `auth.json` (with `0600` permissions on Unix) or resolve via `{env:VAR_NAME}` in `config.jsonc`.
   - Key resolution precedence: `Environment Variable` > `auth.json` > `config.jsonc`.
   - Every config struct in `nexus-core` must derive `schemars::JsonSchema` so `schema.json` stays in sync.
3. **Security & Secret Redaction:**
   - Never log raw API keys. All logs, error messages, and audit trails must pass through a redaction utility that masks patterns like `sk-*` and `AIza*` with `[REDACTED]`.
4. **Cross-Platform First:**
   - Every path, file permission, and subprocess call must compile and behave cleanly on **macOS**, **Ubuntu (Linux)**, and **Windows**. Use `#[cfg(unix)]` / `#[cfg(windows)]` guards where OS-specific behavior is required.

---

## 2. Tech Stack & Approved Crates

### Rust (`crates/nexus-core` & `apps/desktop/src-tauri`)
- **Async Runtime:** `tokio` (full features)
- **Serialization & Config:** `serde`, `serde_json`, `jsonc-parser`, `serde_yaml`, `schemars`, `directories`, `notify`
- **HTTP & LLM:** `reqwest` (json, stream) — keep provider clients clean and modular so OpenAI and Gemini endpoints (text, streaming, image generation) are easy to test and update.
- **Database:** `rusqlite` (bundled) + `sqlite-vec` (when vector search is added)
- **MCP (Milestone 2+):** `rmcp` (Official Rust MCP SDK)
- **Scheduler (Milestone 2+):** `tokio-cron-scheduler`
- **Error Handling:** `thiserror` in `nexus-core`, serializable error strings/enums at Tauri IPC boundaries.
- **Logging:** `tracing`

### Frontend (`apps/desktop/src`)
- **Framework:** React + TypeScript + Vite
- **Styling:** Tailwind CSS
- **IPC:** `@tauri-apps/api/core` (`invoke`, `Channel`) and `@tauri-apps/api/event`

---

## 3. Coding Conventions & Quality Gates

- **Keep `nexus-core` UI-agnostic:** `nexus-core` must never depend on `tauri`. It should be usable from a future `nexus-cli` binary.
- **Explicit Error Handling:** Use `.unwrap()` and `.expect()` only in tests.
- **Test Coverage:** Every new module in `nexus-core` must include unit tests (`#[cfg(test)]`) using temporary directories (`tempfile`) so tests never touch the developer's real `~/.config/nexus/`.
- **Verification Before Finishing a Task:**
  1. Run `cargo test --workspace`
  2. Run `cargo clippy --workspace --all-targets -- -D warnings`
  3. Run `pnpm --dir apps/desktop build` for desktop and IPC changes.

---

## 4. Rust backend boundaries (Milestones 1 and 2)

Read `docs/SRS.md` before implementing any new module. Keep provider requests, filesystem access, SQLite and background execution inside `crates/nexus-core/src/`.

- `domain/` owns agent, brain, chat, approval, usage, MCP and schedule types. Keep it free of filesystem, database, network, logging and UI dependencies.
- `config/schema.rs` defines the serialized contracts. Provider and MCP configurations remain maps. Auth entries retain their legacy forms. `loader.rs` handles paths, defaults, interpolation, permissions and file updates. Use `redact.rs` for display and logging. Regenerate the root schema with `cargo run -p nexus-core --example generate_schema`.
- `storage/sqlite.rs` opens connections and applies transactional migrations using SQLite user_version. Preserve existing rows and test upgrades from unversioned files. Keep queries in `usage_repo.rs`, `approval_repo.rs` and `activity_repo.rs`. The agent and brain stores own Markdown, YAML frontmatter, default seeding and path validation.
- `providers/` owns normalized requests, OpenAI and Gemini transports, model selection, budget downgrades and fallback. Preserve usage accounting and the ordering of cacheable prompt content.
- `mcp/client.rs` implements stdio discovery, execution and synthetic fixtures. Default Google Workspace servers (`gmail`, `google-sheets`, `google-drive`, `google-calendar`) start in `live_native` (`Not connected`), not `mock`. `mcp/google_auth.rs` implements PKCE (`S256`) loopback OAuth, optional build-time `NEXUS_GOOGLE_CLIENT_ID` / `NEXUS_GOOGLE_CLIENT_SECRET` (via `option_env!`, injected from GitHub Secrets in `release.yml`) + runtime env + `auth.json` resolution without pairing mismatched secrets, dynamic least-privilege scopes (requesting all enabled Google Workspace services on a fresh `mock` profile, narrowing when any server explicitly uses OAuth, gating `gmail.compose` on `create_draft != Deny`, and never requesting `gmail.send` or `mail.google.com`), and `0600` `auth.json` token storage. `mcp/google_live.rs` implements 100% Rust live REST connectors for `gmail`, `google-sheets`, `google-drive`, and `google-calendar` with single-flight `401` refresh, bounded `429`/`503` retries, and actionable `403` scope/API errors. `policy.rs` resolves scoped overrides before bare tool names and server permissions.
- `governance/` owns approval previews, pending decisions, execution, audit records and run limits. Keep the existing cost and tool-count checks. Legacy runs have no deadline. New callers can pass a duration and a cooperative stop signal through `chat_with_controls`.
- `scheduler/cron.rs` owns cron and quiet-hours policy. Implement `EventEmitter` in the host. Keep sensitive previews hidden according to notification preferences.
- `services/runtime.rs` exposes `NexusRuntime`. Registry, settings, tool, chat and overview services implement operations on the facade. Settings and MCP reads refresh snapshots while routing and scheduled registrations retain startup semantics. Release locks before awaiting I/O.
- `error.rs` formats `NexusError` with redaction. Preserve the string rejection contract at the desktop boundary.

Dependencies flow from services to the infrastructure and policy modules and then to domain types. Keep the historical Rust module re-exports in `lib.rs` for existing callers.

## 5. Desktop and Milestone 3 integration

In `apps/desktop/src-tauri/src/`, `lib.rs` wires plugins, startup and command registration. `state.rs` holds the shared runtime, `events.rs` forwards events and native notifications, `tray.rs` manages window and tray lifecycle, and `error.rs` maps IPC failures. Keep `commands/` split by domain and preserve command names, argument casing and serialized DTO fields.

Future CLI and Axum hosts should share the runtime and supply their own event adapters. Keep external process supervision, workspace isolation, task coordination and emergency-stop orchestration in core. A cooperative stop signal alone does not terminate subprocesses or revoke grants.

### Headless CLI (`apps/cli` — `nexus-cli`)
- `apps/cli` produces the `nexus` binary and depends **only** on `nexus-core`, `clap` (derive), `tokio`, and `serde_json` — never add `tauri` or UI dependencies.
- Reuse `NexusRuntime::initialize` with a no-op `EventEmitter`, share the exact same XDG config (`config.jsonc`, `auth.json`), SQLite DB, Personal Brain, MCP client, and Approval Gate as the desktop shell, and pass all stdout/stderr output through `nexus_core::redact::redact`.
- Keep `apps/cli/src/` modular (`cli.rs`, `commands.rs`, `output.rs`, `main.rs`), support `--json` across subcommands, and cover CLI behavior with integration tests in `apps/cli/tests/` using `tempfile` and `NEXUS_CONFIG_DIR`.

## 6. Desktop frontend boundaries

Read `docs/DESIGN.md` before changing desktop UI. Under `apps/desktop/src/`, keep the Dark Calm Obsidian tokens in `styles/tokens.css` and global styles in `styles/index.css`.

- `app/AppShell.tsx` owns navigation, cross-screen data, pending approvals and shell-level subscriptions. Register routes, settings sections, labels and breadcrumbs in `app/routes.tsx`. Compose screens in `app/MainRouter.tsx`. Keep `Sidebar` and `TopBar` independent of feature internals.
- `lib/tauri.ts` is the only module that imports Tauri invoke and event APIs. Define command arguments, results and event payloads there, using the domain interfaces in `types/`. Match Rust serialization exactly, including optional values, nulls, input envelopes and argument casing. Dispose subscriptions in the effect cleanup.
- `features/<feature>/api.ts` exposes the typed client operations used by that feature. Put screen state, effects and actions in `hooks/` and feature-specific presentation in `components/`. Keep view entry points responsible for composition. Use shell callbacks for cross-feature navigation and refreshes.
- Persist through the Rust backend. Keep drafts and browser-only synthetic previews in memory. Never use localStorage to simulate a persistent backend.
- `components/ui/` contains stateless primitives shared by screens. Reuse the existing badges, toggles, tabs, buttons, cards, modals, budget bars, inspectors and wizard layouts. Use `lib/format.ts` for display formatting. Split files before exceeding 250 lines. In Tailwind CSS v4, `Select.tsx` omits `w-full` and applies `shrink-0` whenever `className` specifies a `w-*` class so compact row selectors do not collapse sibling labels.
- For Milestone 3, extend `features/tasks/` and `features/projects/`, add the external wizard in `features/agents/wizards/`, and compose Privacy and Runtime under `features/settings/`. Keep execution, grants, isolation and emergency-stop enforcement in core.

Verify frontend changes with `pnpm --dir apps/desktop exec tsc --noEmit`, `pnpm --dir apps/desktop build` and `cargo check --workspace`. Check affected IPC flows and compare the rendered states when extracting shared controls.

## 7. v0.1.x Capabilities & Module Map

- **Container Sandbox (`crates/nexus-core/src/orchestrator/sandbox.rs`):** Hardened Docker/Podman runner (`--cap-drop=ALL`, `--network=none`, `--read-only`, `:ro`/`:rw` worktree mounts) integrated with `ContainerRegistry`, `emergency_stop_all`, and `services/doctor.rs`.
- **Remote Runtime (`crates/nexus-core/src/bridge/remote.rs`):** Authenticated HTTP/SSE client and `nexus serve` Axum worker enforcing `localOnlyRequests` and `nxr_*` token redaction.
- **Asset Variants & Privacy Gate (`services/image_sanitizer.rs`, `services/artifact_service.rs`, `storage/artifact_repo.rs`):** Pure-Rust PNG/JPEG/WebP validation, EXIF stripping, multi-variant generation, `artifacts` lineage table, and Cloud Image Transfer Approval Gate.
- **Scoped Approvals & Audit Log (`governance/scoped.rs`, `storage/scoped_approval_repo.rs`, `storage/audit_repo.rs`):** Bounded repeat-approval rules with hard guardrails (`deny`, `delete_file`, `send_email`, `delete_email`, `git push`, `localOnlyRequests`) and redacted paginated/exportable SQLite `audit_log`.
- **Sprint/Backlog Tasks (`storage/task_repo.rs`, `services/task_service.rs`):** `sprints` table, 5-column Kanban lifecycle (`todo` → `in_progress` → `blocked` on approval → `in_review` → `done`/`accepted`).
- **Backups, Safe Restore & Export (`storage/backup.rs`, `storage/cleanup.rs`):** Online SQLite WAL snapshots with `manifest.json` SHA-256 verification (excluding `auth.json`, `worktrees/`, `cache/`), Zip Slip–safe restore with pre-restore snapshot and Brain re-index, scheduled pruning via `scheduler/cron.rs`, portable export, and phrase-guarded Danger Zone wipe (`DELETE NEXUS DATA`).
- **Appearance & Preferences (`styles/tokens.css`, `lib/preferences.ts`, `features/settings/components/PreferencesView.tsx`):** `Dark` / `Light` / `System` themes, density, UI scale (`0.9` / `1.0` / `1.1`), `reduceMotion`, chat composer defaults, and rollback-safe Quick Bar shortcut rebinding.
- **v0.1.1 Stability Hardening:** Default fresh-profile monthly budgets (`OpenAI $40` / `Gemini $10`, preserving existing explicit or empty maps), `AutonomyLevel` (`Manual` / `Adaptive` / `Autonomous`) enforcement across tool/MCP/external-agent paths, Git filter isolation for managed worktrees, and mandatory 3-OS CI + Tauri updater signing + `release_manifest` 6-signature/11-platform verification in `.github/workflows/release.yml` (with Apple Developer ID signing/notarization optional).
- **v0.1.2 Google Workspace Live Integration:** Google Workspace plugins (`gmail`, `google-sheets`, `google-drive`, `google-calendar`) default to `live_native` (`Not connected`) with a direct `Connect` button on each plugin row (one-click browser OAuth when `NEXUS_GOOGLE_CLIENT_ID` / `NEXUS_GOOGLE_CLIENT_SECRET` is configured at build time, runtime env, or in `auth.json`, falling back to `GoogleOAuthModal.tsx` with in-memory `credentials.json` import otherwise). Complete live REST handlers across Gmail (`search_messages`, `read_message`, `create_draft`), Google Sheets (`read_sheet`, `append_rows`, `update_sheet`), Google Drive (`search_files`, `read_file_metadata`, `export_text`, `upload_file`, `update_file`, `share_file`), and Google Calendar (`list_events`, `get_event`, `find_free_slots`, `create_event`, `update_event`); live Calendar fetch in `overview_service.rs`; auto-promotion of legacy enabled `mock` Google servers matching granted scopes to `live_native` in `complete_google_oauth`; General Chat live-MCP attachment excluding `mock` and honoring `localOnlyRequests`; and `Select.tsx` Tailwind v4 width fix for `LocalTools` rows.
- **v0.1.3 Live Chat Streaming, Vision & Brain Search:** Live provider streaming across OpenAI, Gemini, Anthropic, and Ollama with real-time `ChatActivityTimeline`, per-request `stop_chat` and explicit `resume_chat_message` IPC preserving streamed partial continuations, and hardened streamed tool-call validation; multimodal chat vision with Cloud Image Transfer Approval Gate previews, activity streaming on approval resume, persisted user image attachments with lightbox preview, and `google-drive:list_folder`; persistent per-thread composer drafts, optimized streaming Markdown, and configurable `chat.maxOutputTokens` (default `8192`, `1..=16384`); and Personal Brain improvements including `gemini-embedding-001` default + Gemini tool schema compatibility, vector validation and index-pinned query embeddings, `embedding_policy` change detection with incremental vector backfill, spaceless Thai/CJK FTS and calibrated short-query cosine thresholds, honest vector/FTS5 diagnostics, and `availableNotes` hints on zero-match `brain_search`.
