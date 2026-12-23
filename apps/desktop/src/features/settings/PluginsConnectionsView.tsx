import { RefreshCw } from "lucide-react";
import { CloudConnections } from "./components/CloudConnections";
import { ConnectionFilters } from "./components/ConnectionFilters";
import { GoogleOAuthModal } from "./components/GoogleOAuthModal";
import { GoogleWorkspaceCard } from "./components/GoogleWorkspaceCard";
import { LocalTools } from "./components/LocalTools";
import { ManageServerModal } from "./components/ManageServerModal";
import { SettingsPageHeader } from "./components/SettingsPrimitives";
import { usePluginsConnections } from "./hooks/usePluginsConnections";

export function PluginsConnectionsView() {
  const model = usePluginsConnections();
  const {
    loading,
    loadError,
    searchQuery,
    managingServer,
    draft,
    googleModalOpen,
    filteredServers,
    filteredComingLater,
    filteredLocalTools,
    noMatches,
    refreshServers,
  } = model;

  return (
    <div className="pb-6">
      <SettingsPageHeader
        title="Plugins & Connections"
        description="Cloud MCP connections and local tool capabilities."
        action={
          <button
            type="button"
            disabled={loading}
            onClick={() => void refreshServers()}
            aria-label="Refresh connections"
            title="Refresh connections"
            className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
          >
            <RefreshCw
              className={`h-4 w-4 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.75}
            />
          </button>
        }
      />

      <ConnectionFilters model={model} />

      {loadError && (
        <div
          role="alert"
          className="mb-5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 font-mono text-xs text-danger"
        >
          Failed to load MCP servers: {loadError}
        </div>
      )}

      <GoogleWorkspaceCard model={model} />

      {(filteredServers.length > 0 || filteredComingLater.length > 0) && (
        <CloudConnections model={model} />
      )}

      {filteredLocalTools.length > 0 && <LocalTools model={model} />}

      {noMatches && (
        <div className="border-t border-border-subtle py-10 text-center">
          <p className="text-[13.5px] font-medium text-primary">
            No plugins match &ldquo;{searchQuery}&rdquo;
          </p>
          <p className="mt-1 text-xs text-muted">
            Try switching tabs or clearing your search filter.
          </p>
        </div>
      )}

      {googleModalOpen && <GoogleOAuthModal model={model} />}

      {managingServer && draft && <ManageServerModal model={model} />}
    </div>
  );
}
