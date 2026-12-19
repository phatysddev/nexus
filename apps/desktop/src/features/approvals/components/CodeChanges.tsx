import { useState } from "react";
import { InspectorPanel, StatusPill } from "../../../components/ui";
import { DiffPreview } from "../../../components/ui/DiffPreview";
import type { ApprovalRecord, WorktreeDiff, WorktreeStrategy } from "../../../types";
import type { ApprovalsModel } from "../hooks/useApprovals";

export function CodeChanges({ item, model }: { item: ApprovalRecord; model: ApprovalsModel }) {
  const [strategy, setStrategy] = useState<WorktreeStrategy>("keep_branch");
  let diff: WorktreeDiff;
  try {
    diff = JSON.parse(item.payloadJson);
    if (!Array.isArray(diff.files) || typeof diff.preview !== "string") throw Error();
  } catch {
    return <p className="p-4 text-danger">Code preview unavailable. Inspect this worktree in Projects.</p>;
  }
  const blocked = diff.files.some(file => file.status === "deleted");
  return (
    <InspectorPanel title="Code Changes Preview" footer={item.status === "pending" && (
      <div className="space-y-2 text-xs">
        {blocked && <p className="text-danger">Project file deletion is denied.</p>}
        <label className="block text-secondary">Approval strategy
          <select className="mt-1 w-full rounded-lg border border-border-subtle bg-surface p-2 text-primary" value={strategy}
            onChange={e => setStrategy(e.target.value as WorktreeStrategy)}>
            <option value="keep_branch">Keep as local branch (Recommended)</option>
            <option value="apply_patch">Apply patch to working tree</option>
          </select>
        </label>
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
      <DiffPreview diff={diff} />
    </InspectorPanel>
  );
}
