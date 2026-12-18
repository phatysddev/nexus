# NEXUS

**NEXUS** is an open-source, local-first **Personal AI Operating System & Universal Agent Control Plane** built with **Tauri 2 (100% Rust Backend + React/TypeScript UI)** for macOS, Ubuntu, and Windows.

Designed with the proactive, always-on experience of ChatGPT Dot and the transparent, hackable developer experience of OpenCode, NEXUS lets you own your memory, route across multiple AI providers under strict budget caps, and orchestrate external coding agents from a single desktop control plane.

---

## Core Pillars

1. **Personal Brain:** A local, Markdown-first long-term memory (`~/.config/nexus/brain/`) indexed with SQLite + `sqlite-vec`. Switch AI models or providers without losing your goals, preferences, or project context.
2. **Universal Agent Orchestration (BYOA):** Bring Your Own Agent. Connect and orchestrate external coding agents (**Claude Code**, **Codex**, **Antigravity**, etc.) via CLI adapters and local MCP bridges.
3. **Proactive AI:** Always-on background workers running in the system tray with Cron jobs, event triggers, and native OS notifications.
4. **Goal-Driven Autonomy:** Give high-level goals instead of step-by-step prompts. NEXUS plans, delegates to specialized or external agents, verifies outputs, and synthesizes results.
5. **Governed Autonomy:** Fine-grained tool permissions (`allow` / `ask` / `deny`), approval inbox cards, hard monthly budget caps with auto-downgrade, workspace isolation, and full audit trails.
6. **Open-Source & Data Sovereignty:** Plaintext XDG configs (`config.jsonc`, `auth.json`), file-based agent definitions, zero vendor lock-in, and local-first storage.

---

## Architecture Overview

```text
nexus/
├── Cargo.toml                  # Rust Workspace Root
├── schema.json                 # Auto-generated JSON Schema for config.jsonc
├── docs/
│   └── SRS.md                  # Software Requirements Specification
├── crates/
│   └── nexus-core/             # Pure Rust core library (Config, Brain, Agents, Router, DB, MCP, Orchestrator)
└── apps/
    └── desktop/                # Tauri 2 Desktop App (macOS / Ubuntu / Windows)
        ├── src/                # React + TypeScript + Tailwind UI (Main Window + Quick Bar)
        └── src-tauri/          # Tauri 2 Rust Shell (Tray, Global Shortcuts, IPC -> nexus-core)
```

---

## Configuration (XDG Plaintext Standard)

NEXUS stores all user data and configuration in plain text:
- **macOS / Ubuntu:** `~/.config/nexus/`
- **Windows:** `%APPDATA%\nexus\`
- **Override:** Set `NEXUS_CONFIG_DIR` environment variable.

```text
~/.config/nexus/
├── config.jsonc                # Non-secret config (routing, budgets, proactive jobs, MCP servers)
├── auth.json                   # API keys (0600 permissions on Unix, gitignored)
├── brain/                      # Personal Brain (Markdown files)
├── agents/                     # File-based Agent Registry (*.md with YAML frontmatter)
├── artifacts/                  # Generated images, audit reports, exported files
└── nexus.db                    # SQLite database (usage tracking, audit logs, vector index)
```

---

## Roadmap & Target User Stories

- **Milestone 1 (v0.1 — Core + Story 3: Pixel Gen Style):** Cargo workspace, XDG config loader + `schema.json`, Multi-Provider Router (OpenAI $40 + Gemini $10) with budget tracking, Personal Brain (Markdown), File-based Agent Registry, and Creative Agent image generation.
- **Milestone 2 (v0.2 — Story 1: My Subscription):** `rmcp` MCP Client integration (Gmail + Google Sheets), Proactive Cron Scheduler, and Native OS Notifications.
- **Milestone 3 (v0.3 — Story 2: Security Audit):** Universal External Agent Orchestration (Claude Code, Codex, Antigravity), Approval Inbox, Git Worktree / Read-only isolation, and Mission Control UI.

---

## Development Prerequisites

- **Rust:** Stable toolchain (`rustup`, Cargo)
- **Node.js / pnpm:** For the React + Vite frontend in `apps/desktop`
- **Tauri 2 OS Dependencies:** See [Tauri 2 Prerequisites](https://v2.tauri.app/start/prerequisites/) for macOS, Ubuntu (WebKitGTK + `libayatana-appindicator3`), and Windows (WebView2).

```bash
# Run desktop app in development mode
cd apps/desktop
pnpm install
pnpm tauri dev
```