# Software Requirements Specification (SRS) — NEXUS

**Version:** 0.1.0  
**Target Platforms:** macOS, Ubuntu (Linux), Windows  
**Architecture:** Tauri 2 (100% Rust Backend + React/TypeScript Frontend)  
**License Model:** Open-Source, Local-First, Data Sovereignty

---

## 1. Product Vision

**NEXUS** is an always-on, proactive Personal AI Operating System and Universal Agent Control Plane. Unlike standard chat wrappers, NEXUS runs locally in the system tray, maintains a provider-independent **Personal Brain**, enforces strict **Governed Autonomy** (permissions & budgets), and orchestrates both internal specialized agents and external coding agents (BYOA).

---

## 2. Core Functional Pillars

### 2.1 Personal Brain
- **Markdown-First Storage:** Long-term user profile, goals, preferences, and project contexts are stored as human-readable Markdown files in `~/.config/nexus/brain/` so users can inspect, edit, or version-control them with Git.
- **Cross-Model Continuity:** Memory is decoupled from LLM providers. Switching from OpenAI to Gemini (or delegating to an external coding agent) preserves full context.
- **Semantic Indexing (Phase 2):** Local SQLite + `sqlite-vec` index over Markdown files and past conversations to retrieve only relevant context and minimize token spend.

### 2.2 Universal Agent Orchestration (BYOA — Bring Your Own Agent)
- NEXUS acts as the **Control Plane** that dispatches tasks to external coding agents installed on the user's machine (**Claude Code**, **Codex**, **Antigravity**, etc.).
- **Outbound (CLI Adapter):** Spawns CLI-based agents via `tokio::process`, injects packaged context from the Personal Brain, streams live stdout/stderr to the UI, enforces timeouts, and provides a Kill Switch.
- **Inbound (MCP / Local Bridge):** Exposes a local MCP server (`rmcp`) so GUI/IDE agents (such as Antigravity) can pull assigned tasks and submit structured artifacts back to NEXUS.
- **Workspace Isolation:** Supports `read-only` (e.g., audits), `git-worktree` (parallel safe edits), and `direct` execution modes.

### 2.3 Proactive AI
- **Always-On Background Engine:** Runs continuously inside the Rust backend even when the main window is closed to the System Tray.
- **Triggers:** Supports time-based schedules (Cron jobs via `tokio-cron-scheduler`) and event-based triggers (file watchers, webhooks, email checks).
- **Proactive Notifications:** Sends native OS notifications (`tauri-plugin-notification`) for completed jobs, anomalies, or pending approvals.

### 2.4 Goal-Driven Autonomy
- Users submit high-level goals rather than micromanaging steps.
- NEXUS decomposes goals into sub-tasks, assigns them to internal agents or external BYOA agents, tracks progress in a **Mission Control** view, deduplicates/synthesizes outputs, and delivers the final artifact.

### 2.5 Governed Autonomy
- **3-Tier Tool Permissions:** Every MCP tool or external action is configured as `allow` (auto-run), `ask` (requires user approval), or `deny`.
- **Approval Inbox:** Actions marked `ask` pause execution and surface an interactive Approval Card (`Approve` / `Edit` / `Reject`) in the UI and via OS notification.
- **Budget Guard & Auto-Downgrade:** Tracks token usage and USD cost per provider in SQLite. Default MVP monthly caps: **OpenAI $40/mo**, **Gemini AI Studio $10/mo**.
  - At **75% monthly budget:** Automatically downgrade `planning` tier requests to `primary`.
  - At **90% monthly budget:** Pause non-critical background proactive jobs and downgrade chat to `triage` / `Flash-Lite`.
- **Audit Trail:** Records every goal, dispatched agent, tool call, approval decision, and token cost in SQLite.

### 2.6 Open-Source & Data Sovereignty
- **Plaintext XDG Config:**
  - `config.jsonc` (supports comments, `$schema` autocomplete, `{env:VAR_NAME}` interpolation, hot-reload via `notify`).
  - `auth.json` (separated for safety, `0600` Unix permissions).
- **File-Based Agent Registry:** Specialized agents are defined as `.md` files with YAML frontmatter in `~/.config/nexus/agents/`.
- **Secret Redaction:** All logs and UI error outputs must redact API key patterns (`sk-*`, `AIza*`).

---

## 3. Target User Stories

### User Story 1: My Subscription — Personal Finance (Milestone 2)
- **Prompt:** *"ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?"* ("How much do I spend on online subscriptions per month?")
- **Flow:**
  1. NEXUS routes the request to the `my-subscription` agent.
  2. Uses a low-cost `triage` model (`openai/gpt-6-luna` or `gemini/gemini-2.5-flash-lite`) via **Gmail MCP** to scan receipt emails.
  3. Cross-references and updates a tracking sheet via **Google Sheets MCP** (subject to `ask` permission before writing).
  4. Summarizes monthly recurring spend and optionally schedules a proactive monthly check + trial expiration alerts.

