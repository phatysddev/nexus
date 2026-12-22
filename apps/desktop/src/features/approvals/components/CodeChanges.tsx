import { useState } from "react";
import { InspectorPanel, Select, StatusPill } from "../../../components/ui";
import { DiffPreview } from "../../../components/ui/DiffPreview";
import type { ApprovalRecord, WorktreeDiff, WorktreeStrategy } from "../../../types";
import type { ApprovalsModel } from "../hooks/useApprovals";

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

export function CodeChanges({ item, model }: { item: ApprovalRecord; model: ApprovalsModel }) {
  const [strategy, setStrategy] = useState<WorktreeStrategy>("keep_branch");
  const diff = parseCodeChanges(item);
  if (!diff) {
    return <p className="p-4 text-danger">Code preview unavailable. Inspect this worktree in Projects.</p>;
  }
  const blocked = diff.files.some(file => file.status === "deleted");
  return (
    <InspectorPanel title="Code Changes Preview" footer={item.status === "pending" && (
      <div className="space-y-2 text-xs">
        {blocked && <p className="text-danger">Project file deletion is denied.</p>}
        <div className="space-y-1">
          <label className="block text-secondary">Approval strategy</label>
          <Select
            ariaLabel="Approval strategy"
            size="sm"
            value={strategy}
            onChange={(val) => setStrategy(val as WorktreeStrategy)}
            options={[
              { value: "keep_branch", label: "Keep as local branch (Recommended)", dot: "mint" },
              { value: "apply_patch", label: "Apply patch to working tree", dot: "amber" },
            ]}
          />
        </div>
        <button disabled={model.resolving || blocked} className="w-full rounded-lg bg-amber p-2 font-semibold text-amber-text disabled:opacity-50"
          onClick={() => void model.handleDecision("approve_once", strategy)}>Approve once</button>
        <button disabled={model.resolving} className="w-full rounded-lg border border-danger/30 bg-danger-bg p-2 text-danger"
          onClick={() => void model.handleDecision("deny")}>Deny &amp; discard worktree</button>
      </div>
    )}>
      <dl className="mb-4 space-y-2 text-xs">
        {[["Requesting agent", "@" + item.agentId], ["Project", item.projectName], ["Run ID", item.runId], ["Branch", diff.branch]].map(([label, value]) => (
          <div key={label} className="flex justify-between gap-2"><dt className="shrink-0 text-muted">{label}</dt><dd className="break-all text-right font-mono text-primary">{value}</dd></div>
        ))}
        <div className="flex items-center justify-between"><dt className="text-muted">Risk</dt><dd><StatusPill tone="amber" label="High Risk · Local Code Write" /></dd></div>
      </dl>
      <CodeChangesPreview diff={diff} />
    </InspectorPanel>
  );
}
