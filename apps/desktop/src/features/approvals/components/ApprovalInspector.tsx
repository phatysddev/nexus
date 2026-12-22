import { CodeChanges } from "./CodeChanges";
import { CodingApprovalPreview, isCodingApproval } from "./CodingApprovalPreview";
import { ImageTransferPreview } from "./ImageTransferPreview";
import { AlertTriangle, Check, X } from "lucide-react";
import { InspectorPanel, StatusPill } from "../../../components/ui";
import { formatUnix } from "../../../lib/format";
import { type ApprovalsModel } from "../hooks/useApprovals";
import { DataPreviewTable } from "./DataPreviewTable";
import { ScopedApprovalAction } from "./ScopedApprovalModal";

export function ApprovalInspector({ model }: { model: ApprovalsModel }) {
  const { resolving, activeItem, parsedPayload, handleDecision } = model;
  if (activeItem?.serverId === "worktree" && activeItem.toolName === "git_diff") {
    return <CodeChanges key={activeItem.id} item={activeItem} model={model} />;
  }
  if (
    activeItem?.serverId === "cloud_image_transfer" &&
    activeItem.toolName === "transfer_reference_images"
  ) {
    return (
      <ImageTransferPreview
        key={activeItem.id}
        item={activeItem}
        model={model}
      />
    );
  }
  return (
    <InspectorPanel
      title={activeItem ? activeItem.actionLabel : "Approval Preview"}
      subtitle={
        activeItem
          ? `${activeItem.runId} · @${activeItem.agentId}`
          : "No request selected"
      }
      headerActions={
        activeItem && (
          <StatusPill
            tone={activeItem.riskLevel === "high" ? "amber" : "neutral"}
            label={
              isCodingApproval(activeItem)
                ? `High Risk · ${activeItem.actionLabel}`
                : activeItem.riskLevel === "high"
                  ? "High Risk · External Write"
                  : "Medium Risk"
            }
          />
        )
      }
      footer={
        activeItem &&
        activeItem.status === "pending" && (
          <div className="space-y-2">
            <button
              type="button"
              disabled={resolving}
              onClick={() => void handleDecision("approve_once")}
              className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg bg-amber px-3.5 py-2 text-xs font-semibold text-amber-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Check className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{resolving ? "Executing…" : "Approve once"}</span>
            </button>

            <div className="flex items-center gap-2">
              <ScopedApprovalAction model={model} />
              <button
                type="button"
                disabled={resolving}
                onClick={() => void handleDecision("deny")}
                className="inline-flex items-center justify-center gap-1 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-[11px] font-medium text-danger transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <X className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Deny</span>
              </button>
            </div>
          </div>
        )
      }
    >
      {activeItem && isCodingApproval(activeItem) ? (
        <CodingApprovalPreview item={activeItem} />
      ) : !activeItem || !parsedPayload ? (
        <p className="text-[13px] text-secondary">
          When an approval item is selected, this inspector shows requesting
          agent, Run ID, destination, redacted Data Preview, and policy
          controls.
        </p>
      ) : (
        <div className="space-y-4 text-xs">
          {/* Metadata */}
          <dl className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Requesting agent</dt>
              <dd className="font-mono text-mint">@{activeItem.agentId}</dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Project</dt>
              <dd className="text-primary">{activeItem.projectName}</dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Run ID</dt>
              <dd className="font-mono text-primary">{activeItem.runId}</dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Action</dt>
              <dd className="font-mono text-primary">
                {activeItem.serverId}:{activeItem.toolName}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Destination</dt>
              <dd className="truncate text-right text-primary">
                {activeItem.destination}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Created</dt>
              <dd className="font-mono text-secondary">
                {formatUnix(activeItem.createdAt)}
              </dd>
            </div>
            {activeItem.resolvedAt && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Resolved</dt>
                <dd className="font-mono text-secondary">
                  {formatUnix(activeItem.resolvedAt)}
                </dd>
              </div>
            )}
          </dl>

          {/* Amber warning callout */}
          <div className="rounded-xl border border-amber/30 bg-amber-bg p-3 text-[12px] leading-relaxed text-amber">
            <div className="flex items-start gap-2">
              <AlertTriangle
                className="mt-0.5 h-4 w-4 shrink-0"
                strokeWidth={1.75}
              />
              <div>
                <div className="font-semibold">
                  External data transfer gated
                </div>
                <p className="mt-0.5 text-[11px] opacity-90">
                  Raw secrets are excluded and redacted ({parsedPayload.excludedSecrets.join(", ")}).
                </p>
              </div>
            </div>
          </div>

          {/* DATA PREVIEW Table */}
          <DataPreviewTable parsedPayload={parsedPayload} />
        </div>
      )}
    </InspectorPanel>
  );
}
