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
- `mcp/client.rs` implements stdio discovery, execution and synthetic fixtures. `policy.rs` resolves scoped overrides before bare tool names and server permissions.
- `governance/` owns approval previews, pending decisions, execution, audit records and run limits. Keep the existing cost and tool-count checks. Legacy runs have no deadline. New callers can pass a duration and a cooperative stop signal through `chat_with_controls`.
- `scheduler/cron.rs` owns cron and quiet-hours policy. Implement `EventEmitter` in the host. Keep sensitive previews hidden according to notification preferences.
- `services/runtime.rs` exposes `NexusRuntime`. Registry, settings, tool, chat and overview services implement operations on the facade. Settings and MCP reads refresh snapshots while routing and scheduled registrations retain startup semantics. Release locks before awaiting I/O.
- `error.rs` formats `NexusError` with redaction. Preserve the string rejection contract at the desktop boundary.

Dependencies flow from services to the infrastructure and policy modules and then to domain types. Keep the historical Rust module re-exports in `lib.rs` for existing callers.

## 5. Desktop and Milestone 3 integration

In `apps/desktop/src-tauri/src/`, `lib.rs` wires plugins, startup and command registration. `state.rs` holds the shared runtime, `events.rs` forwards events and native notifications, `tray.rs` manages window and tray lifecycle, and `error.rs` maps IPC failures. Keep `commands/` split by domain and preserve command names, argument casing and serialized DTO fields.

Future CLI and Axum hosts should share the runtime and supply their own event adapters. Keep external process supervision, workspace isolation, task coordination and emergency-stop orchestration in core. A cooperative stop signal alone does not terminate subprocesses or revoke grants.
