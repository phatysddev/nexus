import { Activity, KeyRound, Settings2 } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { type McpServerMode } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import {
  isGoogleWorkspaceServer,
  serverModeLabel,
  serverStatusBadge,
} from "../plugins";
import { cloudIcon } from "./pluginIcons";

export function CloudConnections({ model }: { model: PluginsConnectionsModel }) {
  const {
    testingId,
    switchingModeId,
    testResults,
    googleAuth,
    handleTestConnection,
    handleSetPluginMode,
    handleStartGoogleOAuth,
    setGoogleModalOpen,
    openManageModal,
    filteredServers,
    filteredComingLater,
  } = model;
  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between">
        <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          CLOUD CONNECTIONS
        </h2>
        <span className="text-[11px] text-muted">
          Google OAuth live, stdio &amp; offline mock connectors
        </span>
      </div>

      <div className="space-y-2.5">
        {filteredServers.map((server) => {
          const Icon = cloudIcon(server.id);
          const status = serverStatusBadge(server.status);
          const testRes = testResults[server.id];
          const isTesting = testingId === server.id;
          const isGoogle = isGoogleWorkspaceServer(server.id);
          const isLiveGoogle = isGoogle && server.mode === "live_native";
          const needsReauth =
            isLiveGoogle &&
            (server.status === "reauth_required" || googleAuth.reauthRequired);

          return (
            <div
              key={server.id}
              className="rounded-xl border border-border-subtle bg-surface p-4 transition-colors hover:border-border-strong"
            >
              <div className="flex flex-wrap items-start justify-between gap-4">
                <div className="flex min-w-0 flex-1 items-start gap-3">
                  <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-mint">
                    <Icon className="h-4 w-4" strokeWidth={1.75} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium text-primary">
                        {server.label}
                      </span>
                      <StatusPill
                        tone={status.tone}
                        dot
                        label={
                          isLiveGoogle &&
                          server.status === "connected" &&
                          googleAuth.accountEmail
                            ? `Connected · ${googleAuth.accountEmail}`
                            : status.label
                        }
                      />
                      <StatusPill
                        tone={server.mode === "live_native" ? "mint" : "neutral"}
                        label={serverModeLabel(server.mode)}
                      />
                      {testRes && (
                        <StatusPill
                          tone={testRes.ok ? "mint" : "danger"}
                          label={
                            testRes.ok
                              ? `${testRes.toolCount} tools · ${testRes.latencyMs}ms`
                              : "Test failed"
                          }
                        />
                      )}
                    </div>
                    <p className="mt-1 text-[13px] text-secondary">
                      {server.description || `MCP server (${server.id})`}
                    </p>

                    {/* Permission summary & quick mode selector */}
                    <div className="mt-2.5 flex flex-wrap items-center gap-2">
                      <span className="text-[11px] font-medium text-muted">
                        Permissions:
                      </span>
                      <span className="inline-flex items-center gap-1 rounded-full bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
                        {server.permissionSummary.allow} Allowed
                      </span>
                      <span className="inline-flex items-center gap-1 rounded-full bg-amber-bg px-2 py-0.5 text-[11px] font-medium text-amber">
                        {server.permissionSummary.ask} Ask
                      </span>
                      <span className="inline-flex items-center gap-1 rounded-full bg-danger-bg px-2 py-0.5 text-[11px] font-medium text-danger">
                        {server.permissionSummary.deny} Denied
                      </span>
                      {server.mode === "stdio" && server.command && (
                        <span className="truncate font-mono text-[11px] text-muted">
                          {server.command} {server.args.join(" ")}
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                <div className="flex shrink-0 flex-wrap items-center gap-2">
                  {isGoogle && (
                    <select
                      aria-label={`${server.label} mode`}
                      value={server.mode}
                      disabled={switchingModeId === server.id}
                      onChange={(e) =>
                        void handleSetPluginMode(
                          server.id,
                          e.target.value as McpServerMode,
                        )
                      }
                      className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none disabled:opacity-50"
                    >
                      <option value="live_native">Live (Google OAuth)</option>
                      <option value="stdio">Custom MCP (stdio)</option>
                      <option value="mock">Mock (Offline Test)</option>
                    </select>
                  )}

                  {needsReauth && (
                    <button
                      type="button"
                      onClick={() => {
                        if (googleAuth.clientId) {
                          void handleStartGoogleOAuth(googleAuth.clientId, "");
                        } else {
                          setGoogleModalOpen(true);
                        }
                      }}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-amber px-2.5 py-1.5 text-xs font-semibold text-amber-text transition-opacity hover:opacity-90"
                    >
                      <KeyRound className="h-3.5 w-3.5" strokeWidth={1.75} />
                      <span>Re-authenticate</span>
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={() => void handleTestConnection(server.id)}
                    disabled={isTesting}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
                  >
                    <Activity
                      className="h-3.5 w-3.5 text-mint"
                      strokeWidth={1.75}
                    />
                    <span>
                      {isTesting ? "Testing…" : "Test connection"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void openManageModal(server)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface-elevated px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint"
                  >
                    <Settings2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                    <span>{server.status === "connected" ? "Manage" : "Connect"}</span>
                  </button>
                </div>
              </div>

              {testRes && (
                <div
                  className={`mt-3 rounded-lg border px-3 py-2 font-mono text-[11px] ${
                    testRes.ok
                      ? "border-mint/30 bg-mint-bg text-mint"
                      : "border-danger/30 bg-danger-bg text-danger"
                  }`}
                >
                  {testRes.message}
                  {testRes.serverInfo ? ` · ${testRes.serverInfo}` : ""}
                  {testRes.protocolVersion
                    ? ` · MCP ${testRes.protocolVersion}`
                    : ""}
                </div>
              )}
            </div>
          );
        })}

        {filteredComingLater.map((item) => {
          const Icon = cloudIcon(item.id);
          return (
            <div
              key={item.id}
              className="rounded-xl border border-border-subtle bg-surface/60 p-4 opacity-80"
            >
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="flex min-w-0 flex-1 items-start gap-3">
                  <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-muted">
                    <Icon className="h-4 w-4" strokeWidth={1.75} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium text-primary">
                        {item.label}
                      </span>
                      <StatusPill tone="neutral" label="Coming later" />
                    </div>
                    <p className="mt-1 text-[13px] text-secondary">
                      {item.description}
                    </p>
                  </div>
                </div>

                <button
                  type="button"
                  disabled
                  className="inline-flex cursor-not-allowed items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs font-medium text-muted opacity-60"
                >
                  Coming later
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
