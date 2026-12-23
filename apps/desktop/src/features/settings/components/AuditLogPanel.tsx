import { useCallback, useEffect, useState } from "react";
import { ChevronRight, Download, RefreshCw } from "lucide-react";
import { SearchInput, Select, StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type { AuditLogEntry, AuditLogQuery } from "../../../types";
import { exportAuditLog, isTauriRuntime, queryAuditLog } from "../api";
import { SettingsGroup } from "./SettingsPrimitives";

function riskTone(risk: string): "muted" | "amber" | "danger" {
  if (risk === "high") return "danger";
  if (risk === "medium") return "amber";
  return "muted";
}

function outcomeTone(outcome: string): "mint" | "amber" | "danger" {
  if (
    outcome === "approved_once" ||
    outcome === "approved_scoped" ||
    outcome === "allowed"
  ) {
    return "mint";
  }
  if (
    outcome === "denied" ||
    outcome === "blocked" ||
    outcome === "revoked" ||
    outcome === "emergency_stopped"
  ) {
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
    <SettingsGroup title="Audit log" className="mt-8">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="group flex w-full items-center justify-between gap-4 py-3.5 text-left"
      >
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-primary">
            Governance audit log
          </div>
          <div className="mt-0.5 truncate text-xs text-muted">
            Redacted trail of approvals, scoped rules, revocations, and emergency stops
          </div>
        </div>
        <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
          <span>{open ? "Hide" : "View"}</span>
          <ChevronRight
            className={`h-3.5 w-3.5 transition-transform ${open ? "rotate-90" : ""}`}
            strokeWidth={1.75}
          />
        </span>
      </button>

      {open && (
        <div className="space-y-3 pb-4">
          <div className="flex flex-wrap items-center gap-2">
            <SearchInput
              label="Search audit log"
              value={search}
              onChange={setSearch}
              focusOnSlash={false}
              blurOnEscape
              widthClassName="min-w-[180px] flex-1"
            />
            <Select
              ariaLabel="Filter by risk"
              size="sm"
              className="w-[116px]"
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
              className="w-[144px]"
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
              aria-label="Refresh audit log"
              onClick={() => void load()}
              className="rounded-md p-1.5 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
                strokeWidth={1.75}
              />
            </button>
            <button
              type="button"
              onClick={() => void handleExport("json")}
              className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              <Download className="h-3 w-3 text-mint" strokeWidth={1.75} />
              <span>JSON</span>
            </button>
            <button
              type="button"
              onClick={() => void handleExport("csv")}
              className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              <Download className="h-3 w-3 text-mint" strokeWidth={1.75} />
              <span>CSV</span>
            </button>
          </div>

          {error && (
            <p role="alert" className="text-xs text-danger">
              {collapseEmbeddedHomePaths(error)}
            </p>
          )}

          <div className="overflow-x-auto border-t border-border-subtle">
            <table className="w-full text-left text-[11.5px]">
              <thead className="border-b border-border-subtle text-[11px] font-medium text-muted">
                <tr>
                  <th className="py-2 pr-3 font-medium">Time</th>
                  <th className="py-2 pr-3 font-medium">Actor</th>
                  <th className="py-2 pr-3 font-medium">Action / Tool</th>
                  <th className="py-2 pr-3 font-medium">Destination</th>
                  <th className="py-2 pr-3 font-medium">Risk</th>
                  <th className="py-2 font-medium">Outcome</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border-subtle">
                {entries.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="py-6 text-center text-muted">
                      {loading
                        ? "Loading audit log…"
                        : "No audit entries match current filters."}
                    </td>
                  </tr>
                ) : (
                  entries.map((entry) => (
                    <tr key={entry.id}>
                      <td className="whitespace-nowrap py-2.5 pr-3 font-mono tabular-nums text-muted">
                        {entry.timestamp.replace("T", " ").slice(0, 19)}
                      </td>
                      <td className="py-2.5 pr-3 font-mono text-mint">
                        {entry.actor}
                      </td>
                      <td className="py-2.5 pr-3 text-primary">
                        <div>{entry.action}</div>
                        {entry.toolName && (
                          <div className="font-mono text-[10.5px] text-muted">
                            {entry.toolName}
                          </div>
                        )}
                      </td>
                      <td className="max-w-[160px] truncate py-2.5 pr-3 font-mono text-secondary">
                        {entry.destination
                          ? collapseEmbeddedHomePaths(entry.destination)
                          : "—"}
                      </td>
                      <td className="whitespace-nowrap py-2.5 pr-3">
                        <span className="inline-flex items-center gap-1.5 text-secondary">
                          <StatusDot tone={riskTone(entry.riskLevel)} />
                          <span>{entry.riskLevel}</span>
                        </span>
                      </td>
                      <td className="whitespace-nowrap py-2.5">
                        <span className="inline-flex items-center gap-1.5 text-secondary">
                          <StatusDot tone={outcomeTone(entry.outcome)} />
                          <span>{entry.outcome}</span>
                        </span>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
          <div className="text-right font-mono text-[11px] tabular-nums text-muted">
            Showing {entries.length} of {total} redacted entries
          </div>
        </div>
      )}
    </SettingsGroup>
  );
}
