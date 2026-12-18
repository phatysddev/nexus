import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  X,
} from "lucide-react";
import {
  type ApprovalDecision,
  type ApprovalRecord,
  type ApprovalResolutionResult,
  type RiskLevel,
  isTauriRuntime,
  listApprovals,
  resolveApproval,
} from "../lib/nexus";
import { InspectorPanel, PolicyBadge, StatusPill } from "../components/ui";

interface ApprovalsViewProps {
  onResolved: () => Promise<void>;
}

interface ParsedPayload {
  rows: string[][];
  excludedSecrets: string[];
  rawArguments: Record<string, unknown> | null;
}

function parsePayload(raw: string): ParsedPayload {
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const rawPreview = parsed.previewRows;
    const rows: string[][] = Array.isArray(rawPreview)
      ? rawPreview.map((item) =>
          Array.isArray(item)
            ? item.map((cell) => String(cell ?? ""))
            : [String(item ?? "")],
        )
      : [];
    const excludedSecrets = Array.isArray(parsed.excludedSecrets)
      ? parsed.excludedSecrets.map((s) => String(s))
      : ["API keys", "OAuth tokens", "auth.json"];
    const rawArguments =
      parsed.arguments && typeof parsed.arguments === "object"
        ? (parsed.arguments as Record<string, unknown>)
        : null;

    if (rows.length === 0 && rawArguments) {
      for (const [k, v] of Object.entries(rawArguments)) {
        rows.push([
          k,
          typeof v === "string" ? v : JSON.stringify(v),
        ]);
      }
    }

    return { rows, excludedSecrets, rawArguments };
  } catch {
    return {
      rows: [],
      excludedSecrets: ["API keys", "OAuth tokens", "auth.json"],
      rawArguments: null,
    };
  }
}

function formatUnix(ts: number | null): string {
  if (!ts) return "—";
  return new Date(ts * 1000).toLocaleString();
}

function statusPillProps(status: ApprovalRecord["status"]): {
  tone: "amber" | "mint" | "danger" | "neutral";
  label: string;
} {
  switch (status) {
    case "pending":
      return { tone: "amber", label: "Pending" };
    case "approved_once":
      return { tone: "mint", label: "Approved once" };
    case "approved_scoped":
      return { tone: "mint", label: "Scoped allowed" };
    case "denied":
      return { tone: "danger", label: "Denied" };
  }
}

