import { Check, ShieldAlert, X } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
import { type OverviewModel } from "../hooks/useOverview";

export function NeedsYouCard({ model }: { model: OverviewModel }) {
  const {
    onOpenApprovals, summary, resolvingId, handleQuickApproval,
    effectivePending,
  } = model;
  return (
    <Card as="section" variant="compact">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ShieldAlert
            className="h-4 w-4 text-amber"
            strokeWidth={1.75}
          />
          <h2 className="text-sm font-medium text-primary">Needs you</h2>
        </div>
        <StatusPill
          tone={effectivePending > 0 ? "amber" : "mint"}
          label={`${effectivePending} pending`}
        />
      </div>

      {(summary?.pendingApprovalItems.length ?? 0) === 0 ? (
        <p className="text-[13px] text-secondary">
          Actions configured with the{" "}
          <span className="text-amber">Ask</span> policy pause here for
          your direct review.
        </p>
      ) : (
        <div className="space-y-2.5">
          {summary?.pendingApprovalItems.slice(0, 3).map((item) => {
            const busy = resolvingId === item.id;
            if (item.actionLabel === "Local Code Write") return (
              <button key={item.id} type="button" onClick={() => onOpenApprovals(item.id)} className="w-full break-all rounded-xl border border-amber/30 bg-amber-bg p-3 text-left text-xs text-amber">
                Review code changes · {item.destination}
              </button>
            );
            return (
              <div
                key={item.id}
                onClick={() => onOpenApprovals(item.id)}
                className="cursor-pointer space-y-2.5 rounded-xl border border-amber/30 bg-amber-bg p-3 transition-colors hover:border-amber/50"
              >
                <div>
                  <div className="text-xs font-semibold text-primary">
                    {item.actionLabel}
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-secondary">
                    @{item.agentId} · {item.destination}
                  </div>
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleQuickApproval(item.id, "approve_once");
                    }}
                    className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-amber px-2.5 py-1.5 text-[11px] font-semibold text-amber-text hover:opacity-90 disabled:opacity-50"
                  >
                    <Check className="h-3 w-3" strokeWidth={1.75} />
                    <span>Review &amp; Approve</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleQuickApproval(item.id, "deny");
                    }}
                    className="inline-flex items-center justify-center gap-1 rounded-lg border border-danger/30 bg-danger-bg px-2.5 py-1.5 text-[11px] font-medium text-danger hover:opacity-90 disabled:opacity-50"
                  >
                    <X className="h-3 w-3" strokeWidth={1.75} />
                    <span>Deny</span>
                  </button>
                </div>
              </div>
            );
          })}

          <button
            type="button"
            onClick={() => onOpenApprovals()}
            className="w-full rounded-lg border border-border-subtle bg-canvas py-1.5 text-center text-xs font-medium text-secondary hover:border-border-strong hover:text-primary"
          >
            Open Notifications →
          </button>
        </div>
      )}
    </Card>
  );
}
