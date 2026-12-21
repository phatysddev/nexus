import { ShieldCheck } from "lucide-react";
import { EXTERNAL_ADAPTERS } from "../../external";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";
import { RoutingMetadataPreview } from "../RoutingMetadataFields";

export function ExternalPreview({
  model,
}: {
  model: ExternalAgentWizardModel;
}) {
  const {
    name,
    adapter,
    executionRuntime,
    sandboxNetworkMode,
    workspacePath,
    workspaceAccess,
    timeoutMins,
    maxConcurrentRuns,
    sessionStrategy,
    permissionCounts,
    selectedBrain,
  } = model;

  const runtimeLabel =
    executionRuntime === "docker_sandbox"
      ? "Local Sandbox (Docker)"
      : executionRuntime === "remote"
        ? "Remote (NEXUS Server)"
        : "Local Runtime";

  const adapterLabel =
    EXTERNAL_ADAPTERS.find((a) => a.id === adapter)?.name ?? adapter;

  return (
    <aside className="hidden w-[320px] shrink-0 overflow-y-auto border-l border-border-subtle bg-sidebar p-5 lg:block">
      <div className="space-y-4">
        <RoutingMetadataPreview form={model.routingMetadata} />
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Permission Summary
        </div>

        <div className="space-y-2.5 rounded-xl border border-border-subtle bg-surface p-4 text-xs">
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Agent</span>
            <span className="font-mono text-mint">@{name || "external"}</span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Adapter</span>
            <span className="text-primary">{adapterLabel}</span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Runtime</span>
            <span className="text-primary">{runtimeLabel}</span>
          </div>
          {executionRuntime === "docker_sandbox" && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-muted">Isolation</span>
              <span className="font-mono text-mint">
                {(sandboxNetworkMode || "none") === "none"
                  ? "Network isolated"
                  : "Bridge network"}
              </span>
            </div>
          )}
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Access</span>
            <span className="font-mono text-mint">
              {workspaceAccess === "read_only"
                ? "Read-only mount"
                : workspaceAccess === "worktree"
                  ? "Worktree mount"
                  : workspaceAccess}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Timeout / Conc.</span>
            <span className="font-mono text-primary">
              {timeoutMins || 30}m · {maxConcurrentRuns || 1}x
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-muted">Session</span>
            <span className="font-mono text-secondary">{sessionStrategy}</span>
          </div>
          {workspacePath && (
            <div className="border-t border-border-subtle pt-2">
              <div className="text-[11px] text-muted">Workspace Root</div>
              <div className="mt-0.5 truncate font-mono text-[11px] text-primary">
                {workspacePath}
              </div>
            </div>
          )}
        </div>

        <div className="space-y-2 rounded-xl border border-border-subtle bg-surface p-4">
          <div className="flex items-center gap-1.5 text-xs font-medium text-primary">
            <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
            Tool Policies ({selectedBrain.length} Brain docs)
          </div>
          <div className="flex flex-wrap gap-1.5">
            <span className="rounded-full bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
              {permissionCounts.allow} Allowed
            </span>
            <span className="rounded-full bg-amber-bg px-2 py-0.5 text-[11px] font-medium text-amber">
              {permissionCounts.ask} Ask
            </span>
            <span className="rounded-full bg-danger-bg px-2 py-0.5 text-[11px] font-medium text-danger">
              {permissionCounts.deny} Denied
            </span>
          </div>
        </div>
      </div>
    </aside>
  );
}
