import { Image as ImageIcon, ShieldCheck } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import type { ApprovalRecord } from "../../../types";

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

export interface CloudImageTransferPayload {
  transferPurpose?: "vision_analysis" | "image_edit";
  purpose?: string;
  agentId?: string;
  provider?: string;
  model?: string;
  variantCount?: number;
  estimatedCostUsd?: number;
  exifStripped?: boolean;
  images?: TransferImageMeta[];
  excludedSecrets?: string[];
}

export function parseTransferPayload(raw: string): CloudImageTransferPayload {
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? (parsed as CloudImageTransferPayload) : {};
  } catch {
    return {};
  }
}

export function ImageTransferPreviewBody({ item }: { item: ApprovalRecord }) {
  const payload = parseTransferPayload(item.payloadJson);
  const images = Array.isArray(payload.images) ? payload.images : [];
  const isVisionAnalysis =
    payload.transferPurpose === "vision_analysis" ||
    (payload.transferPurpose !== "image_edit" && payload.variantCount == null && Boolean(payload.purpose));

  return (
    <div className="space-y-3 text-xs">
      <dl className="space-y-1.5 rounded-lg border border-border-subtle bg-canvas p-2.5">
        <div className="flex items-center justify-between gap-2">
          <dt className="text-muted">Target model</dt>
          <dd className="truncate font-mono text-primary">
            {redactSecrets(payload.model ?? item.destination)}
          </dd>
        </div>
        {isVisionAnalysis ? (
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Purpose</dt>
            <dd className="text-primary">Vision analysis</dd>
          </div>
        ) : (
          <div className="flex items-center justify-between gap-2">
            <dt className="text-muted">Variants</dt>
            <dd className="font-mono tabular-nums text-primary">
              {payload.variantCount ?? 1}
              {typeof payload.estimatedCostUsd === "number" &&
                ` · est. ${formatUsd(payload.estimatedCostUsd)}`}
            </dd>
          </div>
        )}
        <div className="flex items-center justify-between gap-2">
          <dt className="text-muted">EXIF sanitization</dt>
          <dd>
            <StatusPill
              tone={payload.exifStripped ? "mint" : "amber"}
              label={payload.exifStripped ? "EXIF stripped" : "Original metadata"}
            />
          </dd>
        </div>
      </dl>

      <div className="rounded-lg border border-mint/25 bg-mint-bg p-2.5 text-[11px] text-mint">
        <div className="flex items-start gap-2">
          <ShieldCheck className="mt-0.5 h-3.5 w-3.5 shrink-0" strokeWidth={1.75} />
          <p className="opacity-90">
            Excluded before upload:{" "}
            {(payload.excludedSecrets ?? ["API keys", "EXIF metadata"]).map(redactSecrets).join(", ")}.
          </p>
        </div>
      </div>

      {images.length > 0 && (
        <div className="space-y-1.5">
          <div className="text-[10px] font-semibold uppercase tracking-wider text-muted">
            Reference Images ({images.length})
          </div>
          {images.map((img) => (
            <div
              key={img.id}
              className="flex items-center gap-2.5 rounded-lg border border-border-subtle bg-canvas p-2"
            >
              {img.previewDataUrl ? (
                <img
                  src={img.previewDataUrl}
                  alt={redactSecrets(img.filename)}
                  className="h-10 w-10 shrink-0 rounded-md border border-border-subtle bg-surface object-contain"
                />
              ) : (
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md border border-border-subtle bg-surface text-muted">
                  <ImageIcon className="h-4 w-4" strokeWidth={1.75} />
                </div>
              )}
              <div className="min-w-0 flex-1 space-y-0.5">
                <div className="truncate font-mono text-[11px] text-primary">
                  {redactSecrets(img.filename)}
                </div>
                <div className="font-mono tabular-nums text-[10px] text-secondary">
                  {img.width}×{img.height} · {(img.sizeBytes / 1024).toFixed(1)} KiB ·{" "}
                  {img.mimeType}
                </div>
                <div className="truncate font-mono text-[10px] text-muted">
                  {redactSecrets(img.previewPath)}
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
