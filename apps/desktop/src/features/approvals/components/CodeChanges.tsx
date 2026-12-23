import { DiffPreview } from "../../../components/ui/DiffPreview";
import type { ApprovalRecord, WorktreeDiff } from "../../../types";

export function parseCodeChanges(item: ApprovalRecord): WorktreeDiff | null {
  try {
    const diff: WorktreeDiff = JSON.parse(item.payloadJson);
    return Array.isArray(diff?.files) && typeof diff.preview === "string" ? diff : null;
  } catch {
    return null;
  }
}

export function CodeChangesPreview({ diff }: { diff: WorktreeDiff }) {
  return <DiffPreview diff={diff} />;
}
