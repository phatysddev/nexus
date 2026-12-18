import { Activity, Copy, RefreshCw } from "lucide-react";
import { Button, Card, StatusPill, ToggleSwitch } from "../../components/ui";
import { AdapterHealthCard } from "./components/AdapterHealthCard";
import { RuntimeLogsCard } from "./components/RuntimeLogsCard";
import { useRuntimeDiagnostics } from "./hooks/useRuntimeDiagnostics";

function formatUptime(secs: number): string {
  const hrs = Math.floor(secs / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  const rem = secs % 60;
  return hrs > 0 ? `${hrs}h ${mins}m` : mins > 0 ? `${mins}m ${rem}s` : `${rem}s`;
}

export function RuntimeView() {
  const {
    status,
    logs,
    logFilter,
    setLogFilter,
    adapterHealth,
    checkingAdapters,
    saving,
    restarting,
    copiedToken,
    copiedLogs,
    error,
    refreshStatusAndLogs,
    checkAdapters,
    saveRuntimeConfig,
    handleRestartBridge,
    handleCopyToken,
    handleCopyLogs,
  } = useRuntimeDiagnostics();

  const cfg = status?.config ?? {
    errorBodyLimit: 500,
    startAtLogin: false,
    continueInTray: true,
    maxConcurrentRuns: 2,
    bridgeEnabled: true,
    bridgePort: 0,
  };

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}

      <Card variant="form">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Activity className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <div>
              <h2 className="text-sm font-medium text-primary">
                Local Rust Runtime &amp; Axum Bridge
              </h2>
              <p className="text-xs text-secondary">
                Bound strictly to 127.0.0.1 with a per-session bearer token.
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <StatusPill
              tone={status?.running ? "mint" : "neutral"}
              label={status?.running ? "Running" : "Starting"}
            />
            <Button
              variant="secondary"
              disabled={restarting}
              onClick={() => void handleRestartBridge()}
            >
              <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{restarting ? "Restarting…" : "Restart bridge"}</span>
            </Button>
          </div>
        </div>

        <dl className="grid grid-cols-1 gap-3 rounded-xl border border-border-subtle bg-canvas p-4 text-xs sm:grid-cols-3">
          <div>
            <dt className="text-muted">Uptime / Active Tasks</dt>
            <dd className="mt-1 font-mono text-primary">
              {formatUptime(status?.uptimeSecs ?? 0)} ·{" "}
              {status?.activeTasks ?? 0} running
            </dd>
          </div>
          <div>
            <dt className="text-muted">Local Bridge Address</dt>
            <dd className="mt-1 font-mono text-mint">
              {status?.bridgeAddr ? `http://${status.bridgeAddr}` : "Disabled"}
            </dd>
          </div>
          <div>
            <dt className="text-muted">Session Bearer Token</dt>
            <dd className="mt-1 flex items-center gap-2">
              <span className="font-mono text-secondary">
                {status?.maskedBridgeToken ?? "—"}
              </span>
              {status?.bridgeToken && (
                <Button variant="compact" onClick={() => void handleCopyToken()}>
                  <Copy className="h-3 w-3" strokeWidth={1.75} />
                  <span>{copiedToken ? "Copied" : "Copy"}</span>
                </Button>
              )}
            </dd>
          </div>
        </dl>
      </Card>

      <Card variant="form">
        <h2 className="text-sm font-medium text-primary">
          Daemon &amp; Concurrency Behavior
        </h2>
        <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
          <div className="flex items-center justify-between gap-4">
            <div>
              <div className="text-xs font-medium text-primary">
                Start at login
              </div>
              <div className="text-[11px] text-muted">
                Launch NEXUS automatically via OS autostart when you sign in.
              </div>
            </div>
            <ToggleSwitch
              checked={cfg.startAtLogin}
              disabled={saving}
              label="Start at login"
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, startAtLogin: next })
              }
            />
          </div>

          <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Continue when window is closed
              </div>
              <div className="text-[11px] text-muted">
                Keep proactive schedules and local bridge alive in the system tray.
              </div>
            </div>
            <ToggleSwitch
              checked={cfg.continueInTray}
              disabled={saving}
              label="Continue in tray"
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, continueInTray: next })
              }
            />
          </div>

          <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Enable Localhost Axum Bridge
              </div>
              <div className="text-[11px] text-muted">
                Allow Antigravity/IDE agents to pull tasks over 127.0.0.1.
              </div>
            </div>
            <ToggleSwitch
              checked={cfg.bridgeEnabled}
              disabled={saving}
              label="Enable bridge"
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, bridgeEnabled: next })
              }
            />
          </div>

          <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Maximum concurrent runs
              </div>
              <div className="text-[11px] text-muted">
                Upper bound for parallel external agent sub-processes (1–8).
              </div>
            </div>
            <input
              type="number"
              min={1}
              max={8}
              value={cfg.maxConcurrentRuns}
              onChange={(e) =>
                void saveRuntimeConfig({
                  ...cfg,
                  maxConcurrentRuns: Math.max(
                    1,
                    Math.min(8, Number(e.target.value) || 2),
                  ),
                })
              }
              className="w-20 rounded-lg border border-border-subtle bg-surface px-3 py-1 text-center font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
        </div>
      </Card>

      <AdapterHealthCard
        adapterHealth={adapterHealth}
        checking={checkingAdapters}
        onRecheck={() => void checkAdapters()}
      />

      <RuntimeLogsCard
        logs={logs}
        filter={logFilter}
        onFilterChange={(v) => {
          setLogFilter(v);
          void refreshStatusAndLogs(v);
        }}
        copiedLogs={copiedLogs}
        onRefresh={() => void refreshStatusAndLogs()}
        onCopyLogs={() => void handleCopyLogs()}
      />
    </div>
  );
}
