Software Requirements Specification (SRS) — NEXUS

Version: 0.1.0

Target Platforms: macOS, Ubuntu (Linux), Windows

Architecture: Tauri 2 (100% Rust Backend + Tokio + Axum Local Bridge + React/TypeScript Frontend)

Design Reference: docs/DESIGN.md

License Model: Open-Source, Local-First, Data Sovereignty

1. Product Vision

NEXUS is an always-on, proactive Personal AI Operating System & Universal Agent Control Plane. Unlike standard chat wrappers, NEXUS runs locally in the system tray, maintains a provider-independent Personal Brain, enforces strict Governed Autonomy (permissions, approvals & budgets), and orchestrates three distinct agent archetypes: Native Agents, External Agents (BYOA), and Generative Agents.

2. Core Functional Pillars

2.1 Personal Brain (Library / Knowledge)

Markdown-First Storage: Long-term user profile, preferences, agent memories, and project contexts are stored as human-readable Markdown files under ~/.config/nexus/brain/ (scoped by Personal, Agents, and Projects).

Cross-Model Continuity: Memory is decoupled from LLM providers. Switching from OpenAI to Gemini (or delegating to an external coding agent) preserves authorized context.

Temporary Chat: Users can toggle Temporary Chat in the Chat top bar to run sessions that never write to long-term memory.

Semantic Indexing (Phase 2): Local SQLite + sqlite-vec index over Markdown files to retrieve only relevant context and minimize token spend.

2.2 Three Agent Archetypes & Universal Agent Orchestration (Workspace / Agents)