### User Story 2: Security Audit — Multi-Agent Coding (Milestone 3)
- **Prompt:** *"ช่วยทำ Security Audit ของ Proovexa แล้วส่งออกเป็น Google Sheets"* ("Run a Security Audit on Proovexa and export to Google Sheets.")
- **Flow:**
  1. NEXUS reads the Proovexa project context from the Personal Brain and generates a `read-only` audit plan.
  2. Pauses at an Approval Gate for the user to approve the plan.
  3. Dispatches parallel sub-tasks with a strict JSON/Markdown output contract to external agents:
     - **Claude Code:** Auth, permissions, business logic.
     - **Codex:** API endpoints, injection vectors, input validation.
     - **Antigravity:** Config, dependencies, frontend security.
  4. Streams live progress in Mission Control, collects artifacts, deduplicates findings, ranks severity (`Critical` / `High` / `Medium` / `Low`), and exports to **Google Sheets MCP** after final approval.

### User Story 3: Pixel Gen Style — Creative Agent (Milestone 1 — MVP Vertical Slice)
- **Prompt:** *"ช่วยสร้างตัวละครนักเวทสไตล์ Pixel Art สำหรับเกมให้หน่อย"* ("Create a Pixel Art mage character for my game.")
- **Flow:**
  1. NEXUS loads `~/.config/nexus/agents/pixel-gen-style.md` (containing model selection, system prompt, and style prompt) and pulls `brain/projects/game-art-bible.md` from the Personal Brain.
  2. Uses `prompt_enhancer_model` (`openai/gpt-6.1-terra`) to craft a consistent image generation prompt adhering to the game's Art Bible.
  3. Calls the configured image generation model (e.g., `openai/gpt-image-1` or Gemini Imagen).
  4. Saves the generated image to `~/.config/nexus/artifacts/`, displays it in the React UI, logs cost to SQLite, and offers to append the new character spec to `game-art-bible.md`.

---

## 4. Multi-Provider Routing & Budget Specification (MVP)

| Tier | Default Model | Purpose |
| :--- | :--- | :--- |
| `triage` | `openai/gpt-6-luna` | Background filtering, email classification, cheap checks |
| `primary` | `openai/gpt-6.1-terra` | Main chat, prompt enhancement, MCP tool calling |
| `planning` | `openai/gpt-6.2-sol` | Goal decomposition, complex synthesis |
| `multimodal` | `gemini/gemini-2.5-flash-lite` | Long documents, images, audio, bulk summarization |
| `imageGen` | `openai/gpt-image-1` | Creative image generation (Story 3) |
| `fallback` | `gemini/gemini-3.8-flash` | Automatic failover on OpenAI 429 / 5xx |

- **Prompt Caching:** Static system prompts, tool schemas, and Personal Brain summaries must be placed at the top of message payloads to maximize cache hit rates.

---

## 5. Desktop UI & UX Requirements

1. **System Tray:** Always-on indicator with status states (Idle, Running Background Job, Awaiting Approval) and quick actions (Open Main Window, Open Quick Bar, Quit).
2. **Quick Bar Window:** Frameless, always-on-top Spotlight-style launcher triggered via global shortcut (`Cmd/Ctrl + Shift + Space`) for fast commands.
3. **Main Window:**
   - **Chat & Agent Selector:** Switch between general NEXUS chat or specific agents (`@pixel-gen-style`, etc.) with per-message model & cost badges.
   - **Budget HUD:** Real-time monthly spend progress bars for OpenAI ($40) and Gemini ($10).
   - **Brain & Agents Viewer:** Inspect/edit Markdown memory and agent files.
   - **Approval Inbox & Mission Control (Milestones 2–3):** Approve pending actions and monitor live external agent logs.

---

## 6. Phased Delivery Plan

- **Milestone 1 (v0.1 — Core + Story 3):** Cargo workspace, XDG config (`config.jsonc`, `auth.json`, `schema.json`), SQLite usage & budget guard, Markdown Personal Brain, File-based Agent Registry, OpenAI/Gemini Router + Image Gen, Tauri 2 Tray/Quick Bar + React Chat UI.
- **Milestone 2 (v0.2 — Story 1):** `rmcp` MCP Client, Gmail & Google Sheets integration, Permission Gates (`allow`/`ask`/`deny`), Approval Inbox, Cron Scheduler, Native Notifications.
- **Milestone 3 (v0.3 — Story 2):** External Agent Registry & CLI/MCP Adapters (Claude Code, Codex, Antigravity), Goal Planner & Synthesizer, Git Worktree/Read-only isolation, Mission Control live console.