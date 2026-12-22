import { formatUsd } from "../../../lib/format";
import { Check, Image as ImageIcon, ShieldCheck, X } from "lucide-react";
import { InspectorPanel, StatusPill } from "../../../components/ui";
import { formatUnix } from "../../../lib/format";
import type { ApprovalRecord } from "../../../types";
import { type ApprovalsModel } from "../hooks/useApprovals";
import { ScopedApprovalAction } from "./ScopedApprovalModal";

interface TransferImageMeta {
  id: string;
  filename: string;
  previewPath: string;
  previewDataUrl?: string;
  mimeType: string;
  width: number;
  height: number;
  sizeBytes: number;
  privacyTier: string;
}

interface CloudImageTransferPayload {
  agentId?: string;
  provider?: string;
  model?: string;
  variantCount?: number;
  estimatedCostUsd?: number;
  exifStripped?: boolean;
  images?: TransferImageMeta[];
  excludedSecrets?: string[];
}

function parseTransferPayload(raw: string): CloudImageTransferPayload {
  try {
    return JSON.parse(raw) as CloudImageTransferPayload;
  } catch {
    return {};
  }
}

export function ImageTransferPreview({
  item,
  model,
}: {
  item: ApprovalRecord;
  model: ApprovalsModel;
}) {
  const { resolving, handleDecision } = model;
  const payload = parseTransferPayload(item.payloadJson);
  const images = payload.images ?? [];

  return (
    <InspectorPanel
      title={item.actionLabel}
      subtitle={`${item.runId} · @${item.agentId}`}
      headerActions={
        <StatusPill tone="amber" label="Medium Risk · Cloud Image Transfer" />
      }
      footer={
        item.status === "pending" && (
          <div className="space-y-2">
            <button
              type="button"
              disabled={resolving}
              onClick={() => void handleDecision("approve_once")}
              className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg bg-amber px-3.5 py-2 text-xs font-semibold text-amber-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Check className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{resolving ? "Generating…" : "Approve once"}</span>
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
      <div className="space-y-4 text-xs">
        <dl className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Requesting agent</dt>
            <dd className="font-mono text-mint">@{item.agentId}</dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Target provider / model</dt>
            <dd className="font-mono text-primary">
              {payload.model ?? item.destination}
            </dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Variant count</dt>
            <dd className="font-mono text-primary">
              {payload.variantCount ?? 1}
              {typeof payload.estimatedCostUsd === "number" && ` · est. ${formatUsd(payload.estimatedCostUsd)}`}
            </dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">EXIF sanitization</dt>
            <dd>
              <StatusPill
                tone={payload.exifStripped ? "mint" : "amber"}
                label={payload.exifStripped ? "EXIF stripped" : "Original metadata"}
              />
            </dd>
          </div>
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Created</dt>
            <dd className="font-mono text-secondary">
              {formatUnix(item.createdAt)}
            </dd>
          </div>
        </dl>

        <div className="rounded-xl border border-mint/25 bg-mint-bg/40 p-3 text-[11px] text-mint">
          <div className="flex items-start gap-2">
            <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0" strokeWidth={1.75} />
            <div>
              <div className="font-semibold">Cloud Image Transfer Preview</div>
              <p className="mt-0.5 opacity-90">
                Excluded before upload:{" "}
                {(payload.excludedSecrets ?? ["API keys", "EXIF metadata"]).join(", ")}.
              </p>
            </div>
          </div>
        </div>

        <div className="space-y-2">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Private Reference Images ({images.length})
          </div>
          {images.map((img) => (
            <div
              key={img.id}
              className="flex items-center gap-3 rounded-xl border border-border-subtle bg-canvas p-2.5"
            >
              {img.previewDataUrl ? (
                <img
                  src={img.previewDataUrl}
                  alt={img.filename}
                  className="h-14 w-14 shrink-0 rounded-lg border border-border-subtle object-contain bg-surface"
                />
              ) : (
                <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-surface text-muted">
                  <ImageIcon className="h-5 w-5" strokeWidth={1.75} />
                </div>
              )}
              <div className="min-w-0 flex-1 space-y-0.5">
                <div className="truncate font-mono text-xs text-primary">
                  {img.filename}
                </div>
                <div className="text-[11px] text-secondary">
                  {img.width}×{img.height} · {(img.sizeBytes / 1024).toFixed(1)} KiB ·{" "}
                  {img.mimeType}
                </div>
                <div className="truncate font-mono text-[10px] text-muted">
                  {img.previewPath}
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </InspectorPanel>
  );
}
