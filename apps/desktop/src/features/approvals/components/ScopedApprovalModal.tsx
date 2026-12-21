import { useState } from "react";
import { ShieldCheck, X } from "lucide-react";
import { Button, Card, Modal } from "../../../components/ui";
import { type ApprovalsModel } from "../hooks/useApprovals";

type ExpiryOption = "24h" | "7d" | "30d" | "never";

const EXPIRY_LABELS: Record<ExpiryOption, string> = {
  "24h": "24 hours",
  "7d": "7 days",
  "30d": "30 days",
  never: "Until revoked",
};

function computeExpiresAt(option: ExpiryOption): string | null {
  if (option === "never") return null;
  const hours = option === "24h" ? 24 : option === "7d" ? 24 * 7 : 24 * 30;
  return new Date(Date.now() + hours * 3600 * 1000).toISOString();
}

export function ScopedApprovalAction({ model }: { model: ApprovalsModel }) {
  const { resolving, setScopedModalOpen } = model;
  return (
    <button
      type="button"
      disabled={resolving}
      onClick={() => setScopedModalOpen(true)}
      className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-2 text-[11px] font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint disabled:opacity-50"
    >
      <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.75} />
      <span>Configure scoped approval</span>
    </button>
  );
}

export function ScopedApprovalModal({
  model,
  onClose,
}: {
  model: ApprovalsModel;
  onClose: () => void;
}) {
  const { activeItem, resolving, handleDecision } = model;
  const [expiry, setExpiry] = useState<ExpiryOption>("7d");
  const [maxUsesRaw, setMaxUsesRaw] = useState("10");

  const hasMaxUses = maxUsesRaw.trim() !== "";
  const parsedMaxUses = hasMaxUses ? Number(maxUsesRaw) : null;
  const validMaxUses = parsedMaxUses === null ||
    (Number.isSafeInteger(parsedMaxUses) && parsedMaxUses > 0);
  const canSubmit = validMaxUses && (parsedMaxUses !== null || expiry !== "never");

  if (!activeItem || activeItem.status !== "pending") return null;

  async function submit() {
    if (!canSubmit) return;
    await handleDecision("approve_scoped", undefined, {
      maxUses: parsedMaxUses,
      expiresAt: computeExpiresAt(expiry),
    });
  }

  return (
    <Modal variant="settings" role="dialog" aria-modal="true" aria-label="Configure scoped approval">
      <div className="w-full max-w-lg">
      <Card variant="form">
        <div className="space-y-4">
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <div>
              <h2 className="text-sm font-semibold text-primary">
                Configure scoped approval
              </h2>
              <p className="text-[11px] text-secondary">
                Create a bounded rule and immediately run this request.
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-muted hover:bg-surface-elevated hover:text-primary"
            aria-label="Close"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs sm:col-span-2">
            <dt className="text-muted">Agent</dt><dd>{activeItem.agentId}</dd>
            <dt className="text-muted">Project</dt><dd>{activeItem.projectName}</dd>
            <dt className="text-muted">Tool</dt><dd>{activeItem.serverId}:{activeItem.toolName}</dd>
            <dt className="text-muted">Destination</dt><dd className="break-all">{activeItem.destination}</dd>
          </dl>
          <div>
            <label className="block text-[11px] text-muted">Expiration</label>
            <select
              value={expiry}
              onChange={(e) => setExpiry(e.target.value as ExpiryOption)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              {(Object.keys(EXPIRY_LABELS) as ExpiryOption[]).map((key) => (
                <option key={key} value={key}>
                  {EXPIRY_LABELS[key]}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="block text-[11px] text-muted">Max future uses</label>
            <input
              type="number"
              min={1}
              value={maxUsesRaw}
              onChange={(e) => setMaxUsesRaw(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
        </div>

        {!canSubmit && (
          <p className="text-xs text-danger" role="alert">
            Enter a positive whole number of uses or choose an expiration.
          </p>
        )}

        <div className="flex items-center justify-end gap-2 border-t border-border-subtle pt-3">
          <Button variant="secondary" disabled={resolving} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={resolving || !canSubmit} onClick={() => void submit()}>
            {resolving ? "Saving & running…" : "Approve & save rule"}
          </Button>
        </div>
        </div>
      </Card>
      </div>
    </Modal>
  );
}