export function ApprovalsView({ onResolved }: ApprovalsViewProps) {
  const inTauri = isTauriRuntime();
  const [tab, setTab] = useState<"pending" | "history">("pending");
  const [riskFilter, setRiskFilter] = useState<"all" | RiskLevel>("all");
  const [search, setSearch] = useState("");
  const [items, setItems] = useState<ApprovalRecord[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [loading, setLoading] = useState(inTauri);
  const [resolving, setResolving] = useState(false);
  const [feedback, setFeedback] = useState<ApprovalResolutionResult | null>(
    null,
  );
  const [error, setError] = useState<string | null>(null);

  const loadList = useCallback(async () => {
    if (!inTauri) {
      setItems([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await listApprovals("all");
      setItems(list);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  const pendingCount = useMemo(
    () => items.filter((a) => a.status === "pending").length,
    [items],
  );
  const historyCount = items.length - pendingCount;

  const filteredItems = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items.filter((item) => {
      const isPending = item.status === "pending";
      if (tab === "pending" && !isPending) return false;
      if (tab === "history" && isPending) return false;
      if (riskFilter !== "all" && item.riskLevel !== riskFilter) return false;
      if (!q) return true;
      return (
        item.actionLabel.toLowerCase().includes(q) ||
        item.agentId.toLowerCase().includes(q) ||
        item.destination.toLowerCase().includes(q) ||
        item.runId.toLowerCase().includes(q) ||
        item.toolName.toLowerCase().includes(q)
      );
    });
  }, [items, tab, riskFilter, search]);

  const activeItem =
    filteredItems.find((a) => a.id === selectedId) ?? filteredItems[0] ?? null;

  const parsedPayload = useMemo(
    () => (activeItem ? parsePayload(activeItem.payloadJson) : null),
    [activeItem],
  );

  async function handleDecision(decision: ApprovalDecision) {
    if (!activeItem || !inTauri) return;
    setResolving(true);
    setError(null);
    setFeedback(null);
    try {
      const res = await resolveApproval(activeItem.id, decision);
      setFeedback(res);
      await loadList();
      await onResolved();
    } catch (e) {
      setError(String(e));
    } finally {
      setResolving(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* Center List */}
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Approvals
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Review external writes and high-impact actions gated by Governed
              Autonomy before execution.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <PolicyBadge policy="ask" />
            <button
              type="button"
              onClick={() => void loadList()}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
                strokeWidth={1.75}
              />
              Refresh
            </button>
          </div>
        </div>

        {/* Tabs & Filters */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
          <div className="flex items-center gap-1">
            {(
              [
                ["pending", "Pending", pendingCount],
                ["history", "History", historyCount],
              ] as const
            ).map(([id, label, count]) => (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setTab(id);
                  setFeedback(null);
                }}
                className={`inline-flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors ${
                  tab === id
                    ? "bg-mint-bg text-primary"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                <span>{label}</span>
                <span
                  className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] tabular-nums ${
                    id === "pending" && count > 0
                      ? "bg-amber-bg text-amber"
                      : "bg-surface text-muted"
                  }`}
                >
                  {count}
                </span>
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <select
              aria-label="Filter by risk level"
              value={riskFilter}
              onChange={(e) =>
                setRiskFilter(e.target.value as "all" | RiskLevel)
              }
              className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-secondary outline-none focus:border-border-strong"
            >
              <option value="all">All risk levels</option>
              <option value="high">High risk</option>
              <option value="medium">Medium risk</option>
            </select>

            <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 focus-within:border-border-strong">
              <Search className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search approvals..."
                className="w-44 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
              />
            </div>
          </div>
        </div>

        {error && (
          <div className="mt-4 rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
            {error}
          </div>
        )}

        {feedback && (
          <div
            className={`mt-4 rounded-xl border px-4 py-3 text-xs ${
              feedback.executed
                ? "border-mint/30 bg-mint-bg text-mint"
                : "border-border-strong bg-surface text-secondary"
            }`}
          >
            <div className="font-medium">{feedback.executionOutcome}</div>
          </div>
        )}

        {filteredItems.length === 0 ? (
          <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-8 text-center">
            <ShieldAlert
              className="mx-auto h-6 w-6 text-muted"
              strokeWidth={1.75}
            />
            <p className="mt-3 text-sm font-medium text-primary">
              {tab === "pending"
                ? "No approvals pending"
                : "No approval history yet"}
            </p>
            <p className="mt-1 text-[13px] text-secondary">
              External writes (such as Google Sheets exports) pause here with a
              Data Preview before proceeding.
            </p>
          </div>
        ) : (
          <div className="mt-4 divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
            {filteredItems.map((item) => {
              const selected = activeItem?.id === item.id;
              const statusBadge = statusPillProps(item.status);
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setSelectedId(item.id)}
                  className={`flex w-full items-center justify-between gap-4 border-l-2 px-4 py-3.5 text-left transition-colors ${
                    selected
                      ? "border-l-amber bg-surface-elevated"
                      : "border-l-transparent hover:bg-surface-elevated/60"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium text-primary">
                        {item.actionLabel}
                      </span>
                      <StatusPill
                        tone={item.riskLevel === "high" ? "amber" : "neutral"}
                        label={
                          item.riskLevel === "high"
                            ? "High Risk · External Write"
                            : "Medium Risk"
                        }
                      />
                      <StatusPill
                        tone={statusBadge.tone}
                        dot
                        label={statusBadge.label}
                      />
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-secondary">
                      <span className="font-mono text-mint">
                        @{item.agentId}
                      </span>
                      <span className="text-muted">·</span>
                      <span className="font-mono">{item.runId}</span>
                      <span className="text-muted">·</span>
                      <span className="truncate">{item.destination}</span>
                    </div>
                  </div>

                  <span className="shrink-0 font-mono text-[11px] text-muted">
                    #{item.id}
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* Right Inspector */}
      <InspectorPanel
        title={activeItem ? activeItem.actionLabel : "Approval Preview"}
        subtitle={
          activeItem
            ? `${activeItem.runId} · @${activeItem.agentId}`
            : "No request selected"
        }
        headerActions={
          activeItem && (
            <StatusPill
              tone={activeItem.riskLevel === "high" ? "amber" : "neutral"}
              label={
                activeItem.riskLevel === "high"
                  ? "High Risk · External Write"
                  : "Medium Risk"
              }
            />
          )
        }
        footer={
          activeItem &&
          activeItem.status === "pending" && (
            <div className="space-y-2">
              <button
                type="button"
                disabled={resolving}
                onClick={() => void handleDecision("approve_once")}
                className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg bg-amber px-3.5 py-2 text-xs font-semibold text-canvas transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <Check className="h-3.5 w-3.5" strokeWidth={2} />
                <span>{resolving ? "Executing…" : "Approve once"}</span>
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={resolving}
                  onClick={() => void handleDecision("approve_scoped")}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-2 text-[11px] font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint disabled:opacity-50"
                >
                  <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>Configure scoped approval</span>
                </button>
                <button
                  type="button"
                  disabled={resolving}
                  onClick={() => void handleDecision("deny")}
                  className="inline-flex items-center justify-center gap-1 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-[11px] font-medium text-danger transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  <X className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>Deny</span>
                </button>
              </div>
            </div>
          )
        }
      >
        {!activeItem || !parsedPayload ? (
          <p className="text-[13px] text-secondary">
            When an approval item is selected, this inspector shows requesting
            agent, Run ID, destination, redacted Data Preview, and policy
            controls.
          </p>
        ) : (
          <div className="space-y-4 text-xs">
            {/* Metadata */}
            <dl className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Requesting agent</dt>
                <dd className="font-mono text-mint">@{activeItem.agentId}</dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Project</dt>
                <dd className="text-primary">{activeItem.projectName}</dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Run ID</dt>
                <dd className="font-mono text-primary">{activeItem.runId}</dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Action</dt>
                <dd className="font-mono text-primary">
                  {activeItem.serverId}:{activeItem.toolName}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Destination</dt>
                <dd className="truncate text-right text-primary">
                  {activeItem.destination}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Created</dt>
                <dd className="font-mono text-secondary">
                  {formatUnix(activeItem.createdAt)}
                </dd>
              </div>
              {activeItem.resolvedAt && (
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Resolved</dt>
                  <dd className="font-mono text-secondary">
                    {formatUnix(activeItem.resolvedAt)}
                  </dd>
                </div>
              )}
            </dl>

            {/* Amber warning callout */}
            <div className="rounded-xl border border-amber/30 bg-amber-bg p-3 text-[12px] leading-relaxed text-amber">
              <div className="flex items-start gap-2">
                <AlertTriangle
                  className="mt-0.5 h-4 w-4 shrink-0"
                  strokeWidth={1.75}
                />
                <div>
                  <div className="font-semibold">
                    External data transfer gated
                  </div>
                  <p className="mt-0.5 text-[11px] opacity-90">
                    Raw secrets are excluded and redacted ({parsedPayload.excludedSecrets.join(", ")}).
                  </p>
                </div>
              </div>
            </div>

            {/* DATA PREVIEW Table */}
            <div>
              <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
                DATA PREVIEW
              </div>
              {parsedPayload.rows.length === 0 ? (
                <div className="rounded-lg border border-border-subtle bg-canvas p-3 text-[11px] text-muted">
                  No structured payload rows attached.
                </div>
              ) : (
                <div className="overflow-x-auto rounded-lg border border-border-subtle bg-canvas">
                  <table className="w-full border-collapse text-left text-[11px]">
                    <tbody className="divide-y divide-border-subtle">
                      {parsedPayload.rows.map((row, rowIdx) => (
                        <tr key={rowIdx}>
                          {row.map((cell, colIdx) => (
                            <td
                              key={colIdx}
                              className="px-2.5 py-1.5 font-mono text-primary"
                            >
                              {cell}
                            </td>
                          ))}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </div>
        )}
      </InspectorPanel>
    </div>
  );
}
