# NEXUS (v0.3.0)

**NEXUS** is an open-source, local-first **Personal AI Operating System & Universal Agent Control Plane** built with **Tauri 2 (100% Rust Backend + Tokio + Local Axum Bridge + React/TypeScript UI)** for macOS, Ubuntu (Linux), and Windows.

Designed for local data sovereignty and governed autonomy, NEXUS stores your memory in Markdown, routes across multiple AI providers under hard monthly budget caps, orchestrates Native, Generative, and External Coding Agents (BYOA), and exposes a Global Quick Bar (`CommandOrControl+Shift+Space`).

---

## Core Pillars

1. **Personal Brain (`Library / Knowledge`):** Markdown-first long-term memory under `~/.config/nexus/brain/` (`Personal`, `Agents`, `Projects`), decoupled from LLM providers, with Temporary Chat isolation.
2. **Three Agent Archetypes (`Workspace / Agents`):**
   - **Native Agents:** Smart Routing models + governed MCP tools via `rmcp` (e.g., `My Subscription`).
   - **Generative Agents:** Locked style prompts, Art Bible references, and image generation (e.g., `Pixel Gen Style`).
   - **External Agents (BYOA):** Cross-platform adapters for **Codex CLI**, **Claude Code**, and **Antigravity** with read-only/worktree workspace isolation and environment secret stripping.
3. **Goal-Driven Autonomy (`Workspace / Tasks` & `Library / Projects`):** Registers local repositories, plans read-only sub-tasks, dispatches parallel `JoinSet` runs, streams redacted logs, deduplicates findings, and pauses external writes at the **Approval Gate**.
4. **Proactive AI & Global Quick Bar:** Always-on System Tray daemon with Cron schedules, Quiet Hours notifications, `CommandOrControl+Shift+Space` Global Quick Bar, and `Cmd/Ctrl + K` in-app Command Palette.
5. **Governed Autonomy & Emergency Stop (`Settings / Privacy & Runtime`):** `Manual` / `Adaptive` / `Autonomous` modes, `Allowed` / `Ask` / `Denied` action matrix, monthly USD budget caps (`$40` OpenAI / `$10` Gemini), a localhost-only (`127.0.0.1`) bearer-authenticated Axum bridge, and a global **Emergency Stop** button.
6. **Data Sovereignty (`Settings / Storage & Backup`):** Plaintext XDG config (`config.jsonc`, `auth.json` with `0600` Unix permissions), `schema.json` autocomplete, segmented disk usage diagnostics, and ZIP backups that **explicitly exclude `auth.json`**.

---

## Architecture Overview

```text
nexus/
├── Cargo.toml                  # Rust Workspace Root (v0.3.0)
├── schema.json                 # Auto-generated JSON Schema for config.jsonc
├── .github/workflows/          # Cross-platform CI & Draft Release workflows
├── docs/
│   ├── SRS.md                  # Software Requirements Specification
│   └── DESIGN.md               # Dark Calm Obsidian Design System
├── crates/
│   └── nexus-core/             # UI-agnostic Rust core (Config, Brain, Agents, Router, DB, MCP, Orchestrator, Bridge)
└── apps/
    └── desktop/                # Tauri 2 Desktop App (macOS / Ubuntu / Windows)
        ├── src/                # React + TypeScript + Tailwind UI (Main Window + Quick Bar)
        └── src-tauri/          # Tauri 2 Rust Shell (Tray, Autostart, Global Shortcuts, IPC -> nexus-core)
```

---

## Configuration (XDG Plaintext Standard)

- **macOS / Ubuntu:** `~/.config/nexus/`
- **Windows:** `%APPDATA%\nexus\`
- **Override:** Set `NEXUS_CONFIG_DIR` environment variable.

```text
~/.config/nexus/
├── config.jsonc                # Non-secret config (routing, budgets, governance, runtime, schedules)
├── auth.json                   # API keys (0600 permissions on Unix, excluded from backups & git)
├── brain/                      # Personal Brain Markdown files
├── agents/                     # File-based Agent Registry (*.md with YAML frontmatter)
├── artifacts/                  # Generated images, audit reports, bridge outputs
└── nexus.db                    # SQLite database (usage, approvals, audit logs, projects, tasks)
```

---

## Development & Verification

```bash
# Install frontend dependencies
pnpm --dir apps/desktop install

# Run desktop app in development mode
pnpm --dir apps/desktop tauri dev

# Full verification suite
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm --dir apps/desktop exec tsc --noEmit
pnpm --dir apps/desktop build
```

Licensed under the [MIT License](LICENSE).
