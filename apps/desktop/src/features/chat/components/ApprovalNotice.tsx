import { ShieldAlert } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import { type UiMessage } from "../chat";
import { type ChatModel } from "../hooks/useChat";

export function ApprovalNotice({ model, msg }: { model: ChatModel; msg: UiMessage }) {
  const { onOpenApprovals } = model;
  return (
    <>
      {msg.pendingApprovals && msg.pendingApprovals.length > 0 && (
        <div className="mt-3.5 rounded-xl border border-amber/35 bg-amber-bg p-3.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold text-amber">
              <ShieldAlert
                className="h-4 w-4 shrink-0"
                strokeWidth={1.75}
              />
              <span>Awaiting approval</span>
            </div>
            <StatusPill
              tone="amber"
              label={
                msg.pendingApprovals[0].riskLevel === "high"
                  ? "High Risk · External Write"
                  : "Medium Risk"
              }
            />
          </div>

          <div className="mt-2 space-y-1 text-xs text-primary">
            {msg.pendingApprovals.map((ap) => (
              <div
                key={ap.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber/20 bg-surface/80 px-3 py-2"
              >
                <div className="min-w-0">
                  <div className="font-medium">
                    {redactSecrets(ap.actionLabel)}
                  </div>
                  <div className="truncate font-mono text-[11px] text-secondary tabular-nums">
                    {redactSecrets(ap.destination)} · {redactSecrets(ap.runId)}
                  </div>
                </div>
                {onOpenApprovals && (
                  <button
                    type="button"
                    onClick={onOpenApprovals}
                    className="shrink-0 rounded-lg bg-amber px-2.5 py-1 text-[11px] font-semibold text-amber-text hover:opacity-90"
                  >
                    Review in Approvals
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </>
  );
}
