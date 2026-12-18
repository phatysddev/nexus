import { ShieldCheck } from "lucide-react";
import { Card, Modal } from "../../../components/ui";
import { type ApprovalsModel } from "../hooks/useApprovals";

export function ScopedApprovalAction({ model }: { model: ApprovalsModel }) {
  const { resolving, handleDecision } = model;
  return (
    <button
      type="button"
      disabled={resolving}
      onClick={() => void handleDecision("approve_scoped")}
      className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-2 text-[11px] font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint disabled:opacity-50"
    >
      <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.75} />
      <span>Configure scoped approval</span>
    </button>
  );
}

/** Optional confirmation surface. The inbox keeps its direct approve_scoped action. */
export function ScopedApprovalModal({
  model, onClose,
}: {
  model: ApprovalsModel;
  onClose: () => void;
}) {
  const { activeItem, resolving } = model;
  if (activeItem?.status !== "pending") return null;

  return (
    <Modal variant="settings" role="dialog" aria-modal="true" aria-label="Scoped approval">
      <Card variant="form">
        <h2 className="text-sm font-medium text-primary">Configure scoped approval</h2>
        <p className="text-xs text-secondary">
          Run this request and allow future calls to{" "}
          <code className="font-mono text-primary">{activeItem.serverId}:{activeItem.toolName}</code>.
        </p>
        <div className="flex items-center gap-2">
          <button type="button" disabled={resolving} onClick={onClose}>Cancel</button>
          <ScopedApprovalAction model={model} />
        </div>
      </Card>
    </Modal>
  );
}
