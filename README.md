# NEXUS (v0.4.0)

**NEXUS** is an open-source, local-first **Personal AI Operating System & Universal Agent Control Plane** built with **Tauri 2 (100% Rust Backend + Tokio + Local Axum Bridge + React/TypeScript UI)** and a headless terminal client (`nexus-cli`) for macOS, Ubuntu (Linux), and Windows.

Designed for local data sovereignty and governed autonomy, NEXUS stores your memory in Markdown, routes across multiple AI providers under hard monthly budget caps, orchestrates Native, Generative, and External Coding Agents (BYOA), and exposes a Global Quick Bar (`CommandOrControl+Shift+Space`).

---

## Core Pillars

1. **Personal Brain (`Library / Knowledge`):** Markdown-first long-term memory under `~/.config/nexus/brain/` (`Personal`, `Agents`, `Projects`), indexed with `sqlite-vec` + `FTS5` hybrid semantic & keyword search, decoupled from LLM providers, with Temporary Chat isolation.
2. **Three Agent Archetypes (`Workspace / Agents`):**
   - **Native Agents:** Smart Routing models + governed MCP tools (`gmail`, `google-sheets`, `google-drive`, `google-calendar`) via stdio JSON-RPC / synthetic fixtures.
   - **Generative Agents:** Locked style prompts, Art Bible references, and image generation (e.g., `Pixel Gen Style`).
   - **External Agents (BYOA):** Cross-platform adapters for **Codex CLI**, **Claude Code**, and **Antigravity** with read-only/`git worktree` diff approvals and environment secret stripping.
3. **Goal-Driven Autonomy (`Workspace / Tasks` & `Library / Projects`):** Registers local repositories, plans read-only sub-tasks, dispatches parallel `JoinSet` runs, streams redacted logs, deduplicates findings, and pauses external writes or `git worktree` patches at the **Approval Gate**.
4. **Proactive AI, Calendar Sync & Global Quick Bar:** Always-on System Tray daemon with Cron schedules, Google Calendar `Up next` sync, Quiet Hours (`23:00–07:00`) notifications, `CommandOrControl+Shift+Space` Global Quick Bar, and `Cmd/Ctrl + K` in-app Command Palette.
5. **Local-Only Privacy & Governed Autonomy (`Settings / Privacy & Runtime`):** Dedicated **Ollama** local-only inference mode (blocks outbound cloud calls), `Manual` / `Adaptive` / `Autonomous` modes, `Allowed` / `Ask` / `Denied` action matrix, monthly USD budget caps (`$40` OpenAI / `$10` Gemini), a localhost-only (`127.0.0.1`) bearer-authenticated Axum bridge, and a global **Emergency Stop** button.
6. **Headless Terminal Client (`apps/cli` — `nexus`):** Scriptable `--json` CLI sharing `NexusRuntime`, `config.jsonc`, `auth.json`, SQLite, Personal Brain, and the Approval Gate with zero `tauri` dependency.
7. **Data Sovereignty (`Settings / Storage & Backup`):** Plaintext XDG config (`config.jsonc`, `auth.json` with `0600` Unix permissions), `schema.json` autocomplete, segmented disk usage diagnostics, and ZIP backups that **explicitly exclude `auth.json`**.

---

## Architecture Overview

```text
nexus/
├── Cargo.toml                  # Rust Workspace Root (v0.4.0)
├── schema.json                 # Auto-generated JSON Schema for config.jsonc
├── .github/workflows/          # Cross-platform CI & Draft Release workflows
├── docs/
│   ├── SRS.md                  # Software Requirements Specification
│   └── DESIGN.md               # Dark Calm Obsidian Design System
├── crates/
│   └── nexus-core/             # UI-agnostic Rust core (Config, Brain, Agents, Router, DB, MCP, Orchestrator, Bridge)
└── apps/
    ├── cli/                    # Headless `nexus` CLI binary (`nexus-cli`, zero Tauri dependency)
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

## Headless CLI (`nexus-cli`) Quickstart

```bash
# Build or install the `nexus` binary
cargo build --release -p nexus-cli

# Inspect runtime health, Ollama & cloud providers, pending approvals, and worktrees
nexus status --json

# Check monthly OpenAI ($40) / Gemini ($10) budget & auto-downgrade status
nexus budget

# Chat or run a governed agent turn (local-only Ollama or temporary isolation)
nexus chat "Summarize this week's priorities" --local-only --temp
nexus chat "Audit my monthly subscriptions" --agent my-subscription

# Search or rebuild the sqlite-vec + FTS5 Personal Brain index
nexus brain reindex
nexus brain search "architecture decisions" --scope personal --top-k 5

# List configured agents or detect installed external CLIs (codex, claude, antigravity)
nexus agents list
nexus agents detect

# Review Data Previews / Git Diffs and resolve approvals headlessly
nexus approvals list
nexus approvals show 1
nexus approvals approve 1 --strategy apply_patch
nexus approvals deny 1

# Trigger Global Emergency Stop (notifies active local bridge if running)
nexus stop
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
