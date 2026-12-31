# NEXUS

**NEXUS** is an open-source, local-first **Personal AI Operating System & Universal Agent Control Plane** built with **Tauri 2 (100% Rust Backend + Tokio + Local Axum Bridge + React/TypeScript UI)** and a headless terminal client (`nexus-cli`) for macOS, Ubuntu (Linux), and Windows.

Designed for local data sovereignty and governed autonomy, NEXUS stores your memory in Markdown, routes across multiple AI providers under hard monthly budget caps, orchestrates Native, Generative, and External Coding Agents (BYOA), and exposes a Global Quick Bar (`CommandOrControl+Shift+Space`).

---

## Install from GitHub Releases

Download installers for **macOS (Universal)**, **Ubuntu / Linux (`.deb` / `.AppImage` / `.rpm`)**, **Windows (`.msi` / `.exe`)**, and **`nexus-cli`** archives (macOS CLI requires Apple Silicon) from the [GitHub Releases page](https://github.com/phatysddev/nexus/releases).

> **Upgrading from earlier milestone builds (`v0.1.0-m1`–`v0.5.0`)?**
> The first public release reset versioning to **`v0.1.0`**. If a milestone build has a higher version number, download and install **the current release manually once** to receive future automatic updates cleanly. Your `~/.config/nexus/` data and SQLite database remain compatible.

Starting with v0.1.1, new profiles get OpenAI and Gemini caps of $40 and $10 per month. Existing profiles with an empty `monthlyUsd` map stay uncapped. Review `nexus budget` before sending paid requests.

Verify CLI archives against `SHA256SUMS.txt` on the release page:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
# or on macOS:
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
```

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
7. **Data Sovereignty (`Settings / Storage & Backup`):** Plaintext XDG config (`config.jsonc`, `auth.json` with `0600` Unix permissions), `schema.json` autocomplete, segmented disk usage diagnostics, scheduled SHA-256 verified backups with safe restore (explicitly excluding `auth.json`, `worktrees/`, and `cache/`), portable personal data export, and guarded Danger Zone reset.
8. **Control Plane Capabilities:** Hardened Docker/Podman container sandboxing, headless remote worker mode (`nexus serve`), Generative `Asset Variants` with EXIF stripping & Cloud Image Transfer Privacy Gate, Scoped Approvals with hard guardrails, filterable redacted Audit Log (JSON/CSV), 5-column Sprint/Backlog Tasks board, and full Appearance/Density/Scale/Motion preferences (`Dark` / `Light` / `System`).

---

## Architecture Overview

```text
nexus/
├── Cargo.toml                  # Rust Workspace Root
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
- **Override:** Set `NEXUS_CONFIG_DIR` to an absolute path dedicated to NEXUS. Home directories, filesystem roots, system locations and linked paths are rejected.

```text
~/.config/nexus/
├── .nexus-root                 # Directory ownership marker required for a Danger Zone reset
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

# Sandbox, Remote Worker, Asset Variants, Scopes, Audit, Tasks & Backups
nexus sandbox check --json
nexus serve --host 127.0.0.1 --port 7420
nexus generate "Isometric pixel campfire" --agent pixel-gen-style --variants 4 --json
nexus approvals scopes list --json
nexus audit list --limit 50 --json
nexus audit export --format csv --out audit.csv
nexus tasks list --status blocked --json
nexus backup create --json
nexus backup list --json
nexus backup restore ./backups/nexus-backup.zip --yes
nexus export --out ./nexus-export.zip
```

---

## Backup and recovery

NEXUS creates a directory-bound ownership marker when initializing a new root or recognizing a dedicated legacy installation. A reset requires this marker and the exact phrase `DELETE NEXUS DATA`. Resetting never creates a missing marker. Keep unrelated files outside this directory.

Backups contain `config.jsonc`, Brain documents, agent definitions and an online SQLite snapshot. Pending executable approval arguments are removed. The backup and portable export both exclude `auth.json`, `bridge.json`, caches, logs, worktrees and backup directories. Keep credentials out of Markdown and inline configuration. These archives are unencrypted.

Restore accepts single-disk, comment-free NEXUS ZIP32 archives up to 512 MiB with at most 8,192 entries. Limits are 256 MiB per entry, 4 MiB for the manifest, 1 GiB total uncompressed data and a 200-fold maximum expansion ratio per entry. Restore checks every file against the SHA-256 manifest and runs SQLite integrity checks in private staging. Only restore archives from trusted sources because the manifest is unsigned.

If a swap fails, the error identifies the safety snapshot and rollback outcome. If manual recovery is required, retain the reported recovery directory and snapshot until the data has been recovered.

## Remote worker access

For live runs, enable `runtime.sandbox.enabled` on the worker and set `defaultImage` to an image containing the registered Codex or Claude Code CLI. Link an enabled `docker_sandbox` agent to a project saved on the worker. Use the project ID as `workspaceId` and the agent name as `agentId` in `POST /v1/runs`. The worker supplies the command, image, network and limits. Live runs use server-generated run IDs. Both the project and agent must permit `worktree` access for writes. Review changes on the worker. Offline fixtures require explicit `synthetic: true`.

Ollama requires loopback. In Local-only mode, remote workers also require loopback unless that server has `allowLocalLan: true` and uses an RFC1918 IPv4 literal. The old `allowInLocalOnly` setting grants no access. Protected clients reject redirects. Local-only mode pauses update checks and downloads.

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

## Security & Local-First Privacy

- **Local-only inference:** Enable Local-only mode in `Settings / Privacy & Runtime` (or `--local-only` in `nexus-cli`) to restrict requests to local Ollama and pause cloud calls and update checks.
- **Plaintext key isolation:** API keys are stored locally in `auth.json` (`0600` on Unix) or loaded from `{env:VAR_NAME}`—never uploaded to NEXUS servers or included in backups/exports.
- **Vulnerability reporting:** Please follow [SECURITY.md](SECURITY.md) to report security issues privately.

## Contributing & License

- Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for setup instructions and pull request checks.
- Maintainer release & auto-updater setup: [docs/RELEASE.md](docs/RELEASE.md).
- Licensed under the [MIT License](LICENSE).
