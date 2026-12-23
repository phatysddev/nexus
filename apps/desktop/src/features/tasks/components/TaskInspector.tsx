import { AlertTriangle, CheckCircle2, ExternalLink, FileText, OctagonX, ShieldAlert, Terminal } from "lucide-react";
import { InspectorPanel, StatusPill } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { STATUS_LABEL, statusTone } from "../tasks";

export function TaskInspector({ model }: { model: TasksModel }) {
  const {
    activeTask,
    runs,
    activeLiveLogs,
    cancelling,
    error,
    handleAcceptTask,
    handleCancelRun,
    handleRevealArtifact,
    handleOpenRunLog,
    onOpenApprovals,
  } = model;

  return (
    <InspectorPanel
      title={activeTask ? activeTask.title : "Task Inspector"}
      subtitle={activeTask ? `#${activeTask.id}` : "Select a task"}
      headerActions={
        activeTask && (
          <StatusPill
            tone={statusTone(activeTask.status)}
            label={STATUS_LABEL[activeTask.status]}
          />
        )
      }
      footer={
        activeTask && (
          <div className="flex flex-wrap items-center gap-2">
            {activeTask.status === "in_review" && (
              <button
                type="button"
                onClick={() => void handleAcceptTask(activeTask.id)}
                className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-mint px-3 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90"
              >
                <CheckCircle2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Accept</span>
              </button>
            )}
            {activeTask.status === "in_progress" && (
              <button
                type="button"
                disabled={cancelling}
                onClick={() => void handleCancelRun(activeTask.id)}
                className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-danger-bg px-3 py-2 text-xs font-semibold text-danger transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <OctagonX className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>{cancelling ? "Stopping…" : "Stop run"}</span>
              </button>
            )}
            {activeTask.outputArtifactPath && (
              <button
                type="button"
                onClick={() =>
                  void handleRevealArtifact(activeTask.outputArtifactPath!)
                }
                className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary hover:bg-surface-elevated"
              >
                <FileText className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
                <span>Open Artifact</span>
              </button>
            )}
            {activeTask.approvalId !== null && (
              <button
                type="button"
                onClick={() => onOpenApprovals(activeTask.approvalId ?? undefined)}
                className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-amber px-3 py-2 text-xs font-semibold text-amber-text hover:opacity-90"
              >
                <ShieldAlert className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Notification #{activeTask.approvalId}</span>
                <ExternalLink className="h-3 w-3" strokeWidth={1.75} />
              </button>
            )}
          </div>
        )
      }
    >
      {error && (
        <div className="mb-3 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {error}
        </div>
      )}

      {!activeTask ? (
        <p className="text-[13px] text-secondary">
          Select a task card to inspect participating External Agents, live
          redacted execution logs, generated artifacts, and pending approvals.
        </p>
      ) : (
        <div className="space-y-4 text-xs">
          <div className="rounded-xl border border-border-subtle bg-canvas p-3">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Goal Prompt
            </div>
            <p className="mt-1 leading-relaxed text-primary">
              {activeTask.goalPrompt}
            </p>
            {activeTask.summary && (
              <p className="mt-2 border-t border-border-subtle pt-2 text-secondary">
                {activeTask.summary}
              </p>
            )}
          </div>

          {activeTask.participatingAgents.length > 0 && (
            <div>
              <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                Participating Agents ({activeTask.participatingAgents.length})
              </div>
              <div className="flex flex-wrap gap-1.5">
                {activeTask.participatingAgents.map((agent) => (
                  <span
                    key={agent}
                    className="rounded-full border border-mint/30 bg-mint-bg px-2.5 py-0.5 font-mono text-[11px] text-mint"
                  >
                    @{agent}
                  </span>
                ))}
              </div>
            </div>
          )}

          <div>
            <div className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
              <Terminal className="h-3.5 w-3.5" strokeWidth={1.75} />
              Execution Runs &amp; Redacted Logs
            </div>

            {runs.length === 0 && activeLiveLogs.length === 0 ? (
              <p className="text-muted">No execution logs recorded yet.</p>
            ) : (
              <div className="space-y-2.5">
                {activeLiveLogs.length > 0 && runs.length === 0 && (
                  <pre className="max-h-48 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-canvas p-2.5 font-mono text-[11px] text-secondary">
                    {activeLiveLogs
                      .map((l) => `[${l.agentId}] ${l.line}`)
                      .join("\n")}
                  </pre>
                )}

                {runs.map((run) => (
                  <div
                    key={run.id}
                    className="rounded-xl border border-border-subtle bg-canvas p-3"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono font-medium text-mint">
                        @{run.agentId}
                      </span>
                      <StatusPill
                        tone={statusTone(run.status)}
                        label={
                          cancelling && run.status === "in_progress"
                            ? "Stopping…"
                            : STATUS_LABEL[run.status]
                        }
                        dot={false}
                      />
                    </div>
                    <div className="mt-1 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted">
                      <span>Focus: {run.focusArea}</span>
                      {run.logPath && (
                        <button
                          type="button"
                          onClick={() => void handleOpenRunLog(run.id)}
                          className="inline-flex items-center gap-1 rounded border border-border-subtle bg-surface px-2 py-0.5 font-mono text-[10px] text-primary transition-colors hover:border-border-strong"
                        >
                          <FileText className="h-3 w-3 text-mint" strokeWidth={1.75} />
                          <span>Open full log</span>
                        </button>
                      )}
                    </div>
                    {run.parseWarning && (
                      <div className="mt-2 flex items-start gap-1.5 rounded-lg border border-amber/30 bg-amber-bg/40 px-2.5 py-1.5 text-[11px] text-amber">
                        <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" strokeWidth={1.75} />
                        <span>{run.parseWarning}</span>
                      </div>
                    )}
                    {run.logLines.length > 0 && (
                      <pre className="mt-2 max-h-36 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-surface p-2 font-mono text-[10px] leading-relaxed text-secondary">
                        {run.logLines.join("\n")}
                      </pre>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </InspectorPanel>
  );
}
