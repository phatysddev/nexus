import { MoreHorizontal, Plus } from "lucide-react";
import { StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { type McpServerSummary } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { honestServerStatus } from "../plugins";
import { GoogleWorkspaceStatusBar } from "./GoogleWorkspaceStatusBar";
import { PluginIcon } from "./pluginIcons";

function PluginTile({
  server,
  model,
}: {
  server: McpServerSummary;
  model: PluginsConnectionsModel;
}) {
  const { googleAuth, testResults, openManageModal } = model;
  const status = honestServerStatus(server, googleAuth);
  const testRes = testResults[server.id];
  const isConfigured =
    status.live || server.mode === "mock" || status.label === "Re-auth required";
  const description = server.description || `MCP server (${server.id})`;

  let inlineStatus = null;
  if (status.tone === "mint") {
    inlineStatus = (
      <span className="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium text-mint">
        <StatusDot tone="mint" />
        <span>{status.label}</span>
      </span>
    );
  } else if (status.tone === "amber") {
    inlineStatus = (
      <span className="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium text-amber">
        <StatusDot tone="amber" />
        <span>
          {status.label === "Re-auth required" ? "Re-auth" : status.label}
        </span>
      </span>
    );
  } else if (status.label === "Disabled") {
    inlineStatus = (
      <span className="inline-flex shrink-0 items-center gap-1 text-[11px] text-muted">
        <span
          aria-hidden="true"
          className="size-1.5 rounded-full border border-muted"
        />
        <span>Off</span>
      </span>
    );
  }

  return (
    <div className="group flex items-center gap-3.5 rounded-xl border border-transparent px-3 py-3 transition-colors hover:border-border-subtle hover:bg-surface">
      <button
        type="button"
        onClick={() => void openManageModal(server)}
        aria-label={`${server.label} — ${status.label}. Click to configure.`}
        className="flex min-w-0 flex-1 cursor-pointer items-center gap-3.5 rounded-lg text-left focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
      >
        <PluginIcon id={server.id} />
        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 items-center gap-2">
            <span className="truncate text-[14px] font-medium text-primary">
              {server.label}
            </span>
            {inlineStatus}
          </div>
          <p
            title={description}
            className="mt-0.5 truncate text-[12.5px] text-muted"
          >
            {description}
          </p>
          {testRes && (
            <p
              role="status"
              className={`mt-0.5 truncate font-mono text-[10.5px] tabular-nums ${
                testRes.ok ? "text-mint" : "text-danger"
              }`}
            >
              {testRes.ok
                ? `${testRes.toolCount} tools · ${testRes.latencyMs}ms`
                : collapseEmbeddedHomePaths(testRes.message)}
            </p>
          )}
        </div>
      </button>

      <button
        type="button"
        onClick={() => void openManageModal(server)}
        aria-label={
          isConfigured ? `Manage ${server.label}` : `Configure ${server.label}`
        }
        title={isConfigured ? `Manage ${server.label}` : `Connect ${server.label}`}
        className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-muted transition-colors hover:bg-surface-elevated hover:text-primary group-hover:text-secondary focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
      >
        {isConfigured ? (
          <MoreHorizontal className="h-4 w-4" strokeWidth={1.75} />
        ) : (
          <Plus className="h-4 w-4" strokeWidth={1.75} />
        )}
      </button>
    </div>
  );
}

export function PluginsDirectory({ model }: { model: PluginsConnectionsModel }) {
  const {
    googleServers,
    customServers,
    statusFilter,
    normalizedQuery,
    openCreateServerModal,
  } = model;

  const showAddTile = !normalizedQuery && statusFilter !== "connected";
  const showCustomSection = customServers.length > 0 || showAddTile;

  return (
    <div className="space-y-8">
      {googleServers.length > 0 && (
        <section aria-label="Google Workspace">
          <GoogleWorkspaceStatusBar model={model} />
          <div className="grid grid-cols-1 gap-x-8 gap-y-2 md:grid-cols-2">
            {googleServers.map((server) => (
              <PluginTile key={server.id} server={server} model={model} />
            ))}
          </div>
        </section>
      )}

      {showCustomSection && (
        <section aria-label="Custom MCP Servers">
          <div className="mb-2.5 flex items-center justify-between border-b border-border-subtle/70 pb-2">
            <h2 className="text-xs font-medium text-muted">
              Custom MCP Servers
            </h2>
            {customServers.length > 0 && (
              <span className="font-mono text-[11px] tabular-nums text-muted">
                {customServers.length}
              </span>
            )}
          </div>

          <div className="grid grid-cols-1 gap-x-8 gap-y-2 md:grid-cols-2">
            {customServers.map((server) => (
              <PluginTile key={server.id} server={server} model={model} />
            ))}

            {showAddTile && (
              <button
                type="button"
                onClick={openCreateServerModal}
                className="group flex items-center gap-3.5 rounded-xl border border-dashed border-border-subtle px-3 py-3 text-left transition-colors hover:border-border-strong hover:bg-surface focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
              >
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-border-subtle bg-surface-recessed text-muted transition-colors group-hover:text-primary">
                  <Plus className="h-4 w-4" strokeWidth={1.75} />
                </div>
                <div className="min-w-0 flex-1">
                  <span className="block truncate text-[13.5px] font-medium text-secondary transition-colors group-hover:text-primary">
                    Connect custom MCP server
                  </span>
                  <span className="mt-0.5 block truncate text-[12px] text-muted">
                    Add a local stdio MCP server command
                  </span>
                </div>
              </button>
            )}
          </div>
        </section>
      )}
    </div>
  );
}
