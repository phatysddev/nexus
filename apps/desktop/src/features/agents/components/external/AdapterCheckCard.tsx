import { Radar, Wifi } from "lucide-react";
import { Button, StatusPill } from "../../../../components/ui";
import type {
  AdapterConnectionTestResult,
  AdapterDetectionResult,
} from "../../../../types";

interface AdapterCheckCardProps {
  executablePath: string;
  onExecutablePathChange: (value: string) => void;
  syntheticMode: boolean;
  onSyntheticModeChange: (value: boolean) => void;
  detecting: boolean;
  testingConn: boolean;
  detection: AdapterDetectionResult | null;
  connectionTest: AdapterConnectionTestResult | null;
  onDetect: () => void;
  onTestConnection: () => void;
}

export function AdapterCheckCard({
  executablePath,
  onExecutablePathChange,
  syntheticMode,
  onSyntheticModeChange,
  detecting,
  testingConn,
  detection,
  connectionTest,
  onDetect,
  onTestConnection,
}: AdapterCheckCardProps) {
  return (
    <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="text-xs font-medium text-primary">
          Executable &amp; Auth Check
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
          placeholder="Optional executable override (auto-detected via PATH / which)"
          className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
        />
        <Button variant="secondary" disabled={detecting} onClick={onDetect}>
          <Radar className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{detecting ? "Detecting…" : "Detect installation"}</span>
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

      {detection && (
        <div className="rounded-lg border border-border-subtle bg-surface p-3 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <StatusPill
              tone={detection.installed ? "mint" : "amber"}
              label={detection.installed ? "Installed" : "Not found"}
            />
            <span className="font-mono text-[11px] text-muted">
              auth: {detection.authStatus}
            </span>
          </div>
          <p className="mt-1.5 text-secondary">{detection.message}</p>
          <p className="mt-0.5 text-[11px] text-muted">{detection.authDetail}</p>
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
        </div>
      )}
    </div>
  );
}
