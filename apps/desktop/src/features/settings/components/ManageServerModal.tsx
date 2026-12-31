import { Activity, KeyRound, X } from "lucide-react";
import { Button, Select, SlideOverDrawer } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { type McpServerMode } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { isGoogleWorkspaceServer, serverModeLabel } from "../plugins";
import { PluginIcon } from "./pluginIcons";
import { StdioFields } from "./StdioFields";
import { ToolPermissions } from "./ToolPermissions";

export function ManageServerModal({ model }: { model: PluginsConnectionsModel }) {
  const {
    testingId,
    testResults,
    creatingServer,
    setCreatingServer,
    setManagingServer,
    managingServer,
    setDraft,
    draft,
    saving,
    googleAuth,
    setGoogleModalOpen,
    handleTestConnection,
    handleSaveDraft,
  } = model;
  if ((!managingServer && !creatingServer) || !draft) return null;

  const isEditing = Boolean(managingServer) && !creatingServer;
  const isGoogle = managingServer
    ? isGoogleWorkspaceServer(managingServer.id)
    : false;
  const availableModes: (McpServerMode | "off")[] = isGoogle
    ? ["live_native", "stdio", "mock", "off"]
    : ["stdio", "mock", "off"];
  const modeSelectValue: McpServerMode | "off" = draft.enabled
    ? draft.mode
    : "off";
  const testRes = managingServer ? testResults[managingServer.id] : undefined;

  function closeDrawer() {
    setCreatingServer(false);
    setManagingServer(null);
    setDraft(null);
  }

  return (
    <SlideOverDrawer
      label={isEditing ? `Manage ${managingServer!.label}` : "Add MCP server"}
      width={460}
      animated
      onRequestClose={closeDrawer}
    >
      <div className="flex items-center justify-between gap-3 border-b border-border-subtle px-5 py-4">
        <div className="flex min-w-0 items-center gap-3">
          <PluginIcon
            id={isEditing ? managingServer!.id : "custom"}
            size="sm"
          />
          <div className="min-w-0">
            <h3 className="truncate text-[15px] font-semibold text-primary">
              {isEditing ? managingServer!.label : "Add MCP server"}
            </h3>
            <p className="mt-0.5 truncate font-mono text-[11px] text-muted">
              {isEditing ? managingServer!.id : "Local stdio MCP connector"}
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={closeDrawer}
          className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
          aria-label="Close drawer"
        >
          <X className="h-4 w-4" strokeWidth={1.75} />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-5 py-2">
        {!isEditing && (
          <div className="space-y-3 border-b border-border-subtle py-4">
            <div>
              <label
                htmlFor="mcp-new-server-id"
                className="block text-xs text-secondary"
              >
                Server ID
              </label>
              <input
                id="mcp-new-server-id"
                type="text"
                value={draft.serverId}
                onChange={(e) => setDraft({ ...draft, serverId: e.target.value })}
                placeholder="e.g. filesystem-notes"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </div>
            <div>
              <label
                htmlFor="mcp-new-server-label"
                className="block text-xs text-secondary"
              >
                Display name
              </label>
              <input
                id="mcp-new-server-label"
                type="text"
                value={draft.label}
                onChange={(e) => setDraft({ ...draft, label: e.target.value })}
                placeholder="e.g. Notes MCP"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </div>
            <div>
              <label
                htmlFor="mcp-new-server-desc"
                className="block text-xs text-secondary"
              >
                Description
              </label>
              <input
                id="mcp-new-server-desc"
                type="text"
                value={draft.description}
                onChange={(e) =>
                  setDraft({ ...draft, description: e.target.value })
                }
                placeholder="What tools this server exposes"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </div>
          </div>
        )}

        <div className="divide-y divide-border-subtle">
          <div className="flex items-center justify-between gap-4 py-3.5">
            <div className="min-w-0">
              <div className="text-[13.5px] font-medium text-primary">
                Connection mode
              </div>
              <div className="mt-0.5 text-xs text-muted">
                {isGoogle
                  ? "Live OAuth, local stdio, offline mock, or off"
                  : "Local stdio, offline mock, or off"}
              </div>
            </div>
            <Select
              ariaLabel="Connection mode"
              size="sm"
              align="right"
              className="w-[180px]"
              value={modeSelectValue}
              onChange={(val) => {
                if (val === "off") {
                  setDraft({ ...draft, enabled: false });
                } else {
                  const mode = val as McpServerMode;
                  setDraft({
                    ...draft,
                    enabled: true,
                    mode,
                    synthetic: mode === "mock",
                  });
                }
              }}
              options={availableModes.map((m) => ({
                value: m,
                label: m === "off" ? "Off (Disabled)" : serverModeLabel(m),
                dot: m === "off" ? "muted" : m === "mock" ? "amber" : "mint",
              }))}
            />
          </div>

          {draft.enabled && draft.mode === "live_native" && (
            <div className="flex items-center justify-between gap-3 py-3.5">
              <div className="min-w-0">
                <div className="text-[13px] font-medium text-primary">
                  Google OAuth session
                </div>
                <p className="mt-0.5 truncate text-xs text-muted">
                  {googleAuth.reauthRequired
                    ? "Re-authentication required before live calls can run."
                    : googleAuth.connected
                      ? `Connected · ${googleAuth.accountEmail ?? "Google account"}`
                      : "Connect your Google account via PKCE loopback."}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setGoogleModalOpen(true)}
                className={`inline-flex shrink-0 items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs font-medium transition-colors ${
                  googleAuth.reauthRequired
                    ? "bg-amber text-amber-text hover:opacity-90"
                    : "border border-border-subtle text-secondary hover:border-border-strong hover:text-primary"
                }`}
              >
                <KeyRound className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>
                  {googleAuth.reauthRequired
                    ? "Re-auth"
                    : googleAuth.connected
                      ? "Manage"
                      : "Connect"}
                </span>
              </button>
            </div>
          )}
        </div>

        {draft.enabled && draft.mode === "stdio" && (
          <div className="mt-3 border-t border-border-subtle pt-4">
            <StdioFields model={model} />
          </div>
        )}

        <div className="mt-4 border-t border-border-subtle pt-4 pb-2">
          <ToolPermissions model={model} />
        </div>

        {testRes && (
          <div
            role="status"
            className={`mt-2 rounded-lg border px-3 py-2 font-mono text-[11px] ${
              testRes.ok
                ? "border-mint/30 bg-mint-bg text-mint"
                : "border-danger/30 bg-danger-bg text-danger"
            }`}
          >
            {collapseEmbeddedHomePaths(testRes.message)}
            {testRes.toolCount > 0 ? ` · ${testRes.toolCount} tools` : ""}
            {testRes.latencyMs > 0 ? ` · ${testRes.latencyMs}ms` : ""}
          </div>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle px-5 py-3.5">
        <div>
          {isEditing && (
            <Button
              onClick={() => void handleTestConnection(managingServer!.id)}
              disabled={testingId === managingServer!.id}
              variant="secondary"
            >
              <Activity className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>
                {testingId === managingServer!.id
                  ? "Testing…"
                  : "Test connection"}
              </span>
            </Button>
          )}
        </div>

        <div className="flex items-center gap-2">
          <Button variant="ghost" onClick={closeDrawer}>
            {isEditing ? "Close" : "Cancel"}
          </Button>
          <Button
            variant="primarySmall"
            onClick={() => void handleSaveDraft()}
            disabled={saving || (!isEditing && !draft.serverId.trim())}
          >
            {saving
              ? "Saving…"
              : isEditing
                ? "Save changes"
                : "Add server"}
          </Button>
        </div>
      </div>
    </SlideOverDrawer>
  );
}
