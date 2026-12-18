import { CheckSquare, FileText, Shield, Terminal } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import type { UiMessage } from "../chat";
import type { ChatModel } from "../hooks/useChat";

export function GoalExecutionCard({
  model,
  msg,
}: {
  model: ChatModel;
  msg: UiMessage;
}) {
  const result = msg.goalResult;
  if (!result) return null;

  const { plan, runs, findings, artifactPath } = result;

  return (
    <div className="mt-3 space-y-3 rounded-xl border border-border-subtle bg-canvas p-3.5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 font-medium text-primary">
          <Terminal className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>Execution Plan · {plan.projectName}</span>
        </div>
        <div className="flex items-center gap-1.5">
          <StatusPill
            tone="mint"
            label={plan.workspaceAccess}
            dot={false}
          />
          <StatusPill
            tone="neutral"
            label={`${runs.length} parallel runs`}
            dot={false}
          />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        {plan.subTasks.map((sub) => (
          <div
            key={sub.agentId}
            className="rounded-lg border border-border-subtle bg-surface p-2.5"
          >
            <div className="flex items-center justify-between gap-1">
              <span className="font-mono text-[11px] font-medium text-mint">
                @{sub.agentId}
              </span>
              <span className="text-[10px] text-muted">{sub.adapter}</span>
            </div>
            <div className="mt-1 line-clamp-2 text-[11px] text-secondary">
              {sub.focusArea}
            </div>
          </div>
        ))}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2.5">
        <span className="inline-flex items-center gap-1.5 text-[11px] text-secondary">
          <Shield className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          {findings.length} deduplicated findings
        </span>

        <div className="flex flex-wrap items-center gap-2">
          {artifactPath && (
            <button
              type="button"
              onClick={() => void model.handleReveal(artifactPath)}
              className="inline-flex items-center gap-1 rounded-lg border border-border-strong bg-surface px-2.5 py-1 text-[11px] font-medium text-primary hover:bg-surface-elevated"
            >
              <FileText className="h-3 w-3 text-mint" strokeWidth={1.75} />
              <span>Open Artifact</span>
            </button>
          )}
          {model.onOpenTasks && (
            <button
              type="button"
              onClick={model.onOpenTasks}
              className="inline-flex items-center gap-1 rounded-lg border border-border-strong bg-surface px-2.5 py-1 text-[11px] font-medium text-primary hover:bg-surface-elevated"
            >
              <CheckSquare className="h-3 w-3 text-mint" strokeWidth={1.75} />
              <span>View in Tasks</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
