import { useEffect, useState } from "react";
import { DiffPreview } from "../../../components/ui/DiffPreview";
import type { Worktree, WorktreeDiff } from "../../../types";
import { cleanupWorktree, getWorktreeDiff, isTauriRuntime, listWorktrees } from "../api";

export function ActiveWorktrees({ projectId }: { projectId: string }) {
  const [rows, setRows] = useState<Worktree[]>([]);
  const [diff, setDiff] = useState<WorktreeDiff>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let live = true;
    const refresh = () => void listWorktrees().then(items => {
      if (live) setRows(items.filter(r => r.projectId === projectId));
    }).catch(e => { if (live) setError(String(e)); });
    refresh();
    const timer = setInterval(refresh, 5000);
    return () => { live = false; clearInterval(timer); };
  }, [projectId]);
  async function act(row: Worktree, clean: boolean) {
    setBusy(true);
    setError("");
    try {
      if (clean) {
        await cleanupWorktree(row.runId);
        setRows(prev => prev.filter(r => r.runId !== row.runId));
        setDiff(undefined);
      } else setDiff(await getWorktreeDiff(row.runId));
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  return (
    <section className="space-y-3 text-xs text-secondary">
      <h3 className="font-medium text-primary">Active Worktrees</h3>
      {error && <p className="text-danger">{error}</p>}
      {!rows.length && <p>No active worktrees.</p>}
      {rows.map(row => (
        <div key={row.runId} className="space-y-2 rounded-lg border border-border-subtle bg-canvas p-3">
          <p className="break-all font-mono text-mint">{row.branchName}</p>
          <p>{row.status.replace("_", " ")}</p>
          {row.status !== "active" && <div className="flex gap-4">
            <button disabled={busy} className="text-primary" onClick={() => void act(row, false)}>Inspect diff</button>
            <button disabled={busy} className="text-danger" onClick={() => void act(row, true)}>{row.status === "applied" ? "Clean up" : "Discard worktree"}</button>
          </div>}
          {diff?.branch === row.branchName && <DiffPreview diff={diff} />}
        </div>
      ))}
    </section>
  );
}
