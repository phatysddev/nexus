import { Card, ToggleSwitch } from "../../components/ui";
import { AdapterHealthCard } from "./components/AdapterHealthCard";
import { ContainerSandboxCard } from "./components/ContainerSandboxCard";
import { RemoteRuntimesCard } from "./components/RemoteRuntimesCard";
import { RuntimeBridgeCard } from "./components/RuntimeBridgeCard";
import { RuntimeLogsCard } from "./components/RuntimeLogsCard";
import { SystemDoctorCard } from "./components/SystemDoctorCard";
import { useRuntimeDiagnostics } from "./hooks/useRuntimeDiagnostics";

export function RuntimeView() {
  const {
    status,
    logs,
    logFilter,
    setLogFilter,
    adapterHealth,
    checkingAdapters,
    doctorReport,
    runningDoctor,
    savingAdapter,
    saving,
    restarting,
    copiedToken,
    copiedLogs,
    sandboxStatus,
    checkingSandbox,
    remoteServers,
    remoteTestResults,
    testingRemoteId,
    error,
    refreshStatusAndLogs,
    refreshSandboxAndRemotes,
    saveSandboxConfig,
    handleSaveRemoteServer,
    handleDeleteRemoteServer,
    handleTestRemoteServer,
    checkAdapters,
    runDoctor,
    handleOpenOsSettings,
    saveAdapterOverride,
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
    maxLogBytesPerRun: 2 * 1024 * 1024,
  };
  const logLimitMib = Math.max(
    1,
    Math.round((cfg.maxLogBytesPerRun || 2 * 1024 * 1024) / (1024 * 1024)),
  );

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}

      <RuntimeBridgeCard
        status={status}
        restarting={restarting}
        copiedToken={copiedToken}
        onRestartBridge={() => void handleRestartBridge()}
        onCopyToken={() => void handleCopyToken()}
      />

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

          <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Max log size per run (MiB)
              </div>
              <div className="text-[11px] text-muted">
                Bound per-run redacted logs under logs/runs/&lt;run_id&gt;.log (default 2 MiB).
              </div>
            </div>
            <input
              type="number"
              min={1}
              max={64}
              value={logLimitMib}
              onChange={(e) =>
                void saveRuntimeConfig({
                  ...cfg,
                  maxLogBytesPerRun:
                    Math.max(1, Math.min(64, Number(e.target.value) || 2)) *
                    1024 *
                    1024,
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
        savingAdapter={savingAdapter}
        onRecheck={() => void checkAdapters()}
        onSaveAdapter={saveAdapterOverride}
      />

      <ContainerSandboxCard
        sandboxStatus={sandboxStatus}
        checking={checkingSandbox}
        saving={saving}
        onRefresh={() => void refreshSandboxAndRemotes()}
        onUpdate={(next) => void saveSandboxConfig(next)}
      />

      <RemoteRuntimesCard
        servers={remoteServers}
        testResults={remoteTestResults}
        testingId={testingRemoteId}
        saving={saving}
        onSave={handleSaveRemoteServer}
        onDelete={(id) => void handleDeleteRemoteServer(id)}
        onTest={(id) => void handleTestRemoteServer(id)}
      />

      <SystemDoctorCard
        report={doctorReport}
        running={runningDoctor}
        onRunDiagnostics={() => void runDoctor()}
        onOpenOsSettings={(target) => void handleOpenOsSettings(target)}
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
