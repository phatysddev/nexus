import { Archive, Download, RotateCcw } from "lucide-react";
import { Button, Card, StatusPill, ToggleSwitch } from "../../../components/ui";
import type { BackupConfig, BackupFrequency, BackupInfo } from "../../../types";

function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function BackupCard({
  inTauri,
  busy,
  config,
  backups,
  onConfigChange,
  onCreateBackup,
  onInspectForRestore,
  onExportData,
}: {
  inTauri: boolean;
  busy: boolean;
  config: BackupConfig;
  backups: BackupInfo[];
  onConfigChange: (patch: Partial<BackupConfig>) => void;
  onCreateBackup: () => void;
  onInspectForRestore: (archivePath: string) => void;
  onExportData: () => void;
}) {
  const latest = backups[0];

  return (
    <Card variant="form">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-sm font-medium text-primary">Automatic Backup &amp; Export</h2>
          <p className="mt-0.5 text-xs text-secondary">
            Snapshots <code className="font-mono text-primary">config.jsonc</code>,{" "}
            <code className="font-mono text-primary">brain/</code>,{" "}
            <code className="font-mono text-primary">agents/</code>, and{" "}
            <code className="font-mono text-primary">nexus.db</code> with SHA-256 checksums.{" "}
            <span className="text-mint">Excludes auth.json, worktrees, and cache.</span>
          </p>
        </div>
        <ToggleSwitch
          label="Automatic backup"
          checked={config.autoEnabled}
          disabled={!inTauri || busy}
          onChange={(next) => onConfigChange({ autoEnabled: next })}
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div>
          <label className="block text-[11px] text-muted">Frequency</label>
          <select
            value={config.frequency}
            disabled={!inTauri || busy}
            onChange={(e) => onConfigChange({ frequency: e.target.value as BackupFrequency })}
            className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 text-xs text-primary focus:outline-none"
          >
            <option value="daily">Daily (03:00)</option>
            <option value="weekly">Weekly (Sun 03:00)</option>
          </select>
        </div>
        <div>
          <label className="block text-[11px] text-muted">Retention count (1–30)</label>
          <input
            type="number"
            min={1}
            max={30}
            value={config.retentionCount}
            disabled={!inTauri || busy}
            onChange={(e) =>
              onConfigChange({
                retentionCount: Math.max(1, Math.min(30, Number(e.target.value) || 5)),
              })
            }
            className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-[11px] text-muted">Last backup</label>
          <div className="mt-2 font-mono text-xs text-secondary">
            {latest ? latest.createdAt.replace("T", " ").slice(0, 19) : "None yet"}
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2 border-t border-border-subtle pt-3">
        <Button variant="primarySmall" disabled={!inTauri || busy} onClick={onCreateBackup}>
          <span className="inline-flex items-center gap-1.5">
            <Archive className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Create backup now</span>
          </span>
        </Button>
        <Button
          variant="secondary"
          disabled={!inTauri || busy || !latest}
          onClick={() => latest && onInspectForRestore(latest.archivePath)}
        >
          <RotateCcw className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>Restore from backup</span>
        </Button>
        <Button variant="secondary" disabled={!inTauri || busy} onClick={onExportData}>
          <Download className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>Export personal data</span>
        </Button>
      </div>

      {backups.length > 0 && (
        <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
          {backups.slice(0, 6).map((b) => (
            <div
              key={b.archivePath}
              className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2 text-[11px]"
            >
              <div className="min-w-0 truncate font-mono text-primary">
                {b.filename}{" "}
                <span className="text-muted">
                  · {b.filesIncluded} files · {fmtBytes(b.bytes)}
                </span>
              </div>
              <div className="flex items-center gap-2">
                {b.nexusVersion && (
                  <StatusPill tone="neutral" label={`v${b.nexusVersion}`} dot={false} />
                )}
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => onInspectForRestore(b.archivePath)}
                  className="rounded border border-border-subtle bg-surface px-2 py-0.5 text-[11px] text-mint hover:border-mint/40 disabled:opacity-50"
                >
                  Restore
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
