import { useState } from "react";
import {
  ArrowUp,
  AtSign,
  BookOpen,
  Bot,
  CheckSquare,
  ChevronDown,
  FolderKanban,
  Paperclip,
  Plus,
  Search,
  ShieldAlert,
  Sparkles,
} from "lucide-react";
import {
  InspectorPanel,
  PolicyBadge,
  StatusPill,
  WizardStepper,
} from "../components/ui";

/* -------------------------------------------------------------------------- */
/* Overview                                                                   */
/* -------------------------------------------------------------------------- */

export function OverviewView({
  onOpenChat,
}: {
  onOpenChat: () => void;
}) {
  return (
    <div className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-6xl space-y-6">
        {/* Greeting + Quick Ask */}
        <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Good evening, Local User
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Local control plane initialized. Connect providers or start a chat
              when ready.
            </p>
          </div>

          <button
            type="button"
            onClick={onOpenChat}
            className="flex w-full max-w-md items-center justify-between gap-3 rounded-xl border border-border-subtle bg-surface px-4 py-2.5 text-left transition-colors hover:border-border-strong hover:bg-surface-elevated"
          >
            <span className="flex items-center gap-2.5 text-[13px] text-muted">
              <Sparkles className="h-4 w-4 text-mint" strokeWidth={1.75} />
              <span>Quick Ask NEXUS…</span>
            </span>
            <kbd className="rounded-md border border-border-subtle bg-canvas px-1.5 py-0.5 font-mono text-[11px] text-muted">
              ⌘K
            </kbd>
          </button>
        </div>

        {/* KPI Cards */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          {[
            { label: "Tasks today", value: "0", hint: "No active runs queued" },
            { label: "Agents working", value: "0", hint: "Registry ready" },
            {
              label: "Pending approval",
              value: "0",
              hint: "Governed actions clear",
            },
          ].map((kpi) => (
            <div
              key={kpi.label}
              className="rounded-xl border border-border-subtle bg-surface p-4"
            >
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                {kpi.label}
              </div>
              <div className="mt-2 text-2xl font-semibold tracking-tight text-primary tabular-nums">
                {kpi.value}
              </div>
              <div className="mt-1 text-xs text-secondary">{kpi.hint}</div>
            </div>
          ))}
        </div>

        {/* Asymmetric Columns */}
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          <div className="space-y-4 lg:col-span-2">
            <section className="rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between">
                <h2 className="text-sm font-medium text-primary">Up next</h2>
                <StatusPill tone="neutral" label="Scheduler idle" />
              </div>
              <p className="mt-3 text-[13px] text-secondary">
                Scheduled routines and proactive triggers will appear here once
                configured in Milestone 2.
              </p>
            </section>

            <section className="rounded-xl border border-border-subtle bg-surface p-5">
              <h2 className="text-sm font-medium text-primary">
                Recent activity
              </h2>
              <p className="mt-3 text-[13px] text-secondary">
                No agent runs recorded yet in this workspace.
              </p>
            </section>
          </div>

          <div className="space-y-4">
            <section className="rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between">
                <h2 className="text-sm font-medium text-primary">Needs you</h2>
                <StatusPill tone="mint" label="0 pending" />
              </div>
              <p className="mt-3 text-[13px] text-secondary">
                Actions configured with the <span className="text-amber">Ask</span>{" "}
                policy pause here for your review.
              </p>
            </section>

            <section className="rounded-xl border border-border-subtle bg-surface p-5">
              <h2 className="text-sm font-medium text-primary">
                Agent status
              </h2>
              <p className="mt-3 text-[13px] text-secondary">
                Native, External (BYOA), and Generative agents are managed under
                Workspace / Agents.
              </p>
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Chat                                                                       */
/* -------------------------------------------------------------------------- */

export function ChatShellView({ temporaryChat }: { temporaryChat: boolean }) {
  const [draft, setDraft] = useState("");

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Message Stream */}
      <div className="flex-1 overflow-y-auto px-6 py-8">
        <div className="mx-auto flex h-full max-w-3xl flex-col justify-center">
          <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-full border border-mint/40 bg-mint-bg">
              <Sparkles className="h-4 w-4 text-mint" strokeWidth={1.75} />
            </div>
            <h1 className="mt-4 text-2xl font-semibold tracking-tight text-primary">
              NEXUS Control Plane
            </h1>
            <p className="mx-auto mt-2 max-w-md text-[13px] leading-relaxed text-secondary">
              {temporaryChat
                ? "Temporary Chat is active. This session will never write to your Personal Brain."
                : "Provider-independent assistant backed by your Markdown Personal Brain and governed tool permissions."}
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
              <StatusPill
                tone={temporaryChat ? "amber" : "mint"}
                dot
                label={
                  temporaryChat
                    ? "Ephemeral session · Memory off"
                    : "Ready for Phase 2 wiring"
                }
              />
            </div>
          </div>
        </div>
      </div>

      {/* Composer */}
      <div className="border-t border-border-subtle bg-canvas px-6 py-4">
        <div className="mx-auto max-w-3xl rounded-xl border border-border-subtle bg-surface p-3 focus-within:border-border-strong">
          <textarea
            rows={2}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder="Ask NEXUS anything..."
            className="w-full resize-none bg-transparent px-1.5 py-1 text-[13px] text-primary placeholder:text-muted focus:outline-none"
          />

          <div className="mt-2 flex items-center justify-between gap-2 border-t border-border-subtle pt-2.5">
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                title="Attach file"
                className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                <Paperclip className="h-4 w-4" strokeWidth={1.75} />
              </button>

              <button
                type="button"
                className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                <AtSign className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
                <span>Agent</span>
              </button>

              <button
                type="button"
                className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                <span>Primary tier</span>
                <ChevronDown className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
              </button>
            </div>

            <button
              type="button"
              disabled={!draft.trim()}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <ArrowUp className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Send</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Agents (Master-Detail Split)                                               */
/* -------------------------------------------------------------------------- */

const AGENT_TABS = ["My Agents", "Runs", "Activity"] as const;

export function AgentsShellView() {
  const [activeTab, setActiveTab] =
    useState<(typeof AGENT_TABS)[number]>("My Agents");

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Agents
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Unified registry for Native, External (BYOA), and Generative agents.
            </p>
          </div>

          <button
            type="button"
            className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90"
          >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
            <span>Create agent</span>
          </button>
        </div>

        {/* Tabs & Search */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
          <div className="flex items-center gap-1">
            {AGENT_TABS.map((tab) => (
              <button
                key={tab}
                type="button"
                onClick={() => setActiveTab(tab)}
                className={`rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors ${
                  activeTab === tab
                    ? "bg-mint-bg text-primary"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                {tab}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1.5">
            <Search className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
            <input
              type="text"
              readOnly
              value=""
              placeholder="Search agents..."
              className="w-40 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
            />
          </div>
        </div>

        {/* Archetype Skeleton */}
        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-5">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <div className="flex h-9 w-9 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-mint">
                <Bot className="h-4 w-4" strokeWidth={1.75} />
              </div>
              <div>
                <div className="text-sm font-medium text-primary">
                  4-Step Agent Creation Flow
                </div>
                <div className="text-xs text-secondary">
                  File-based agent definitions in{" "}
                  <code className="font-mono text-primary">
                    ~/.config/nexus/agents/
                  </code>
                </div>
              </div>
            </div>
            <StatusPill tone="neutral" label={activeTab} />
          </div>

          <div className="mt-5 overflow-x-auto border-t border-border-subtle pt-4">
            <WizardStepper
              currentStep={0}
              steps={[
                { id: "identity", label: "Identity" },
                { id: "config", label: "Configuration" },
                { id: "trust", label: "Tools & Trust" },
                { id: "test", label: "Test & Activate" },
              ]}
            />
          </div>
        </div>
      </div>

      <InspectorPanel
        title="Agent Inspector"
        subtitle="Select an agent to inspect"
      >
        <div className="space-y-4 text-[13px] text-secondary">
          <p>
            Inspector displays runtime status, workspace isolation mode,
            capabilities, connected tools, and recent run logs.
          </p>
          <div className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Permission Policies
            </div>
            <div className="flex flex-wrap gap-2">
              <PolicyBadge policy="allowed" />
              <PolicyBadge policy="ask" />
              <PolicyBadge policy="denied" />
            </div>
          </div>
        </div>
      </InspectorPanel>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Tasks (Kanban Board Shell)                                                 */
/* -------------------------------------------------------------------------- */

const KANBAN_COLUMNS = [
  "To Do",
  "In Progress",
  "Blocked",
  "In Review",
  "Done",
] as const;

export function TasksShellView() {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden px-6 py-6">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-primary">
            Tasks
          </h1>
          <p className="mt-1 text-[13px] text-secondary">
            Goal decomposition and multi-agent execution tracking.
          </p>
        </div>
        <StatusPill tone="neutral" label="0 active tasks" />
      </div>

      <div className="mt-6 grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-x-auto md:grid-cols-5">
        {KANBAN_COLUMNS.map((col) => (
          <div
            key={col}
            className="flex min-w-[200px] flex-col rounded-xl border border-border-subtle bg-surface p-3.5"
          >
            <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
              <span className="flex items-center gap-2 text-xs font-medium text-primary">
                <CheckSquare className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
                {col}
              </span>
              <span className="font-mono text-[11px] text-muted">0</span>
            </div>
            <div className="flex flex-1 items-center justify-center py-8 text-center text-xs text-muted">
              Empty
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Approvals (Master-Detail Split)                                            */
/* -------------------------------------------------------------------------- */

export function ApprovalsShellView() {
  const [tab, setTab] = useState<"pending" | "history">("pending");

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Approvals
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Review actions gated by Governed Autonomy before execution.
            </p>
          </div>
          <PolicyBadge policy="ask" />
        </div>

        <div className="mt-5 flex items-center gap-1 border-b border-border-subtle pb-3">
          {(["pending", "history"] as const).map((item) => (
            <button
              key={item}
              type="button"
              onClick={() => setTab(item)}
              className={`rounded-lg px-3 py-1.5 text-[13px] font-medium capitalize transition-colors ${
                tab === item
                  ? "bg-mint-bg text-primary"
                  : "text-secondary hover:bg-surface-elevated hover:text-primary"
              }`}
            >
              {item}
            </button>
          ))}
        </div>

        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
          <ShieldAlert
            className="mx-auto h-6 w-6 text-muted"
            strokeWidth={1.75}
          />
          <p className="mt-3 text-sm font-medium text-primary">
            {tab === "pending"
              ? "No approvals pending"
              : "No approval history yet"}
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            External writes and destructive tool calls pause here with a Data
            Preview before proceeding.
          </p>
        </div>
      </div>

      <InspectorPanel
        title="Approval Preview"
        subtitle="No request selected"
      >
        <div className="space-y-3 text-[13px] text-secondary">
          <p>
            When an approval item is selected, this inspector shows requesting
            agent, Run ID, destination, redacted Data Preview, and policy
            controls.
          </p>
        </div>
      </InspectorPanel>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Projects (Master-Detail Split)                                             */
/* -------------------------------------------------------------------------- */

export function ProjectsShellView() {
  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Projects
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Scoped local workspaces, git branches, and project context docs.
            </p>
          </div>
          <StatusPill tone="neutral" label="Local workspaces" />
        </div>

        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
          <FolderKanban
            className="mx-auto h-6 w-6 text-muted"
            strokeWidth={1.75}
          />
          <p className="mt-3 text-sm font-medium text-primary">
            No projects linked yet
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            Link local repositories to bind project Markdown context and
            external agent isolation boundaries.
          </p>
        </div>
      </div>

      <InspectorPanel
        title="Project Inspector"
        subtitle="Select a project to inspect"
      >
        <p className="text-[13px] text-secondary">
          Displays workspace path, active git branch, connected agents, and
          associated Personal Brain context files.
        </p>
      </InspectorPanel>
    </div>
  );
}

/* -------------------------------------------------------------------------- */
/* Knowledge / Personal Brain (Master-Detail Split)                           */
/* -------------------------------------------------------------------------- */

const KNOWLEDGE_TABS = [
  "All Memories",
  "Personal",
  "Agents",
  "Projects",
] as const;

export function KnowledgeShellView() {
  const [activeTab, setActiveTab] =
    useState<(typeof KNOWLEDGE_TABS)[number]>("All Memories");

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <div className="flex-1 overflow-y-auto px-6 py-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h1 className="text-2xl font-semibold tracking-tight text-primary">
                Knowledge
              </h1>
              <p className="mt-1 text-[13px] text-secondary">
                Markdown-first Personal Brain stored in{" "}
                <code className="font-mono text-primary">
                  ~/.config/nexus/brain/
                </code>
                .
              </p>
            </div>

            <button
              type="button"
              className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="h-4 w-4" strokeWidth={1.75} />
              <span>Add memory</span>
            </button>
          </div>

          <div className="mt-5 flex items-center gap-1 border-b border-border-subtle pb-3">
            {KNOWLEDGE_TABS.map((tab) => (
              <button
                key={tab}
                type="button"
                onClick={() => setActiveTab(tab)}
                className={`rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors ${
                  activeTab === tab
                    ? "bg-mint-bg text-primary"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                {tab}
              </button>
            ))}
          </div>

          <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <BookOpen
              className="mx-auto h-6 w-6 text-muted"
              strokeWidth={1.75}
            />
            <p className="mt-3 text-sm font-medium text-primary">
              {activeTab}
            </p>
            <p className="mt-1 text-[13px] text-secondary">
              Human-readable Markdown memory files will be listed here once
              Personal Brain IPC is connected.
            </p>
          </div>
        </div>

        <div className="border-t border-border-subtle bg-canvas px-6 py-2.5 text-xs text-muted">
          Temporary chats do not create long-term memories.
        </div>
      </div>

      <InspectorPanel
        title="Memory Inspector"
        subtitle="Select a Markdown entry"
      >
        <div className="space-y-3 text-[13px] text-secondary">
          <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2">
            <span className="text-muted">Storage</span>
            <StatusPill tone="mint" label="Local-only" />
          </div>
          <p>
            Inspect scope, source, last updated timestamp, and editable Markdown
            content for the selected memory entry.
          </p>
        </div>
      </InspectorPanel>
    </div>
  );
}
