import { RefreshCw, Search, ShieldAlert } from "lucide-react";
import { Button, EmptyState, PolicyBadge, SkeletonRows, StatusPill, Tabs } from "../../../components/ui";
import { type RiskLevel } from "../../../types";
import { statusPillProps } from "../approvals";
import { type ApprovalsModel } from "../hooks/useApprovals";

export function ApprovalList({ model }: { model: ApprovalsModel }) {
  const {
    tab, setTab, riskFilter, setRiskFilter,
    search, setSearch, setSelectedId, loading,
    setFeedback, feedback, error, loadList,
    pendingCount, historyCount, filteredItems, activeItem, onOpenOverview,
  } = model;
  return (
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
          <Button
            onClick={() => void loadList()}
            disabled={loading}
            variant="refresh"
         >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.75}
            />
            Refresh
          </Button>
        </div>
      </div>

      {/* Tabs & Filters */}
      <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
        <Tabs
          items={["pending", "history"] as const}
          value={tab}
          variant="status"
          onChange={(id) => {
            setTab(id);
            setFeedback(null);
          }}
        >
          {(id) => (
            <>
              <span>{id === "pending" ? "Pending" : "History"}</span>
              <span
                className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] tabular-nums ${
                  id === "pending" && pendingCount > 0
                    ? "bg-amber-bg text-amber"
                    : "bg-surface text-muted"
                }`}
              >
                {id === "pending" ? pendingCount : historyCount}
              </span>
            </>
          )}
        </Tabs>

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

      {loading && filteredItems.length === 0 ? (
        <div className="mt-5">
          <SkeletonRows rows={4} />
        </div>
      ) : filteredItems.length === 0 ? (
        <div className="mt-5">
          <EmptyState
            icon={ShieldAlert}
            title={
              tab === "pending"
                ? "All clear — no approvals pending"
                : "No approval history yet"
            }
            description="External writes and high-impact actions pause here with a Data Preview before proceeding."
            action={
              onOpenOverview
                ? { label: "Back to Overview", onClick: onOpenOverview }
                : undefined
            }
          />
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
                          ? item.serverId === "worktree" ? "High Risk · Local Code Write" : "High Risk · External Write"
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
  );
}
