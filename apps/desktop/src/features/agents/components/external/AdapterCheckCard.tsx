import { Radar, Save, Wifi } from "lucide-react";
import { Button, StatusPill } from "../../../../components/ui";
import type {
  AdapterConnectionTestResult,
  AdapterDetectionResult,
  AdapterPreflightStatus,
} from "../../../../types";

interface AdapterCheckCardProps {
  executablePath: string;
  onExecutablePathChange: (value: string) => void;
  extraArgsInput: string;
  onExtraArgsInputChange: (value: string) => void;
  syntheticMode: boolean;
  onSyntheticModeChange: (value: boolean) => void;
  detecting: boolean;
  savingOverride: boolean;
  testingConn: boolean;
  detection: AdapterDetectionResult | null;
  connectionTest: AdapterConnectionTestResult | null;
  onDetect: () => void;
  onSaveOverride: () => void;
  onTestConnection: () => void;
}

function preflightBadge(status: AdapterPreflightStatus): {
  tone: "mint" | "amber" | "danger" | "neutral";
  label: string;
} {
  switch (status) {
    case "ready":
      return { tone: "mint", label: "Ready" };
    case "auth_required":
      return { tone: "amber", label: "Auth required" };
    case "missing_binary":
      return { tone: "neutral", label: "Not detected" };
    case "version_unsupported":
      return { tone: "amber", label: "Version issue" };
    default:
      return { tone: "danger", label: "Error" };
  }
}

export function AdapterCheckCard({
  executablePath,
  onExecutablePathChange,
  extraArgsInput,
  onExtraArgsInputChange,
  syntheticMode,
  onSyntheticModeChange,
  detecting,
  savingOverride,
  testingConn,
  detection,
  connectionTest,
  onDetect,
  onSaveOverride,
  onTestConnection,
}: AdapterCheckCardProps) {
  const badge = detection ? preflightBadge(detection.status) : null;

  return (
    <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="text-xs font-medium text-primary">
          Executable, Flags &amp; Pre-flight Auth Check
        </div>
        <label className="flex items-center gap-2 text-[11px] text-secondary">
          <input
            type="checkbox"
            checked={syntheticMode}
            onChange={(e) => onSyntheticModeChange(e.target.checked)}
            className="rounded border-border-strong bg-surface"
          />
          <span>Synthetic fixture mode</span>
        </label>
      </div>

      <div className="flex flex-wrap gap-2">
        <input
          type="text"
          value={executablePath}
          onChange={(e) => onExecutablePathChange(e.target.value)}
          placeholder="Optional binary override (auto-detected via PATH / which)"
          className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
        />
        <Button variant="secondary" disabled={detecting} onClick={onDetect}>
          <Radar className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{detecting ? "Checking…" : "Run pre-flight"}</span>
        </Button>
        <Button
          variant="outlinedAction"
          disabled={testingConn}
          onClick={onTestConnection}
        >
          <Wifi className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{testingConn ? "Testing…" : "Test connection"}</span>
        </Button>
      </div>

      <div className="flex flex-wrap gap-2">
        <input
          type="text"
          value={extraArgsInput}
          onChange={(e) => onExtraArgsInputChange(e.target.value)}
          placeholder="Extra CLI flags persisted to config.jsonc (e.g. --quiet --model o3)"
          className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-[11px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
        />
        <Button
          variant="compact"
          disabled={savingOverride}
          onClick={onSaveOverride}
        >
          <Save className="h-3 w-3" strokeWidth={1.75} />
          <span>{savingOverride ? "Saving…" : "Save CLI override"}</span>
        </Button>
      </div>

      {detection && badge && (
        <div className="space-y-1.5 rounded-lg border border-border-subtle bg-surface p-3 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <StatusPill tone={badge.tone} label={badge.label} />
              {detection.version && (
                <span className="rounded bg-canvas px-1.5 py-0.5 font-mono text-[11px] text-secondary">
                  {detection.version}
                </span>
              )}
            </div>
            <span className="font-mono text-[11px] text-muted">
              auth: {detection.authStatus} · {detection.latencyMs} ms
            </span>
          </div>
          <p className="font-mono text-[11px] text-secondary">
            {detection.binaryPath ?? detection.executablePath ?? "Binary not resolved"}
          </p>
          <p className="text-[11px] text-muted">{detection.authDetail}</p>
          {detection.remediationHint && (
            <div className="rounded-lg border border-amber/25 bg-amber-bg/40 px-2.5 py-1.5 text-[11px] text-amber">
              {detection.remediationHint}
            </div>
          )}
        </div>
      )}

      {connectionTest && (
        <div className="rounded-lg border border-border-subtle bg-surface p-3 text-xs">
          <div className="flex items-center justify-between gap-2">
            <StatusPill
              tone={connectionTest.ok ? "mint" : "danger"}
              label={connectionTest.ok ? "Connection OK" : "Check Failed"}
            />
            <span className="font-mono text-[11px] text-muted">
              {connectionTest.latencyMs} ms
            </span>
          </div>
          <p className="mt-1.5 text-secondary">{connectionTest.message}</p>
          {connectionTest.remediationHint && !connectionTest.ok && (
            <p className="mt-1 text-[11px] text-amber">
              {connectionTest.remediationHint}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
