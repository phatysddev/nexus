NEXUS — Design System & UI Specification

Version: 0.1.0

Target Stack: React + TypeScript + Tailwind CSS (inside Tauri 2 WebView)

Theme Philosophy: Dark Calm Obsidian — Low-glare, high-clarity local-first desktop control plane with Mint/Teal primary accents and strict semantic risk/status indicators.

1. Design Tokens (Tailwind CSS)

Use CSS variables in apps/desktop/src/index.css mapped to Tailwind utilities so Light/System themes can be supported later while keeping Dark Calm Obsidian as the default.

1.1 Color Palette

Token

Hex / Value

Usage

--bg-canvas

#0B0E11

Main workspace background

--bg-sidebar

#0D1114

Left navigation sidebar & Settings secondary nav

--bg-surface

#12161B

Cards, panels, inspector containers, input backgrounds

--bg-surface-elevated

#171C22

Hovered list items, active dropdowns, modals

--border-subtle

#1F262E

1px dividers, card borders, input borders

--border-strong

#2D3640

Active input borders, secondary button borders

--text-primary

#F1F5F9

Page titles, primary labels, active nav text

--text-secondary

#94A3B8

Descriptions, metadata labels, inactive nav items

--text-muted

#64748B

Placeholders, timestamps, section headers (WORKSPACE, LIBRARY)

--accent-mint

#6EE7B7

Primary buttons, active toggles, logo ring, step checkmarks

--accent-mint-text

#062018

Text inside solid Mint primary buttons

--accent-mint-bg

rgba(110, 231, 183, 0.12)

Active nav item fill, selected card tint, Allowed / Connected pill bg

--status-amber

#F59E0B

Ask policy, High Risk, Awaiting approval, Approval count badge

--status-amber-bg

rgba(245, 158, 11, 0.14)

Amber warning banners, risk pills, Approve once button tint

--status-danger

#EF4444

Denied, Not allowed, Emergency Stop, Delete all local data

--status-danger-bg

rgba(239, 68, 68, 0.12)

Danger zone container, Denied pill bg, Stop run button

1.2 Typography & Spacing

