import { ArrowUpRight } from "lucide-react";
import type { ApprovalRecord, WorktreeDiff } from "../../../types";
import { formatUsd } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import { parsePayload } from "../../approvals/approvals";
import { CodingApprovalPreview, isCodingApproval } from "../../approvals/components/CodingApprovalPreview";
import { ChatDataTable } from "./ChatDataTable";
import { toSafeImageSrc } from "./imageShowcaseUtils";

export function isImageTransfer(approval: ApprovalRecord) {
  return approval.serverId === "cloud_image_transfer" && approval.toolName === "transfer_reference_images";
}

function parseJson<T>(raw: string): Partial<T> {
  try {
    const value = JSON.parse(raw);
    return value && typeof value === "object" ? value as Partial<T> : {};
  } catch {
    return {};
  }
}

type TransferPreview = {
  exifStripped: boolean;
  variantCount?: number;
  estimatedCostUsd?: number;
  images: Array<{ id: string; filename: string; previewDataUrl?: string }>;
};

/** Calm one-line ask: verb + monospace target + optional count. */
export function approvalAsk(approval: ApprovalRecord): { verb: string; target: string; count?: string } {
  if (isImageTransfer(approval)) return { verb: "Send reference image to", target: redactSecrets(approval.destination) };
  if (approval.serverId === "worktree") {
    const diff = parseJson<WorktreeDiff>(approval.payloadJson);
    return { verb: "Apply changes to", target: redactSecrets(diff.branch ?? approval.destination) };
  }
  if (approval.serverId === "builtin" && approval.toolName === "brain_write") {
    return { verb: "Write to", target: redactSecrets(approval.destination) };
  }
  if (approval.serverId === "builtin" && approval.toolName === "tasks_update") {
    return { verb: "Update", target: redactSecrets(approval.destination) };
  }
  if (approval.serverId === "builtin" && approval.toolName === "image_generate") {
    return { verb: "Generate via", target: redactSecrets(approval.destination) };
  }
  if (isCodingApproval(approval)) {
    return {
      verb: approval.toolName === "shell_run" ? "Run command in" : "Write to",
      target: redactSecrets(approval.destination),
    };
  }
  const rows = parsePayload(approval.payloadJson).rows.length;
  return { verb: "Write to", target: redactSecrets(approval.destination), count: rows ? `${rows} rows` : undefined };
}

function shortId(id?: string) {
  return id ? redactSecrets(id.length > 10 ? id.slice(0, 8) : id) : undefined;
}

function Meta({ parts }: { parts: Array<string | false | undefined> }) {
  return <div className="break-words">{parts.filter(Boolean).join(" · ")}</div>;
}

function OpenLink({ onOpen }: { onOpen?: () => void }) {
  if (!onOpen) return null;
  return (
    <button type="button" onClick={onOpen}
      className="inline-flex items-center gap-0.5 rounded-sm text-[var(--text-muted)] hover:text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]">
      Open in Approvals <ArrowUpRight size={11} strokeWidth={1.75} aria-hidden />
    </button>
  );
}

export function InlineApprovalPreview({ approval, pixelated, onOpen }: { approval: ApprovalRecord; pixelated: boolean; onOpen?: () => void }) {
  const risk = approval.riskLevel === "high" ? "High risk" : "Medium risk";

  if (isImageTransfer(approval)) {
    const payload = parseJson<TransferPreview>(approval.payloadJson);
    const first = Array.isArray(payload.images) ? payload.images[0] : undefined;
    const src = toSafeImageSrc(first?.previewDataUrl);
    const imageSrc = src?.startsWith("data:image/") ? src : undefined;
    return (
      <div className="flex items-center gap-2.5">
        {imageSrc && (
          <img src={imageSrc} alt={redactSecrets(first?.filename || "Reference image")}
            className={`h-9 w-9 shrink-0 rounded-md object-contain ${pixelated ? "chat-image-pixelated" : ""}`} />
        )}
        <div className="min-w-0 space-y-0.5">
          <Meta parts={["Cloud Image Transfer", risk,
            payload.variantCount != null && `${payload.variantCount} ${payload.variantCount === 1 ? "variant" : "variants"}`,
            typeof payload.estimatedCostUsd === "number" && `est. ${formatUsd(payload.estimatedCostUsd)}`, payload.exifStripped && "EXIF stripped", shortId(first?.id)]} />
          <OpenLink onOpen={onOpen} />
        </div>
      </div>
    );
  }

  if (approval.serverId === "worktree") {
    const diff = parseJson<WorktreeDiff>(approval.payloadJson);
    return (
      <div className="space-y-1.5">
        <Meta parts={[redactSecrets(diff.branch ?? approval.destination), `${diff.files?.length ?? 0} files`,
          `+${diff.insertions ?? 0} / −${diff.deletions ?? 0}`, risk]} />
        {diff.preview && (
          <pre className="max-h-48 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-[var(--text-secondary)]">
            {redactSecrets(diff.preview)}
          </pre>
        )}
        <OpenLink onOpen={onOpen} />
      </div>
    );
  }

  if (isCodingApproval(approval)) {
    return (
      <div className="space-y-1.5">
        <Meta parts={[risk, approval.actionLabel]} />
        <CodingApprovalPreview item={approval} />
        <OpenLink onOpen={onOpen} />
      </div>
    );
  }

  const preview = parsePayload(approval.payloadJson);
  const rows = preview.rows.slice(0, 20).map((row) => row.map(redactSecrets));
  const columns = Math.min(8, Math.max(2, ...rows.map((row) => row.length)));
  const headers = Array.from({ length: columns }, (_, index) =>
    columns === 2 ? (index === 0 ? "Field" : "Value") : `Column ${index + 1}`);
  const previewLabel = approval.serverId === "builtin" ? "Built-in Tool Preview" : "MCP Data Preview";
  return (
    <div className="space-y-1.5">
      <Meta parts={[previewLabel, risk, preview.rows.length > 0 && `${preview.rows.length} preview rows`,
        preview.excludedSecrets.length > 0 && `Excluded ${preview.excludedSecrets.map(redactSecrets).join(", ")}`]} />
      {rows.length > 0 && <ChatDataTable headers={headers} rows={rows.map((row) => row.slice(0, columns))} />}
      <OpenLink onOpen={onOpen} />
    </div>
  );
}
