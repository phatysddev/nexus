import { useCallback, useEffect, useState } from "react";
import { ChevronRight } from "lucide-react";
import { Button } from "../../../components/ui";
import { collapseEmbeddedHomePaths, collapseHomePath } from "../../../lib/format";
import type { ScopedApprovalRule } from "../../../types";
import {
  isTauriRuntime,
  listScopedApprovals,
  revokeAllScopedApprovals,
  revokeScopedApproval,
} from "../api";
import { SettingsGroup } from "./SettingsPrimitives";

function formatExpiry(expiresAt: string | null): string {
  if (!expiresAt) return "Until revoked";
  const d = new Date(expiresAt);
  if (Number.isNaN(d.getTime())) return expiresAt;
  return d.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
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
    <SettingsGroup title="Scoped approvals" className="mt-8">
      <div className="flex flex-wrap items-center justify-between gap-3 py-3.5">
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => {
            setExpanded((v) => !v);
            void loadRules();
          }}
          className="group flex min-w-0 flex-1 items-center justify-between gap-3 text-left"
        >
          <div className="min-w-0">
            <div className="text-[13.5px] font-medium text-primary">
              Active repeat-approval rules
            </div>
            <div className="mt-0.5 truncate font-mono text-xs tabular-nums text-muted">
              {rules.length} active {rules.length === 1 ? "rule" : "rules"}
            </div>
          </div>
          <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
            <span>{expanded ? "Hide" : "Manage"}</span>
            <ChevronRight
              className={`h-3.5 w-3.5 transition-transform ${expanded ? "rotate-90" : ""}`}
              strokeWidth={1.75}
            />
          </span>
        </button>

        {rules.length > 0 && !confirmRevokeAll && (
          <button
            type="button"
            onClick={() => setConfirmRevokeAll(true)}
            className="shrink-0 rounded-md px-2 py-1 text-xs text-muted transition-colors hover:bg-danger-bg hover:text-danger"
          >
            Revoke all
          </button>
        )}
      </div>

      {confirmRevokeAll && (
        <div className="flex flex-wrap items-center justify-between gap-3 py-3 text-xs text-danger">
          <span>
            Revoke all {rules.length} active rule(s)? Future calls will re-prompt.
          </span>
          <div className="flex items-center gap-2">
            <Button variant="secondary" onClick={() => setConfirmRevokeAll(false)}>
              Cancel
            </Button>
            <button
              type="button"
              disabled={busyId === "__all__"}
              onClick={() => void handleRevokeAll()}
              className="rounded-lg bg-danger px-3 py-1.5 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              {busyId === "__all__" ? "Revoking…" : "Confirm revoke all"}
            </button>
          </div>
        </div>
      )}

      {error && (
        <p role="alert" className="py-2 text-xs text-danger">
          {collapseEmbeddedHomePaths(error)}
        </p>
      )}
      {notice && (
        <p role="status" className="py-2 text-xs text-mint">
          {collapseEmbeddedHomePaths(notice)}
        </p>
      )}

      {expanded && (
        <div className="divide-y divide-border-subtle border-t border-border-subtle/60 pl-3">
          {rules.length === 0 ? (
            <div className="py-4 text-xs text-muted">
              No active scoped approval rules.
            </div>
          ) : (
            rules.map((rule) => (
              <div
                key={rule.id}
                className="flex flex-wrap items-center justify-between gap-3 py-3 text-xs"
              >
                <div className="min-w-0 flex-1 space-y-0.5">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                    <span className="font-mono text-mint">@{rule.agentId}</span>
                    <span className="font-mono text-primary">{rule.toolName}</span>
                    <span className="font-mono tabular-nums text-[11px] text-muted">
                      {rule.maxUses !== null
                        ? `${rule.usesCount}/${rule.maxUses} uses`
                        : `${rule.usesCount} uses`}{" "}
                      · {formatExpiry(rule.expiresAt)}
                    </span>
                  </div>
                  <div className="truncate font-mono text-[11px] text-muted">
                    {collapseHomePath(rule.destinationPattern)}
                    {rule.projectId ? ` · Project: ${rule.projectId}` : ""}
                  </div>
                </div>
                <button
                  type="button"
                  disabled={busyId === rule.id}
                  onClick={() => void handleRevoke(rule.id)}
                  className="shrink-0 rounded-md px-2 py-1 text-xs text-muted transition-colors hover:bg-danger-bg hover:text-danger disabled:opacity-45"
                >
                  {busyId === rule.id ? "Revoking…" : "Revoke"}
                </button>
              </div>
            ))
          )}
        </div>
      )}
    </SettingsGroup>
  );
}