Font Family: System UI sans-serif (Inter, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif) for UI; Monospace (JetBrains Mono, ui-monospace) for paths (~/.config/nexus/), Run IDs (#0421), terminal test logs, and API key masks.

Scale:

Page Title: 24px (text-2xl font-semibold tracking-tight)

Section Header (Uppercase): 11px (text-[11px] font-semibold uppercase tracking-wider text-muted)

Card Title: 14px (text-sm font-medium)

Body / Table Cell: 13px (text-[13px])

Badges / Pills: 11px (text-[11px] font-medium px-2 py-0.5 rounded-full)

Border Radius: Cards 10px (rounded-xl), Inputs & Buttons 8px (rounded-lg), Pills 9999px (rounded-full).

2. Global App Shell Layout

Every main view shares a persistent 3-region desktop shell:

Left Sidebar (w-[220px] shrink-0 border-r):

Header: NEXUS circular mint logo + NEXUS + v0.1.0 · Local, followed by status pill ● Local runtime · Online.

Section WORKSPACE: Overview, Chat, Agents, Tasks, Approvals (with amber numeric badge when pending > 0).

Section LIBRARY: Projects, Knowledge.

Footer (pinned bottom): Settings nav item + User Profile switcher (Avatar, Display Name, Workspace Name).

Top Bar (h-[48px] border-b px-6 flex items-center justify-between):

Left: Breadcrumb (Workspace / Agents / Create agent, Settings / Models & Providers, etc.) or current date on Overview, or thread title on Chat.

Right: Persistent status pills: ● Local Runtime: Running (mint tint) and Local-only (neutral border). On Chat, also includes Temporary Chat toggle.

Main Content Area (flex-1 overflow-hidden):

Uses one of 3 standard layout templates:

Master-Detail Split: Center scrollable list (flex-1) + Right Inspector Panel (w-[340px] border-l). Used in Agents, Approvals, Projects, Knowledge.

4-Step Wizard: Horizontal stepper bar + Left scrollable form (flex-1) + Right sticky PREVIEW / PERMISSION SUMMARY card (w-[320px]) + Sticky bottom footer (Back, Save draft, Continue / Activate agent).

Settings Split: Secondary Settings Sidebar (w-[210px] border-r) grouped into GENERAL, AI SYSTEM, DATA & SECURITY, ABOUT + Right scrollable form canvas.

3. Core Screen Specifications

3.1 Chat (Workspace / Chat) — Milestone 1

Message Stream: Clean centered column (max-w-3xl mx-auto).

Agent Routing Banner: Subtle bordered pill between user prompt and response showing active agent & step (e.g., ✦ Pixel Gen Style agent selected · Generating 16-bit sprite).

Structured Output: Supports Markdown tables (e.g., subscription breakdown), generated image previews (with Open preview / artifact path), source citation chips (Gmail receipts · 5 sources), and collapsible v Agent execution summary (showing model used, token count, and USD cost).

Composer: Rounded bottom box with placeholder Ask NEXUS anything..., attachment button, @ Agent mention trigger, Model selector dropdown, and Mint send button.

3.2 Agents & 4-Step Creation Wizards (Workspace / Agents) — Milestones 1–3

List View: Tabs (My Agents, Runs, Activity), search + Type / Status filters, + Create agent Mint button. Selected row has a 2px Mint left accent bar. Right Inspector shows Enabled toggle, Type, Runtime, Workspace, Capabilities, Connected Tools, Current Run, Activity Timeline, and Edit configuration / Test agent / Stop run actions.

Type Selector (/agents/create): 3 equal cards:

Native Agent (e.g., My Subscription) — Models, instructions, MCP tools.

External Agent (e.g., Codex, Claude Code, Antigravity) — Local CLI/MCP adapter orchestration.

Generative Agent (e.g., Pixel Gen Style) — Image/asset generation with style prompts & references.

4-Step Wizard Flow (1. Identity → 2. Configuration → 3. Tools & Trust → 4. Test & Activate):

Generative Agent (Milestone 1):

Step 1: Icon, Name, Category, Description, Output Type (Image Generation / Asset Variants), Capabilities tags, Routing Examples. Right preview shows live Style Preview thumbnail.

Step 2: Image Model (Provider, Primary model, Alternative provider), System Prompt, Style Prompt, Output Preferences (Aspect ratio, Format, Background, Images per run), Style References uploader.

Step 3: Generation Tools, Output Destination (~/.config/nexus/artifacts/Pixel-Gen), Reference Image Policy (Allowed/Ask), Memory scope, Generation Budget cap.

Step 4: Configuration Review checklist, Test Generation prompt + Generate test image button, Test Result preview with Open preview / Generate again / Accept test result gate before Activate agent is enabled.

Native Agent (Milestone 2): Provider/Model, Temperature slider, System Prompt, Response Preferences (Currency, Format), Connected Tools (Gmail/Sheets) with per-action Allowed/Ask/Denied policies, Synthetic receipt test runner.

External Agent (Milestone 3): Auto-detect installed CLI (Codex, Claude Code, Antigravity), Local vs Cloud Runtime, Scoped Workspace directory (Read-only default), Tool Permissions matrix, Synthetic fixture isolation test.

3.3 Knowledge / Personal Brain (Library / Knowledge) — Milestone 1

Tabs: All Memories, Personal, Agents, Projects + + Add memory button.

List & Inspector: Each row maps to a Markdown file in ~/.config/nexus/brain/. Right Inspector displays Scope, Storage (Local-only), Source, Last updated, editable Content box, Access & Privacy rules, and Edit memory / Delete memory buttons. Footer reminder: Temporary chats do not create long-term memories.

3.4 Settings (Settings / *) — Milestones 1–3

Models & Providers (Milestone 1):

Default intelligence model selector, Configured Providers list (OpenAI, Google Gemini, Anthropic, Ollama) with masked API keys (sk-••••••••), Connected status, Test connection, Configure, and Monthly Budget Progress Bars (OpenAI $40/mo, Gemini $10/mo).

Model Routing section (Default text, Default image generation, Fallback).

Spec Alignment Note: Display plaintext XDG storage note (API keys are stored locally in ~/.config/nexus/auth.json with 0600 permissions) instead of macOS Keychain.

Storage & Backup (Milestone 1): Segmented storage bar (Conversations, Knowledge & Memory, Artifacts, Runtime logs, Cache), Local data directory path (~/.config/nexus on macOS/Ubuntu, %APPDATA%\nexus on Windows) with Open folder button, Backup controls, and Danger Zone.

Profile, Preferences, About NEXUS (Milestone 1): User identity/localization (Asia/Bangkok, THB), Appearance/Chat/Shortcut toggles, System Information (Tauri 2, React + TypeScript, Rust + Tokio, Axum).

Plugins & Connections, Notifications (Milestone 2): Cloud Connections (Gmail, Google Sheets) + Local Tools (Filesystem, Terminal, Git, Image Generation); Desktop/In-app alert toggles & Quiet Hours (23:00–07:00).

Privacy & Permissions, Runtime (Milestones 2–3): Autonomy level segmented control (Manual / Adaptive / Autonomous), Action Permissions matrix (Allowed/Ask/Denied), Execution Limits, Emergency Stop, Local Runtime controls, and External Agent Adapter health status.

3.5 Overview, Tasks, Approvals & Projects — Milestones 2–3

Overview: Greeting (Good morning, {name}), Quick Ask bar (⌘K), 3 KPI cards (Tasks today, Agents working, Pending approval), Up next timeline, Recent activity log, right-column Needs you approval card + Agent status list.

Approvals: Pending / History tabs. Right Inspector shows metadata (Requesting agent, Project, Run ID, Action, Destination, Data transfer), amber warning box, Data Preview table (explicitly noting excluded secrets), and Approve once (amber primary) / Configure scoped approval / Deny buttons.

Tasks & Projects: Kanban board (To Do, In Progress, Blocked, In Review, Done) with agent running/approval badges; Projects master-detail view showing local workspace path, Git branch, connected agents, and project context Markdown files.

4. Implementation Guidelines for AI Coding Agents

Component Modularity: Build reusable primitives in apps/desktop/src/components/ui/: StatusPill, PolicyBadge (Allowed/Ask/Denied), InspectorPanel, WizardStepper, ToggleSwitch, and BudgetBar.

State & IPC: Never mock permanent state in localStorage. Fetch config, agents, brain entries, and budget metrics via Tauri invoke() commands backed by nexus-core.

Icons: Use lucide-react with strokeWidth={1.75} to match the crisp, minimal line icons in the mockups.