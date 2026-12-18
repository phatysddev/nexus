import { useState } from "react";
import {
  CheckSquare,
  FolderKanban,
  ShieldAlert,
  Sparkles,
} from "lucide-react";
import {
  InspectorPanel,
  PolicyBadge,
  StatusPill,
} from "../components/ui";

/* -------------------------------------------------------------------------- */
/* Overview                                                                   */
/* -------------------------------------------------------------------------- */

export function OverviewView({
  agentCount,
  pendingApprovals = 0,
  onOpenChat,
  onOpenApprovals,
}: {
  agentCount: number;
  pendingApprovals?: number;
  onOpenChat: () => void;
  onOpenApprovals?: () => void;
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
              Local control plane running. {agentCount} agent
              {agentCount === 1 ? "" : "s"} registered.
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
            {
              label: "Registered agents",
              value: String(agentCount),
              hint: "Loaded from ~/.config/nexus/agents",
            },
            {
              label: "Pending approval",
              value: String(pendingApprovals),
              hint:
                pendingApprovals > 0
                  ? "Awaiting your review in Approvals"
                  : "Governed actions clear",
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
                Open Chat to test @pixel-gen-style or inspect memories in
                Knowledge.
              </p>
            </section>
          </div>

          <div className="space-y-4">
            <section className="rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between">
                <h2 className="text-sm font-medium text-primary">Needs you</h2>
                <StatusPill
                  tone={pendingApprovals > 0 ? "amber" : "mint"}
                  label={`${pendingApprovals} pending`}
                />
              </div>
              <p className="mt-3 text-[13px] text-secondary">
                Actions configured with the <span className="text-amber">Ask</span>{" "}
                policy pause here for your review.
              </p>
              {pendingApprovals > 0 && onOpenApprovals && (
                <button
                  type="button"
                  onClick={onOpenApprovals}
                  className="mt-3 rounded-lg border border-amber/30 bg-amber-bg px-3 py-1.5 text-xs font-medium text-amber hover:opacity-90"
                >
                  Open Approvals Inbox →
                </button>
              )}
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
