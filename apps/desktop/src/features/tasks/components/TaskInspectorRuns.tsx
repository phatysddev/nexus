import { AlertTriangle, Check, ChevronDown, ChevronRight, Copy, FileText, Terminal } from "lucide-react";
import { useState } from "react";
import { StatusPill } from "../../../components/ui";
import type { TaskLogEvent, TaskRunRecord } from "../../../types";
import { STATUS_LABEL, statusTone } from "../tasks";

export function TaskInspectorRuns({
  runs,
  liveLogs,
  cancelling,
  onOpenRunLog,
}: {
  runs: TaskRunRecord[];
  liveLogs: TaskLogEvent[];
  cancelling: boolean;
  onOpenRunLog: (runId: string) => void;
}) {
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  if (runs.length === 0 && liveLogs.length === 0) return null;

  function copyRunId(id: string) {
    void navigator.clipboard?.writeText(id).then(() => {
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1500);
    });
  }

  return (
    <section className="space-y-2 border-t border-border-subtle pt-4">
      <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
        <Terminal className="size-3.5" strokeWidth={1.75} />
        <span>Agent Runs &amp; Logs</span>
      </div>

      {liveLogs.length > 0 && runs.length === 0 && (
        <pre className="max-h-48 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-surface-recessed p-2.5 font-mono text-[11px] text-secondary">
          {liveLogs.map((l) => `[${l.agentId}] ${l.line}`).join("\n")}
        </pre>
      )}

      <div className="space-y-2">
        {runs.map((run) => {
          const isOpen = expanded[run.id] ?? run.status === "in_progress";
          return (
            <div
              key={run.id}
              className="rounded-xl border border-border-subtle bg-surface p-3 text-xs"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono font-medium text-mint">@{run.agentId}</span>
                <StatusPill
                  tone={statusTone(run.status)}
                  label={cancelling && run.status === "in_progress" ? "Stopping…" : STATUS_LABEL[run.status]}
                  dot={false}
                />
              </div>

              <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted">
                <button
                  type="button"
                  title="Copy Run ID"
                  onClick={() => copyRunId(run.id)}
                  className="inline-flex items-center gap-1 font-mono tabular-nums text-secondary hover:text-primary"
                >
                  {copiedId === run.id ? (
                    <Check className="size-3 text-mint" strokeWidth={1.75} />
                  ) : (
                    <Copy className="size-3" strokeWidth={1.75} />
                  )}
                  <span className="max-w-[140px] truncate">{run.id}</span>
                </button>
                {run.logPath && (
                  <button
                    type="button"
                    onClick={() => onOpenRunLog(run.id)}
                    className="inline-flex items-center gap-1 rounded border border-border-subtle bg-canvas px-1.5 py-0.5 font-mono text-[10px] text-primary hover:border-border-strong"
                  >
                    <FileText className="size-3 text-mint" strokeWidth={1.75} />
                    Full log
                  </button>
                )}
              </div>

              {run.parseWarning && (
                <div className="mt-2 flex items-start gap-1.5 rounded-lg border border-amber/30 bg-amber-bg px-2 py-1.5 text-[11px] text-amber">
                  <AlertTriangle className="mt-0.5 size-3.5 shrink-0" strokeWidth={1.75} />
                  <span>{run.parseWarning}</span>
                </div>
              )}

              {run.logLines.length > 0 && (
                <div className="mt-2">
                  <button
                    type="button"
                    onClick={() =>
                      setExpanded((prev) => ({ ...prev, [run.id]: !isOpen }))
                    }
                    className="flex items-center gap-1 text-[11px] text-muted hover:text-primary"
                  >
                    {isOpen ? (
                      <ChevronDown className="size-3" strokeWidth={1.75} />
                    ) : (
                      <ChevronRight className="size-3" strokeWidth={1.75} />
                    )}
                    <span className="font-mono tabular-nums">
                      {run.logLines.length} lines
                    </span>
                  </button>
                  {isOpen && (
                    <pre className="mt-1.5 max-h-44 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-surface-recessed p-2 font-mono text-[10px] leading-relaxed text-secondary">
                      {run.logLines.join("\n")}
                    </pre>
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
