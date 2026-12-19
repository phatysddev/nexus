import { useCallback, useEffect, useState } from "react";
import { ShieldAlert, ShieldCheck, Trash2 } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type { ScopedApprovalRule } from "../../../types";
import {
  isTauriRuntime,
  listScopedApprovals,
  revokeAllScopedApprovals,
  revokeScopedApproval,
} from "../api";

function formatExpiry(expiresAt: string | null): string {
  if (!expiresAt) return "Until revoked";
  const d = new Date(expiresAt);
  if (Number.isNaN(d.getTime())) return expiresAt;
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
}

export function ScopedApprovalsPanel() {
  const inTauri = isTauriRuntime();
  const [rules, setRules] = useState<ScopedApprovalRule[]>([]);
  const [expanded, setExpanded] = useState(false);
  const [confirmRevokeAll, setConfirmRevokeAll] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadRules = useCallback(async () => {
    if (!inTauri) return;
    try {
      setError(null);
      setRules(await listScopedApprovals(false));
    } catch (e) {
      setError(String(e));
    }
  }, [inTauri]);

  useEffect(() => {
    void loadRules();
  }, [loadRules]);

  async function handleRevoke(id: string) {
    setBusyId(id);
    setNotice(null);
    try {
      await revokeScopedApproval(id);
      setNotice(`Revoked scoped approval ${id}.`);
      await loadRules();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyId(null);
    }
  }

  async function handleRevokeAll() {
    setBusyId("__all__");
    setNotice(null);
    try {
      const count = await revokeAllScopedApprovals();
      setConfirmRevokeAll(false);
      setNotice(`Revoked ${count} active scoped approval rule(s).`);
      await loadRules();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">
              Manage Scoped Approvals
            </h2>
            <p className="text-xs text-secondary">
              {rules.length} active bounded rule(s) allowing repeat tool calls without re-prompting.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="secondary" onClick={() => { setExpanded((v) => !v); void loadRules(); }}>
            {expanded ? "Hide rules" : "Manage scoped approvals"}
          </Button>
          {rules.length > 0 && !confirmRevokeAll && (
            <button
              type="button"
              onClick={() => setConfirmRevokeAll(true)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-1.5 text-xs font-medium text-danger hover:opacity-90"
            >
              <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Revoke active permissions</span>
            </button>
          )}
        </div>
      </div>

      {confirmRevokeAll && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-danger/35 bg-danger-bg/60 px-3.5 py-2.5 text-xs text-danger">
          <span className="inline-flex items-center gap-2">
            <ShieldAlert className="h-4 w-4 shrink-0" strokeWidth={1.75} />
            Revoke all {rules.length} active scoped approval rule(s)? Future calls will re-prompt.
          </span>
          <div className="flex items-center gap-2">
            <Button variant="secondary" onClick={() => setConfirmRevokeAll(false)}>
              Cancel
            </Button>
            <button
              type="button"
              disabled={busyId === "__all__"}
              onClick={() => void handleRevokeAll()}
              className="rounded-lg bg-danger px-3 py-1.5 text-xs font-semibold text-danger-text hover:opacity-90 disabled:opacity-50"
            >
              {busyId === "__all__" ? "Revoking…" : "Confirm revoke all"}
            </button>
          </div>
        </div>
      )}

      {error && (
        <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {error}
        </div>
      )}
      {notice && (
        <div className="rounded-lg border border-mint/30 bg-mint-bg px-3 py-2 text-xs text-mint">
          {notice}
        </div>
      )}

      {expanded && (
        <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
          {rules.length === 0 ? (
            <div className="px-4 py-6 text-center text-xs text-muted">
              No active scoped approval rules.
            </div>
          ) : (
            rules.map((rule) => (
              <div
                key={rule.id}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs"
              >
                <div className="min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-mint">@{rule.agentId}</span>
                    <span className="font-mono text-primary">{rule.toolName}</span>
                    <StatusPill
                      tone="neutral"
                      label={
                        rule.maxUses !== null
                          ? `${rule.usesCount}/${rule.maxUses} uses`
                          : `${rule.usesCount} uses`
                      }
                      dot={false}
                    />
                    <StatusPill tone="amber" label={formatExpiry(rule.expiresAt)} dot={false} />
                  </div>
                  <div className="text-[11px] text-muted">
                    Destination: <span className="font-mono text-secondary">{rule.destinationPattern}</span>
                    {rule.projectId ? ` · Project: ${rule.projectId}` : ""}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={busyId === rule.id}
                  onClick={() => void handleRevoke(rule.id)}
                  className="rounded-lg border border-danger/30 bg-danger-bg px-2.5 py-1 text-[11px] font-medium text-danger hover:opacity-90 disabled:opacity-50"
                >
                  {busyId === rule.id ? "Revoking…" : "Revoke"}
                </button>
              </div>
            ))
          )}
        </div>
      )}
    </Card>
  );
}
