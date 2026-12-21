import { useCallback, useEffect, useState } from "react";
import { Download, FileSearch, RefreshCw } from "lucide-react";
import { Button, Card, Select, StatusPill } from "../../../components/ui";
import type { AuditLogEntry, AuditLogQuery } from "../../../types";
import { exportAuditLog, isTauriRuntime, queryAuditLog } from "../api";

function riskTone(risk: string): "neutral" | "amber" | "danger" {
  if (risk === "high") return "danger";
  if (risk === "medium") return "amber";
  return "neutral";
}

function outcomeTone(outcome: string): "neutral" | "mint" | "amber" | "danger" {
  if (outcome === "approved_once" || outcome === "approved_scoped" || outcome === "allowed") {
    return "mint";
  }
  if (outcome === "denied" || outcome === "blocked" || outcome === "revoked" || outcome === "emergency_stopped") {
    return "danger";
  }
  return "amber";
}

function downloadText(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

export function AuditLogPanel() {
  const inTauri = isTauriRuntime();
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [riskFilter, setRiskFilter] = useState("all");
  const [outcomeFilter, setOutcomeFilter] = useState("all");
  const [entries, setEntries] = useState<AuditLogEntry[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const buildQuery = useCallback(
    (): AuditLogQuery => ({
      search: search.trim() || null,
      riskLevel: riskFilter === "all" ? null : riskFilter,
      outcome: outcomeFilter === "all" ? null : outcomeFilter,
      limit: 50,
      offset: 0,
    }),
    [search, riskFilter, outcomeFilter],
  );

  const load = useCallback(async () => {
    if (!inTauri || !open) return;
    setLoading(true);
    setError(null);
    try {
      const page = await queryAuditLog(buildQuery());
      setEntries(page.entries);
      setTotal(page.total);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri, open, buildQuery]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleExport(format: "json" | "csv") {
    if (!inTauri) return;
    try {
      const content = await exportAuditLog(buildQuery(), format);
      downloadText(
        `nexus-audit-log.${format}`,
        content,
        format === "csv" ? "text/csv;charset=utf-8" : "application/json",
      );
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <FileSearch className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">Governance Audit Log</h2>
            <p className="text-xs text-secondary">
              Redacted trail of approvals, scoped rule uses, revocations, and emergency stops.
            </p>
          </div>
        </div>
        <Button variant="secondary" onClick={() => setOpen((v) => !v)}>
          {open ? "Hide audit log" : "View audit log"}
        </Button>
      </div>

      {open && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search actor, tool, action, destination…"
              className="min-w-[200px] flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            />
            <Select
              ariaLabel="Filter by risk"
              size="sm"
              className="w-32"
              value={riskFilter}
              onChange={setRiskFilter}
              options={[
                { value: "all", label: "All risks" },
                { value: "low", label: "Low", dot: "muted" },
                { value: "medium", label: "Medium", dot: "amber" },
                { value: "high", label: "High", dot: "danger" },
              ]}
            />
            <Select
              ariaLabel="Filter by outcome"
              size="sm"
              className="w-40"
              value={outcomeFilter}
              onChange={setOutcomeFilter}
              options={[
                { value: "all", label: "All outcomes" },
                { value: "approved_once", label: "Approved once", dot: "mint" },
                { value: "approved_scoped", label: "Approved scoped", dot: "mint" },
                { value: "denied", label: "Denied", dot: "danger" },
                { value: "revoked", label: "Revoked", dot: "danger" },
                { value: "blocked", label: "Blocked", dot: "danger" },
                { value: "emergency_stopped", label: "Emergency stopped", dot: "danger" },
              ]}
            />
            <button
              type="button"
              onClick={() => void load()}
              className="inline-flex items-center gap-1 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-secondary hover:text-primary"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} strokeWidth={1.75} />
              <span>Refresh</span>
            </button>
            <button
              type="button"
              onClick={() => void handleExport("json")}
              className="inline-flex items-center gap-1 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-primary hover:border-border-strong"
            >
              <Download className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>JSON</span>
            </button>
            <button
              type="button"
              onClick={() => void handleExport("csv")}
              className="inline-flex items-center gap-1 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-primary hover:border-border-strong"
            >
              <Download className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>CSV</span>
            </button>
          </div>

          {error && (
            <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
              {error}
            </div>
          )}

          <div className="overflow-x-auto rounded-xl border border-border-subtle bg-canvas">
            <table className="w-full text-left text-[11px]">
              <thead className="border-b border-border-subtle text-[11px] font-semibold uppercase tracking-wider text-muted">
                <tr>
                  <th className="px-3 py-2">Time</th>
                  <th className="px-3 py-2">Actor</th>
                  <th className="px-3 py-2">Action / Tool</th>
                  <th className="px-3 py-2">Destination</th>
                  <th className="px-3 py-2">Risk</th>
                  <th className="px-3 py-2">Outcome</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border-subtle">
                {entries.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="px-3 py-6 text-center text-muted">
                      {loading ? "Loading audit log…" : "No audit entries match current filters."}
                    </td>
                  </tr>
                ) : (
                  entries.map((entry) => (
                    <tr key={entry.id} className="hover:bg-surface/60">
                      <td className="whitespace-nowrap px-3 py-2 font-mono text-muted">
                        {entry.timestamp.replace("T", " ").slice(0, 19)}
                      </td>
                      <td className="px-3 py-2 font-mono text-mint">{entry.actor}</td>
                      <td className="px-3 py-2 text-primary">
                        <div>{entry.action}</div>
                        {entry.toolName && (
                          <div className="font-mono text-[10px] text-muted">{entry.toolName}</div>
                        )}
                      </td>
                      <td className="max-w-[180px] truncate px-3 py-2 font-mono text-secondary">
                        {entry.destination ?? "-"}
                      </td>
                      <td className="px-3 py-2">
                        <StatusPill tone={riskTone(entry.riskLevel)} label={entry.riskLevel} dot={false} />
                      </td>
                      <td className="px-3 py-2">
                        <StatusPill tone={outcomeTone(entry.outcome)} label={entry.outcome} dot={false} />
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
          <div className="text-right font-mono text-[11px] text-muted">
            Showing {entries.length} of {total} redacted entries
          </div>
        </div>
      )}
    </Card>
  );
}
