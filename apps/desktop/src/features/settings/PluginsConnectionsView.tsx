import { GoogleOAuthModal } from "./components/GoogleOAuthModal";
import { LocalTools } from "./components/LocalTools";
import { ManageServerModal } from "./components/ManageServerModal";
import { PluginsDirectory } from "./components/PluginsDirectory";
import { PluginsHeader } from "./components/PluginsHeader";
import { usePluginsConnections } from "./hooks/usePluginsConnections";

export function PluginsConnectionsView() {
  const model = usePluginsConnections();
  const {
    loadError,
    directoryTab,
    setDirectoryTab,
    statusFilter,
    setStatusFilter,
    searchQuery,
    setSearchQuery,
    normalizedQuery,
    directoryCounts,
    googleModalOpen,
    managingServer,
    creatingServer,
    draft,
  } = model;

  const isFiltered = statusFilter !== "all" || Boolean(normalizedQuery);
  const pluginsEmpty = directoryTab === "plugins" && directoryCounts.plugins === 0;
  const localEmpty = directoryTab === "local" && directoryCounts.local === 0;
  const showEmpty = isFiltered && (pluginsEmpty || localEmpty);
  const otherTab = directoryTab === "plugins" ? "local" : "plugins";
  const otherTabLabel = otherTab === "local" ? "Local Tools" : "Plugins";
  const otherTabCount = directoryCounts[otherTab];

  return (
    <div className="mx-auto max-w-[860px] pb-6">
      <PluginsHeader model={model} />

      {loadError && (
        <div
          role="alert"
          className="mb-5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 font-mono text-xs text-danger"
        >
          Failed to load MCP servers: {loadError}
        </div>
      )}

      {directoryTab === "plugins" && !pluginsEmpty && (
        <PluginsDirectory model={model} />
      )}

      {directoryTab === "local" && !localEmpty && <LocalTools model={model} />}

      {showEmpty && (
        <div className="border-t border-border-subtle py-12 text-center">
          <p className="text-[13.5px] font-medium text-primary">
            {normalizedQuery
              ? `No ${directoryTab === "plugins" ? "plugins" : "local tools"} match “${searchQuery.trim()}”`
              : `No ${statusFilter} ${directoryTab === "plugins" ? "plugins" : "local tools"}`}
          </p>
          <p className="mt-1 text-xs text-muted">
            {otherTabCount > 0
              ? `${otherTabCount} matching ${otherTabCount === 1 ? "item" : "items"} found in ${otherTabLabel}.`
              : "Try clearing your search or changing the status filter."}
          </p>
          <div className="mt-4 flex items-center justify-center gap-2">
            {otherTabCount > 0 && (
              <button
                type="button"
                onClick={() => setDirectoryTab(otherTab)}
                className="rounded-full border border-border-strong bg-surface-elevated px-3.5 py-1.5 text-xs font-medium text-primary transition-colors hover:border-mint/50"
              >
                View {otherTabCount} {otherTabCount === 1 ? "match" : "matches"} in{" "}
                {otherTabLabel}
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setSearchQuery("");
                setStatusFilter("all");
              }}
              className="rounded-full px-3 py-1.5 text-xs font-medium text-muted transition-colors hover:bg-surface hover:text-primary"
            >
              Clear filter
            </button>
          </div>
        </div>
      )}

      {googleModalOpen && <GoogleOAuthModal model={model} />}

      {(managingServer || creatingServer) && draft && (
        <ManageServerModal model={model} />
      )}
    </div>
  );
}