NEXUS manages all agents through a unified file-based registry (~/.config/nexus/agents/*.md) and a 4-step Creation Wizard (1. Identity → 2. Configuration → 3. Tools & Trust → 4. Test & Activate):

Native Agents: Specialized assistants powered by LLM APIs + MCP tools (e.g., My Subscription).

External Agents (BYOA — Bring Your Own Agent): Orchestrates external coding agents installed on the host machine (Codex, Claude Code, Antigravity, etc.):

Outbound (CLI Adapter): Auto-detects local executables, spawns them via tokio::process, injects Personal Brain context, streams stdout/stderr, enforces timeouts, and provides a Stop run Kill Switch.

Inbound (Local Axum / MCP Bridge): Exposes a local MCP server (rmcp) / Axum endpoint so IDE/GUI agents (such as Antigravity) can pull tasks and return structured artifacts.

Workspace Isolation: Enforces read-only (e.g., security audits), git-worktree (parallel safe edits), or scoped workspace access.

Generative Agents: Dedicated creative assistants with locked System Prompts, Style Prompts, Output Preferences, and Style Reference images (e.g., Pixel Gen Style).

2.3 Proactive AI (Workspace / Overview & Settings / Notifications)

Always-On Background Engine: Runs continuously inside the Rust backend (Continue when window is closed) even when closed to the System Tray.

Triggers: Supports Cron schedules (tokio-cron-scheduler) and event-based triggers (file watchers, webhooks, receipt checks).

Proactive Notifications: Native OS notifications (tauri-plugin-notification) with granular toggles (agent completed/failed, approval required, runtime disconnected) and Quiet Hours (23:00–07:00) with urgent security override.

2.4 Goal-Driven Autonomy (Workspace / Tasks & Library / Projects)

Users submit high-level goals or manage them on a Kanban board (To Do, In Progress, Blocked, In Review, Done).

NEXUS decomposes goals into sub-tasks, assigns them to Native, External, or Generative agents, tracks execution runs (Run #0421), synthesizes outputs, and delivers artifacts.

2.5 Governed Autonomy (Workspace / Approvals & Settings / Privacy & Permissions)

Autonomy Levels: Global or per-agent policy: Manual, Adaptive (default), or Autonomous.

3-Tier Action Permissions: Every tool or external action is governed as Allowed, Ask, or Denied.

Approval Inbox: Actions marked Ask (e.g., external writes to Google Sheets, modifying source files) pause execution and appear in Approvals and Overview's Needs you card with a Data Preview table and Approve once / Configure scoped approval / Deny actions.

Budget Guard & Execution Limits: Tracks token usage and USD cost per provider in SQLite alongside per-run limits (max cost, max duration, max tool calls). Default MVP monthly caps: OpenAI $40/mo, Gemini AI Studio $10/mo.

At 75% monthly budget: Auto-downgrade planning tier requests to primary.

At 90% monthly budget: Pause non-critical background jobs and downgrade chat to triage / Flash-Lite.

Emergency Stop & Audit Trail: Global Emergency Stop button kills all active runs and revokes pending execution grants; all actions are logged in SQLite.

2.6 Open-Source & Data Sovereignty (Settings / Storage & Backup)

Plaintext XDG Config (OpenCode Standard):

Base directory: ~/.config/nexus/ (macOS/Ubuntu), %APPDATA%\nexus\ (Windows), or NEXUS_CONFIG_DIR override. (Overrides the macOS Keychain / Application Support placeholder paths shown in early UI mockups.)

config.jsonc (supports comments, $schema autocomplete, {env:VAR_NAME} interpolation, hot-reload via notify).

auth.json (separated for safety, 0600 Unix permissions, gitignored).

Secret Redaction: All logs, approval previews, and UI error outputs must redact API key patterns (sk-*, AIza*) and exclude raw credentials.

3. Target User Stories

User Story 1: My Subscription — Native Agent (Milestone 2)

Prompt: "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?" ("How much do I spend on online subscriptions per month?")

Flow:

NEXUS routes the request to the My Subscription Native Agent.

Uses a low-cost triage model (openai/gpt-6-luna or gemini/gemini-2.5-flash-lite) via Gmail MCP (Allowed read-only) to scan receipt emails.

Summarizes monthly recurring spend in THB with a structured table, source citation chips (Gmail receipts · 5 sources), and collapsible execution summary.

Optionally updates Google Sheets (gated by Ask approval) and schedules proactive monthly/trial alerts.

User Story 2: Security Audit — External Multi-Agent Coding (Milestone 3)

Prompt: "ช่วยทำ Security Audit ของ Acme App แล้วส่งออกเป็น Google Sheets" ("Run a Security Audit on Acme App and export to Google Sheets.")

Flow:

NEXUS reads the Acme App project context from Library / Projects and Personal Brain, then creates a read-only audit plan.

Dispatches parallel sub-tasks to connected External Agents (Codex, Claude Code, Antigravity) with a strict structured output contract.

Tracks progress in Tasks (In Progress · Running) and Agents inspector timeline.

Deduplicates findings, ranks severity, and pauses at Approvals with a Data Preview table before writing to Google Sheets MCP.

User Story 3: Pixel Gen Style — Generative Agent (Milestone 1 — MVP Vertical Slice)

Prompt: "ช่วยสร้างตัวละครนักเวทสไตล์ Pixel Art สำหรับเกมให้หน่อย" ("Create a Pixel Art mage character for my game.")

Flow:

NEXUS loads ~/.config/nexus/agents/pixel-gen-style.md (Image Model, System Prompt, Style Prompt, Output Preferences, Style References) and pulls brain/projects/game-art-bible.md.

Uses primary model (openai/gpt-6.1-terra) to synthesize a consistent image prompt.

Calls the configured image generation model (openai/gpt-image-1 or Gemini Imagen).

Saves the PNG artifact to ~/.config/nexus/artifacts/Pixel-Gen/, displays it in Chat (or Wizard Step 4 Test Preview), logs cost to SQLite, and updates the Budget HUD.

4. Multi-Provider Routing & Budget Specification (MVP)

Tier

Default Model

Purpose

triage

openai/gpt-6-luna

Background filtering, receipt classification, cheap checks

primary

openai/gpt-6.1-terra

Main chat, prompt enhancement, MCP tool calling

planning

openai/gpt-6.2-sol

Goal decomposition, complex synthesis

multimodal

gemini/gemini-2.5-flash-lite

Long documents, images, audio, bulk summarization

imageGen

openai/gpt-image-1

Creative image generation (Story 3)

fallback

gemini/gemini-3.8-flash

Automatic failover on OpenAI 429 / 5xx

Prompt Caching: Static system prompts, tool schemas, and Personal Brain summaries must be placed at the top of message payloads to maximize cache hit rates.

5. v0.1.0 Baseline Capabilities

NEXUS v0.1.0 delivers the complete desktop + headless CLI baseline across all three agent archetypes and control-plane subsystems:

Core & Generative Agents (Story 3 — Pixel Gen Style):

Cargo workspace (nexus-core + apps/desktop + apps/cli), XDG plaintext config (config.jsonc, auth.json, schema.json), SQLite usage & $40/$10 budget guard.

Markdown Personal Brain (Knowledge view) with sqlite-vec + FTS5 hybrid search, File-based Agent Registry (Agents list + 4-step Create Generative Agent wizard with Asset Variants, EXIF stripping, and Cloud Image Transfer Privacy Gate).

OpenAI & Gemini Router + Image Generation, Dark Calm Obsidian / Light / System themes, Chat view, and Core Settings (Profile, Preferences, Models & Providers, Storage & Backup, About NEXUS).

Native Agents, MCP & Proactive Scheduler (Story 1 — My Subscription):

rmcp MCP Client (Plugins & Connections for Gmail, Google Sheets, Google Drive & Google Calendar), 4-step Create Native Agent wizard with synthetic test runner.

Overview dashboard, Approvals inbox with Data Preview & Scoped Approvals engine, filterable redacted Audit Log, Cron Scheduler, and Notifications (with Quiet Hours).

External Agents, Tasks & Projects (Story 2 — Security Audit):

External Agent Adapters (Codex, Claude Code, Antigravity) via tokio::process, Docker/Podman Container Sandbox, Local Axum/MCP Bridge & Remote Runtime (`nexus serve`), and 4-step Create External Agent wizard with isolation validation.

5-column Kanban Tasks board with Sprint/Backlog management, Projects workspace manager, Privacy & Permissions (Emergency Stop), Runtime diagnostics, and scheduled SHA-256 verified Backups / Safe Restore / Export.