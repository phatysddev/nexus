import { useMemo, useState } from "react";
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
  const [agentId, setAgentId] = useState(activeItem?.agentId ?? "");
  const [projectId, setProjectId] = useState(activeItem?.projectName ?? "");
  const [toolName, setToolName] = useState(
    activeItem ? `${activeItem.serverId}:${activeItem.toolName}` : "",
  );
  const [destination, setDestination] = useState(activeItem?.destination ?? "*");
  const [expiry, setExpiry] = useState<ExpiryOption>("7d");
  const [maxUsesRaw, setMaxUsesRaw] = useState("10");

  const parsedMaxUses = useMemo(() => {
    const trimmed = maxUsesRaw.trim();
    if (!trimmed) return null;
    const n = Number(trimmed);
    return Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
  }, [maxUsesRaw]);

  if (!activeItem || activeItem.status !== "pending") return null;

  async function submit() {
    await handleDecision("approve_scoped", undefined, {
      agentId: agentId.trim() || activeItem?.agentId || null,
      projectId: projectId.trim() || null,
      toolName: toolName.trim() || null,
      actionKind: activeItem?.actionLabel ?? null,
      destinationPattern: destination.trim() || "*",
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
          <div>
            <label className="block text-[11px] text-muted">Agent</label>
            <input
              type="text"
              value={agentId}
              onChange={(e) => setAgentId(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-[11px] text-muted">Project (optional)</label>
            <input
              type="text"
              placeholder="All projects"
              value={projectId}
              onChange={(e) => setProjectId(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div className="sm:col-span-2">
            <label className="block text-[11px] text-muted">Tool constraint</label>
            <input
              type="text"
              value={toolName}
              onChange={(e) => setToolName(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div className="sm:col-span-2">
            <label className="block text-[11px] text-muted">
              Destination pattern (exact, prefix*, or *)
            </label>
            <input
              type="text"
              value={destination}
              onChange={(e) => setDestination(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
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
            <label className="block text-[11px] text-muted">Max uses (blank = unlimited)</label>
            <input
              type="number"
              min={1}
              max={1000}
              value={maxUsesRaw}
              onChange={(e) => setMaxUsesRaw(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
        </div>

        <div className="rounded-xl border border-mint/25 bg-mint-bg/40 p-3 text-[11px] leading-relaxed text-primary">
          <div className="font-semibold text-mint">Rule preview</div>
          <p className="mt-1 text-secondary">
            Allow <span className="font-mono text-primary">@{agentId || activeItem.agentId}</span>{" "}
            to call <span className="font-mono text-primary">{toolName || "*"}</span> on{" "}
            <span className="font-mono text-primary">{destination || "*"}</span>
            {projectId.trim() ? ` inside ${projectId.trim()}` : " in any project"},{" "}
            {parsedMaxUses ? `up to ${parsedMaxUses} uses` : "unlimited uses"},{" "}
            {EXPIRY_LABELS[expiry].toLowerCase()}. Explicit deny policies and{" "}
            <span className="font-mono">git push</span> remain blocked.
          </p>
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-border-subtle pt-3">
          <Button variant="secondary" disabled={resolving} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={resolving} onClick={() => void submit()}>
            {resolving ? "Saving & running…" : "Approve & save rule"}
          </Button>
        </div>
        </div>
      </Card>
      </div>
    </Modal>
  );
}
