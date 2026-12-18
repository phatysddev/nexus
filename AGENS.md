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
- **Explicit Error Handling:** Avoid `.unwrap()` or `.expect()` in production paths (allowed only in unit tests or compile-time static regexes).
- **Test Coverage:** Every new module in `nexus-core` (`config.rs`, `brain.rs`, `agents.rs`, `router.rs`, `db.rs`) must include unit tests (`#[cfg(test)]`) using temporary directories (`tempfile`) so tests never touch the developer's real `~/.config/nexus/`.
- **Verification Before Finishing a Task:**
  1. Run `cargo test --workspace`
  2. Run `cargo clippy --workspace --all-targets -- -D warnings`
  3. Run `pnpm --dir apps/desktop build` (or `tsc --noEmit`) when frontend files are touched.

---

## 4. Current Implementation Priority (Milestone 1 — v0.1)

Implement Milestone 1 strictly in this order before moving to Milestones 2 or 3:

1. **Workspace Bootstrap:** Create root `Cargo.toml`, `crates/nexus-core`, and `apps/desktop` (Tauri 2 + React + TS + Tailwind).
2. **Config Engine (`nexus-core/src/config.rs`):** XDG directory resolution, `config.jsonc` parsing, `auth.json` creation with `0600` permissions, `{env:...}` interpolation, and `schema.json` generator.
3. **Database & Budget Guard (`nexus-core/src/db.rs`):** SQLite schema for `api_usage` and `messages`, token cost calculation, monthly budget percentage check ($40 OpenAI / $10 Gemini), and auto-downgrade logic at 75%.
4. **Personal Brain (`nexus-core/src/brain.rs`):** Read/write Markdown files under `~/.config/nexus/brain/` (e.g., `profile.md`, `projects/game-art-bible.md`).
5. **File-Based Agent Registry (`nexus-core/src/agents.rs`):** Parse `~/.config/nexus/agents/*.md` (YAML frontmatter + Markdown system prompt) and seed the default `pixel-gen-style.md` agent.
6. **Multi-Provider Router (`nexus-core/src/router.rs`):** Support OpenAI & Gemini chat/completion + Image Generation (for Story 3), automatic fallback on 429/5xx, and usage logging to SQLite.
7. **Tauri 2 Shell & React UI (`apps/desktop`):** System Tray, Global Quick Bar window, Main Window with Chat UI, Budget Gauge HUD, and Pixel Gen Style image preview + artifact saving.