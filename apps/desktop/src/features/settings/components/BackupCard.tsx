import { Archive, Download, RotateCcw } from "lucide-react";
import { Button, Select, Switch } from "../../../components/ui";
import type { BackupConfig, BackupFrequency, BackupInfo } from "../../../types";
import {
  SettingsGroup,
  SettingsNumberStepper,
  SettingsRow,
} from "./SettingsPrimitives";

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
    <SettingsGroup
      title="Automatic backup & export"
      description="Snapshots config, Personal Brain, agents, and SQLite with SHA-256 checksums. Excludes auth.json, worktrees, and cache."
      className="mt-8"
    >
      <SettingsRow
        label="Automatic backup"
        description="Create scheduled snapshots locally on a recurring interval."
        control={
          <Switch
            label="Automatic backup"
            hideLabel
            checked={config.autoEnabled}
            disabled={!inTauri || busy}
            onChange={(next) => onConfigChange({ autoEnabled: next })}
          />
        }
      />

      <SettingsRow
        label="Frequency"
        control={
          <Select
            ariaLabel="Backup frequency"
            size="sm"
            align="right"
            value={config.frequency}
            disabled={!inTauri || busy}
            onChange={(val) =>
              onConfigChange({ frequency: val as BackupFrequency })
            }
            options={[
              { value: "daily", label: "Daily (03:00)" },
              { value: "weekly", label: "Weekly (Sun 03:00)" },
            ]}
            className="w-[180px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        }
      />

      <SettingsRow
        label="Retention count"
        description="Maximum number of backup archives to keep (1–30)."
        control={
          <SettingsNumberStepper
            ariaLabel="Retention count"
            min={1}
            max={30}
            step={1}
            disabled={!inTauri || busy}
            value={config.retentionCount}
            onChange={(next) => onConfigChange({ retentionCount: next })}
          />
        }
      />

      <SettingsRow
        label="Last backup"
        control={
          <span className="font-mono text-xs tabular-nums text-secondary">
            {latest ? latest.createdAt.replace("T", " ").slice(0, 19) : "None yet"}
          </span>
        }
      />

      <div className="flex flex-wrap items-center gap-2 py-3.5">
        <Button
          variant="primarySmall"
          disabled={!inTauri || busy}
          onClick={onCreateBackup}
        >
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
        <Button
          variant="secondary"
          disabled={!inTauri || busy}
          onClick={onExportData}
        >
          <Download className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>Export personal data</span>
        </Button>
      </div>

      {backups.length > 0 && (
        <div className="divide-y divide-border-subtle">
          {backups.slice(0, 6).map((b) => (
            <div
              key={b.archivePath}
              className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-xs"
            >
              <div className="min-w-0 flex-1 truncate font-mono text-primary">
                {b.filename}{" "}
                <span className="tabular-nums text-muted">
                  · {b.filesIncluded} files · {fmtBytes(b.bytes)}
                  {b.nexusVersion ? ` · v${b.nexusVersion}` : ""}
                </span>
              </div>
              <button
                type="button"
                disabled={busy}
                onClick={() => onInspectForRestore(b.archivePath)}
                className="shrink-0 rounded-md px-2 py-1 text-xs text-mint transition-colors hover:bg-mint-bg disabled:opacity-45"
              >
                Restore
              </button>
            </div>
          ))}
        </div>
      )}
    </SettingsGroup>
  );
}
