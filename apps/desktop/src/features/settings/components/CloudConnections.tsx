import { ChevronRight } from "lucide-react";
import { Select, StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { type McpServerMode } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import {
  honestServerStatus,
  isGoogleWorkspaceServer,
  summarizePermissions,
} from "../plugins";
import { cloudIcon } from "./pluginIcons";
import { SettingsGroup } from "./SettingsPrimitives";

export function CloudConnections({ model }: { model: PluginsConnectionsModel }) {
  const {
    switchingModeId,
    testResults,
    googleAuth,
    handleToggleServerModeOrOff,
    handleStartGoogleOAuth,
    setGoogleModalOpen,
    openManageModal,
    filteredServers,
    filteredComingLater,
  } = model;

  return (
    <SettingsGroup title="Cloud connections" className="mt-6">
      {filteredServers.map((server) => {
        const Icon = cloudIcon(server.id);
        const status = honestServerStatus(server, googleAuth);
        const testRes = testResults[server.id];
        const isGoogle = isGoogleWorkspaceServer(server.id);
        const isLiveGoogle = isGoogle && server.mode === "live_native";
        const needsReauth =
          server.enabled &&
          isLiveGoogle &&
          (server.status === "reauth_required" || googleAuth.reauthRequired);
        const selectValue = server.enabled ? server.mode : "off";
        const modeOptions = [
          ...(isGoogle
            ? [{ value: "live_native", label: "Live OAuth", dot: "mint" as const }]
            : []),
          { value: "stdio", label: "Stdio", dot: "mint" as const },
          { value: "mock", label: "Mock", dot: "amber" as const },
          { value: "off", label: "Off", dot: "muted" as const },
        ];

        const descriptionText = server.description || `MCP server (${server.id})`;
        const summaryLine = `${descriptionText} · ${summarizePermissions(server.permissionSummary)}`;

        return (
          <div key={server.id} className="py-3.5">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div className="flex min-w-0 flex-1 items-start gap-3">
                <Icon
                  className="mt-0.5 h-4 w-4 shrink-0 text-muted"
                  strokeWidth={1.75}
                />
                <div className="min-w-0 flex-1">
                  <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                    <span className="truncate text-[13.5px] font-medium text-primary">
                      {server.label}
                    </span>
                    <span
                      className={`inline-flex shrink-0 items-center gap-1.5 text-xs ${
                        status.tone === "mint"
                          ? "text-mint"
                          : status.tone === "amber"
                            ? "text-amber"
                            : "text-muted"
                      }`}
                    >
                      {status.hollow ? (
                        <span
                          aria-hidden="true"
                          className="size-1.5 rounded-full border border-muted"
                        />
                      ) : (
                        <StatusDot tone={status.tone} />
                      )}
                      <span>{status.label}</span>
                    </span>
                  </div>
                  <p className="mt-0.5 truncate text-xs tabular-nums text-muted">
                    {summaryLine}
                  </p>
                  {testRes && (
                    <p
                      role="status"
                      className={`mt-1 truncate font-mono text-[11px] tabular-nums ${
                        testRes.ok ? "text-mint" : "text-danger"
                      }`}
                    >
                      {testRes.ok
                        ? `${testRes.toolCount} tools · ${testRes.latencyMs}ms`
                        : collapseEmbeddedHomePaths(testRes.message)}
                    </p>
                  )}
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-2">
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
                    className="rounded-md px-2 py-1 text-xs font-medium text-amber transition-colors hover:bg-amber-bg"
                  >
                    Re-auth
                  </button>
                )}

                <Select
                  ariaLabel={`${server.label} mode`}
                  size="sm"
                  align="right"
                  value={selectValue}
                  disabled={switchingModeId === server.id}
                  onChange={(val) =>
                    void handleToggleServerModeOrOff(
                      server,
                      val as McpServerMode | "off",
                    )
                  }
                  options={modeOptions}
                  className="w-[126px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
                />

                <button
                  type="button"
                  onClick={() => void openManageModal(server)}
                  className="inline-flex items-center gap-1 rounded-md px-1.5 py-1 text-xs text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
                >
                  <span>Manage</span>
                  <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
                </button>
              </div>
            </div>
          </div>
        );
      })}

      {filteredComingLater.map((item) => {
        const Icon = cloudIcon(item.id);
        return (
          <div key={item.id} className="flex items-center justify-between gap-4 py-3.5 opacity-65">
            <div className="flex min-w-0 flex-1 items-start gap-3">
              <Icon className="mt-0.5 h-4 w-4 shrink-0 text-muted" strokeWidth={1.75} />
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate text-[13.5px] font-medium text-primary">
                    {item.label}
                  </span>
                  <span className="text-xs text-muted">Coming later</span>
                </div>
                <p className="mt-0.5 truncate text-xs text-muted">
                  {item.description}
                </p>
              </div>
            </div>
          </div>
        );
      })}
    </SettingsGroup>
  );
}
