import { Switch } from "../../components/ui";
import { collapseEmbeddedHomePaths } from "../../lib/format";
import { AdapterHealthCard } from "./components/AdapterHealthCard";
import { ContainerSandboxCard } from "./components/ContainerSandboxCard";
import { EmergencyStopCard } from "./components/EmergencyStopCard";
import { RemoteRuntimesCard } from "./components/RemoteRuntimesCard";
import { RuntimeBridgeCard } from "./components/RuntimeBridgeCard";
import { RuntimeLogsCard } from "./components/RuntimeLogsCard";
import {
  SettingsGroup,
  SettingsNumberStepper,
  SettingsPageHeader,
  SettingsRow,
} from "./components/SettingsPrimitives";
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
    confirmStop,
    setConfirmStop,
    stopping,
    stopReport,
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
    handleEmergencyStop,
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
    <div className="pb-6">
      <SettingsPageHeader
        title="Runtime"
        description="Local Rust runtime status, bridge port, and adapter health."
      />

      {error && (
        <div
          role="alert"
          className="mb-5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          {collapseEmbeddedHomePaths(error)}
        </div>
      )}

      <RuntimeBridgeCard
        status={status}
        restarting={restarting}
        copiedToken={copiedToken}
        onRestartBridge={() => void handleRestartBridge()}
        onCopyToken={() => void handleCopyToken()}
      />

      <SettingsGroup title="Daemon & concurrency" className="mt-8">
        <SettingsRow
          label="Start at login"
          description="Launch NEXUS automatically via OS autostart when you sign in."
          control={
            <Switch
              checked={cfg.startAtLogin}
              disabled={saving}
              label="Start at login"
              hideLabel
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, startAtLogin: next })
              }
            />
          }
        />

        <SettingsRow
          label="Continue when window is closed"
          description="Keep proactive schedules and local bridge alive in the system tray."
          control={
            <Switch
              checked={cfg.continueInTray}
              disabled={saving}
              label="Continue when window is closed"
              hideLabel
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, continueInTray: next })
              }
            />
          }
        />

        <SettingsRow
          label="Enable localhost bridge"
          description="Allow IDE and external agents to pull tasks over 127.0.0.1."
          control={
            <Switch
              checked={cfg.bridgeEnabled}
              disabled={saving}
              label="Enable localhost bridge"
              hideLabel
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, bridgeEnabled: next })
              }
            />
          }
        />

        <SettingsRow
          label="Maximum concurrent runs"
          description="Upper bound for parallel external agent sub-processes (1–8)."
          control={
            <SettingsNumberStepper
              ariaLabel="Maximum concurrent runs"
              min={1}
              max={8}
              step={1}
              disabled={saving}
              value={cfg.maxConcurrentRuns}
              onChange={(next) =>
                void saveRuntimeConfig({ ...cfg, maxConcurrentRuns: next })
              }
            />
          }
        />

        <SettingsRow
          label="Max log size per run"
          description="Bound per-run redacted logs under logs/runs/<run_id>.log."
          control={
            <SettingsNumberStepper
              ariaLabel="Max log size per run in MiB"
              min={1}
              max={64}
              step={1}
              suffix="MiB"
              disabled={saving}
              value={logLimitMib}
              onChange={(next) =>
                void saveRuntimeConfig({
                  ...cfg,
                  maxLogBytesPerRun: next * 1024 * 1024,
                })
              }
            />
          }
        />
      </SettingsGroup>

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

      <EmergencyStopCard
        confirmStop={confirmStop}
        onConfirmChange={setConfirmStop}
        stopping={stopping}
        stopReport={stopReport}
        onTriggerStop={() => void handleEmergencyStop()}
      />
    </div>
  );
}
