import { Activity, History } from "lucide-react";
import { EmptyState, SkeletonRows, StatusPill, type StatusTone } from "../../../components/ui";
import { formatUnix } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import { type AgentHistory } from "../hooks/useAgentHistory";
import { formatLabel } from "./AgentIdentity";

const tones: Record<string, StatusTone> = {
  in_progress: "mint", running: "mint", done: "mint", success: "mint", completed: "mint",
  blocked: "amber", awaiting_approval: "amber", failed: "danger",
};

export function AgentHistoryPane({ tab, history }: { tab: "Runs" | "Activity"; history: AgentHistory }) {
  const runs = tab === "Runs";
  const rows = runs
    ? (history.runs ?? []).map((run) => ({
        id: run.id, title: run.taskTitle, agent: run.agentId, status: run.status,
        time: run.startedAt, detail: null, runId: run.id,
      }))
    : (history.activity ?? []).map((item) => ({
        id: item.id, title: item.title, agent: item.agentId, status: item.status,
        time: item.ts, detail: item.detail, runId: null,
      }));

  if (history.loading) return <SkeletonRows rows={3} />;
  return (
    <div className="space-y-2.5">
      {history.error && <p role="alert" className="rounded-lg border border-danger/30 bg-danger-bg p-3 text-xs text-danger">
        {history.error}
      </p>}
      {!history.error && rows.length === 0 && (
        <EmptyState icon={runs ? History : Activity}
          title={runs ? "No agent task runs" : "No recent agent activity"}
          description={runs ? "Task runs appear here after an agent starts work on a task." : "Recent agent events appear here as they are recorded."} />
      )}
      {rows.length > 0 && <ul aria-label={runs ? "Agent task runs" : "Recent agent activity"} className="space-y-2.5">
        {rows.map((row) => (
          <li key={row.id} className="highlight-top space-y-2 rounded-xl border border-border-subtle bg-surface p-4">
            <div className="flex items-start gap-3">
              <div className="min-w-0 flex-1">
                <h2 className="text-sm font-semibold wrap-anywhere text-primary">{redactSecrets(row.title)}</h2>
                <p className="mt-1 font-mono text-xs wrap-anywhere text-muted">@{row.agent}</p>
              </div>
              {row.status && <StatusPill label={formatLabel(row.status)} tone={tones[row.status]} className="shrink-0" dot />}
            </div>
            {row.detail && <p className="line-clamp-2 text-[13px] wrap-anywhere text-secondary" title={redactSecrets(row.detail)}>
              {redactSecrets(row.detail)}
            </p>}
            <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1 font-mono text-[11px] text-muted">
              {row.runId && <span className="wrap-anywhere">Run {row.runId}</span>}
              <time dateTime={new Date(row.time * 1000).toISOString()}>{formatUnix(row.time)}</time>
            </div>
          </li>
        ))}
      </ul>}
    </div>
  );
}
