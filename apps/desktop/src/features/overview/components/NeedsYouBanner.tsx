import { ArrowRight, ShieldAlert } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import { type OverviewModel } from "../hooks/useOverview";

export function NeedsYouBanner({ model }: { model: OverviewModel }) {
  const { effectivePending, summary, onOpenApprovals } = model;
  if (effectivePending === 0) return null;

  const top = summary?.pendingApprovalItems[0] ?? null;
  const extra = Math.max(0, effectivePending - 1);

  return (
    <section
      aria-label="Autonomous approvals needing attention"
      className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber/30 bg-amber-bg px-4 py-3 text-xs"
    >
      <div className="flex min-w-0 items-center gap-2.5">
        <ShieldAlert className="size-4 shrink-0 text-amber" strokeWidth={1.75} />
        <div className="min-w-0">
          <span className="font-medium text-primary">
            {top ? redactSecrets(top.actionLabel) : `${effectivePending} autonomous approval${effectivePending === 1 ? "" : "s"} awaiting review`}
          </span>
          {top && (
            <span className="ml-2 font-mono text-[11px] text-secondary">
              @{redactSecrets(top.agentId)}
              {extra > 0 ? ` · +${extra} more` : ""}
            </span>
          )}
        </div>
      </div>

      <button
        type="button"
        onClick={() => onOpenApprovals(top?.id)}
        className="inline-flex shrink-0 items-center gap-1 font-medium text-amber transition-opacity hover:opacity-80"
      >
        <span>Review &amp; approve</span>
        <ArrowRight className="size-3.5" strokeWidth={1.75} />
      </button>
    </section>
  );
}
