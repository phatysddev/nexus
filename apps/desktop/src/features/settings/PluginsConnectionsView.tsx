import { CloudConnections } from "./components/CloudConnections";
import { ConnectionFilters } from "./components/ConnectionFilters";
import { GoogleOAuthModal } from "./components/GoogleOAuthModal";
import { GoogleWorkspaceCard } from "./components/GoogleWorkspaceCard";
import { LocalTools } from "./components/LocalTools";
import { ManageServerModal } from "./components/ManageServerModal";
import { usePluginsConnections } from "./hooks/usePluginsConnections";

export function PluginsConnectionsView() {
  const model = usePluginsConnections();
  const {
    loadError, searchQuery, managingServer, draft, googleModalOpen,
    filteredServers, filteredComingLater, filteredLocalTools, noMatches,
  } = model;

  return (
    <div className="space-y-5">
      {/* Tabs + Search + Refresh */}
      <ConnectionFilters model={model} />

      {loadError && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 font-mono text-xs text-danger">
          Failed to load MCP servers: {loadError}
        </div>
      )}

      {/* Google Workspace OAuth 2.0 PKCE Card */}
      <GoogleWorkspaceCard model={model} />

      {/* CLOUD CONNECTIONS */}
      {(filteredServers.length > 0 || filteredComingLater.length > 0) && (
        <CloudConnections model={model} />
      )}

      {/* LOCAL TOOLS */}
      {filteredLocalTools.length > 0 && (
        <LocalTools model={model} />
      )}

      {noMatches && (
        <div className="rounded-xl border border-border-subtle bg-surface p-8 text-center">
          <p className="text-sm font-medium text-primary">
            No plugins match "{searchQuery}"
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            Try switching tabs or clearing your search filter.
          </p>
        </div>
      )}

      {/* Google Workspace OAuth Modal */}
      {googleModalOpen && <GoogleOAuthModal model={model} />}

      {/* Manage MCP Server Modal */}
      {managingServer && draft && (
        <ManageServerModal model={model} />
      )}
    </div>
  );
}
