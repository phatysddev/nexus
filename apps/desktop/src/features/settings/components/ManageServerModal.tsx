import { Activity, KeyRound, X } from "lucide-react";
import { Button, Select, SlideOverDrawer, Switch } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { type McpServerMode } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { isGoogleWorkspaceServer, serverModeLabel } from "../plugins";
import { StdioFields } from "./StdioFields";
import { ToolPermissions } from "./ToolPermissions";

export function ManageServerModal({ model }: { model: PluginsConnectionsModel }) {
  const {
    testingId,
    testResults,
    setManagingServer,
    managingServer,
    setDraft,
    draft,
    saving,
    saveMessage,
    googleAuth,
    setGoogleModalOpen,
    handleTestConnection,
    handleSaveDraft,
  } = model;
  if (!managingServer || !draft) return null;

  const isGoogle = isGoogleWorkspaceServer(managingServer.id);
  const availableModes: McpServerMode[] = isGoogle
    ? ["live_native", "stdio", "mock"]
    : ["stdio", "mock"];
  const testRes = testResults[managingServer.id];

  function closeDrawer() {
    setManagingServer(null);
    setDraft(null);
  }

  return (
    <SlideOverDrawer
      label={`Manage ${managingServer.label}`}
      width={460}
      animated
      onRequestClose={closeDrawer}
    >
      <div className="flex items-start justify-between gap-3 border-b border-border-subtle px-5 py-4">
        <div className="min-w-0">
          <h3 className="truncate text-[15px] font-semibold text-primary">
            {managingServer.label}
          </h3>
          <p className="mt-0.5 font-mono text-[11px] text-muted">
            {managingServer.id}
          </p>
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
        <div className="divide-y divide-border-subtle">
          <div className="flex items-center justify-between gap-4 py-3.5">
            <div className="min-w-0">
              <div className="text-[13.5px] font-medium text-primary">Enabled</div>
              <div className="mt-0.5 text-xs text-muted">
                Allow agents to access this connection
              </div>
            </div>
            <Switch
              checked={draft.enabled}
              label="Enabled"
              hideLabel
              onChange={(enabled) => setDraft({ ...draft, enabled })}
            />
          </div>

          <div className="flex items-center justify-between gap-4 py-3.5">
            <div className="min-w-0">
              <div className="text-[13.5px] font-medium text-primary">
                Transport mode
              </div>
              <div className="mt-0.5 text-xs text-muted">
                Choose live OAuth, local stdio, or offline mock
              </div>
            </div>
            <Select
              ariaLabel="Transport mode"
              size="sm"
              align="right"
              className="w-[180px]"
              value={draft.mode}
              onChange={(val) => {
                const mode = val as McpServerMode;
                setDraft({ ...draft, mode, synthetic: mode === "mock" });
              }}
              options={availableModes.map((m) => ({
                value: m,
                label: serverModeLabel(m),
                dot: m === "mock" ? "amber" : "mint",
              }))}
            />
          </div>

          {draft.mode === "live_native" && (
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

        {draft.mode === "stdio" && (
          <div className="mt-4 border-t border-border-subtle pt-4">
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

        {saveMessage && (
          <div
            role="status"
            className={`mt-2 rounded-lg border px-3 py-2 font-mono text-[11px] ${
              saveMessage.startsWith("Error")
                ? "border-danger/30 bg-danger-bg text-danger"
                : "border-mint/30 bg-mint-bg text-mint"
            }`}
          >
            {collapseEmbeddedHomePaths(saveMessage)}
          </div>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle px-5 py-3.5">
        <Button
          onClick={() => void handleTestConnection(managingServer.id)}
          disabled={testingId === managingServer.id}
          variant="secondary"
        >
          <Activity className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>
            {testingId === managingServer.id ? "Testing…" : "Test connection"}
          </span>
        </Button>

        <div className="flex items-center gap-2">
          <Button variant="ghost" onClick={closeDrawer}>
            Close
          </Button>
          <Button
            variant="primarySmall"
            onClick={() => void handleSaveDraft()}
            disabled={saving}
          >
            {saving ? "Saving…" : "Save changes"}
          </Button>
        </div>
      </div>
    </SlideOverDrawer>
  );
}
