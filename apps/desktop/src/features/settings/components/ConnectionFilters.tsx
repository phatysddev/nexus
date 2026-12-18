import { RefreshCw, Search } from "lucide-react";
import { Button } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

export function ConnectionFilters({ model }: { model: PluginsConnectionsModel }) {
  const {
    loading, activeTab, setActiveTab, searchQuery,
    setSearchQuery, refreshServers, tabCounts,
  } = model;
  return (
    <div className="flex flex-wrap items-center justify-between gap-3">
      <div
        className="inline-flex items-center rounded-lg border border-border-subtle bg-surface p-1"
        role="tablist"
        aria-label="Plugin filters"
      >
        {(
          [
            ["all", "All Plugins", tabCounts.all],
            ["connected", "Connected", tabCounts.connected],
            ["available", "Available", tabCounts.available],
          ] as const
        ).map(([id, label, count]) => {
          const active = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setActiveTab(id)}
              className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                active
                  ? "bg-mint-bg text-mint"
                  : "text-secondary hover:text-primary"
              }`}
            >
              <span>{label}</span>
              <span
                className={`rounded-full px-1.5 py-0.2 text-[10px] font-mono ${
                  active
                    ? "bg-mint/20 text-mint"
                    : "bg-surface-elevated text-muted"
                }`}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      <div className="flex flex-1 items-center justify-end gap-2 sm:flex-initial">
        <div className="relative w-full sm:w-64">
          <Search
            className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-muted"
            strokeWidth={1.75}
          />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search plugins or tools..."
            className="w-full rounded-lg border border-border-subtle bg-surface py-1.5 pr-3 pl-8 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
          />
        </div>
        <Button
          onClick={() => void refreshServers()}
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
  );
}
