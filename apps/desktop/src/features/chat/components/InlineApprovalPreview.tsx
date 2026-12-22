import { ImageIcon } from "lucide-react";
import type { ApprovalRecord, WorktreeDiff } from "../../../types";
import { redactSecrets } from "../../../lib/redact";
import { parsePayload } from "../../approvals/approvals";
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
  images: Array<{ id: string; filename: string; previewDataUrl?: string }>;
};

const detailClass = "mt-1.5 border-t border-[var(--border-subtle)] pt-1.5";
const summaryClass = "cursor-pointer text-[var(--text-secondary)] hover:text-[var(--text-primary)]";

export function InlineApprovalPreview({ approval, pixelated }: { approval: ApprovalRecord; pixelated: boolean }) {
  if (isImageTransfer(approval)) {
    const payload = parseJson<TransferPreview>(approval.payloadJson);
    const first = Array.isArray(payload.images) ? payload.images[0] : undefined;
    const src = toSafeImageSrc(first?.previewDataUrl);
    return (
      <div className="mt-2 flex items-center gap-2.5">
        <div className="flex size-11 shrink-0 items-center justify-center overflow-hidden rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          {src?.startsWith("data:image/") ? (
            <img src={src} alt={redactSecrets(first?.filename || "Reference image")}
              className={`size-full object-contain ${pixelated ? "chat-image-pixelated" : ""}`} />
          ) : <ImageIcon size={14} strokeWidth={1.75} aria-hidden />}
        </div>
        <div className="min-w-0 text-[11px] text-[var(--text-muted)]">
          <div className="truncate font-mono text-[var(--text-primary)]">{redactSecrets(approval.destination)}</div>
          <div className="flex flex-wrap items-center gap-x-2">
            <span>Local artifact → Cloud</span>
            {payload.exifStripped && <span className="text-[var(--accent-mint)]">EXIF stripped</span>}
            {first?.id && <code title={redactSecrets(first.id)} className="max-w-40 truncate">{redactSecrets(first.id)}</code>}
          </div>
        </div>
      </div>
    );
  }

  if (approval.serverId === "worktree") {
    const diff = parseJson<WorktreeDiff>(approval.payloadJson);
    return (
      <div className="mt-2 text-[11px] text-[var(--text-muted)]">
        <span className="font-mono">{redactSecrets(diff.branch ?? approval.destination)}</span>
        {" · "}{diff.files?.length ?? 0} files · +{diff.insertions ?? 0} / −{diff.deletions ?? 0}
        {diff.preview && <details className={detailClass}>
          <summary className={summaryClass}>View diff</summary>
          <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap font-mono">{redactSecrets(diff.preview)}</pre>
        </details>}
      </div>
    );
  }

  const preview = parsePayload(approval.payloadJson);
  const rows = preview.rows.slice(0, 20).map((row) => row.map(redactSecrets));
  const columns = Math.min(8, Math.max(2, ...rows.map((row) => row.length)));
  const headers = Array.from({ length: columns }, (_, index) =>
    columns === 2 ? (index === 0 ? "Field" : "Value") : `Column ${index + 1}`);
  return (
    <div className="mt-2 text-[11px] text-[var(--text-muted)]">
      <div className="break-words">
        Destination · {redactSecrets(approval.destination)}{preview.rows.length ? ` · ${preview.rows.length} preview rows` : ""}
      </div>
      <span>Excluded · {preview.excludedSecrets.map(redactSecrets).join(", ")}</span>
      {rows.length > 0 && <details className={detailClass}>
        <summary className={summaryClass}>Preview data</summary>
        <ChatDataTable headers={headers} rows={rows.map((row) => row.slice(0, columns))} />
      </details>}
    </div>
  );
}
