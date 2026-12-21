import { ShieldCheck } from "lucide-react";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";
import { RoutingMetadataPreview } from "../RoutingMetadataFields";

export function PermissionSummary({ model }: { model: NativeAgentWizardModel }) {
  const {
    name, primaryModel, triageModel, preferredCurrency,
    autonomy, selectedMcpServers, maxToolCalls, executionBudgetUsd,
    permissionSummaryCounts,
  } = model;
  return (
    <aside className="hidden w-[320px] shrink-0 overflow-y-auto border-l border-border-subtle bg-sidebar p-5 lg:block">
      <div className="space-y-4">
        <RoutingMetadataPreview form={model.routingMetadata} />
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Permission Summary
        </div>

        <div className="space-y-2.5 rounded-xl border border-border-subtle bg-surface p-4 text-xs">
          <div className="flex items-center justify-between">
            <span className="text-muted">Agent</span>
            <span className="font-mono text-mint">@{name || "agent"}</span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-muted">Primary</span>
            <span className="truncate font-mono text-primary">
              {primaryModel}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-muted">Triage</span>
            <span className="truncate font-mono text-secondary">
              {triageModel}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-muted">Currency</span>
            <span className="font-mono text-primary">
              {preferredCurrency}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-muted">Autonomy</span>
            <span className="capitalize text-primary">{autonomy}</span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-muted">Run Cap</span>
            <span className="font-mono text-primary">
              {maxToolCalls} calls · ${executionBudgetUsd}
            </span>
          </div>
        </div>

        <div className="space-y-2 rounded-xl border border-border-subtle bg-surface p-4">
          <div className="flex items-center gap-1.5 text-xs font-medium text-primary">
            <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
            Tool Policies ({selectedMcpServers.length} servers)
          </div>
          <div className="flex flex-wrap gap-1.5">
            <span className="rounded-full bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
              {permissionSummaryCounts.allow} Allowed
            </span>
            <span className="rounded-full bg-amber-bg px-2 py-0.5 text-[11px] font-medium text-amber">
              {permissionSummaryCounts.ask} Ask
            </span>
            <span className="rounded-full bg-danger-bg px-2 py-0.5 text-[11px] font-medium text-danger">
              {permissionSummaryCounts.deny} Denied
            </span>
          </div>
        </div>
      </div>
    </aside>
  );
}
