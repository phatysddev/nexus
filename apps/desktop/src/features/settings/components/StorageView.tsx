import { useCallback, useEffect, useState } from "react";
import { FolderOpen } from "lucide-react";
import { Button, Card } from "../../../components/ui";
import type {
  BackupConfig,
  BackupInfo,
  BackupInspection,
  StorageBreakdown,
} from "../../../types";
import {
  clearCache,
  createBackup,
  deleteAllLocalData,
  exportPersonalData,
  getBackupSettings,
  getStorageBreakdown,
  inspectBackup,
  listBackups,
  restoreBackup,
  updateBackupSettings,
} from "../api";
import { type SettingsModel } from "../hooks/useSettings";
import { MemorySearchCard } from "./MemorySearchCard";
import { BackupCard } from "./BackupCard";
import { DangerZoneCard } from "./DangerZoneCard";
import { RestoreModal } from "./RestoreModal";

const DEFAULT_BACKUP_CFG: BackupConfig = {
  autoEnabled: false,
  frequency: "weekly",
  retentionCount: 5,
};

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function StorageView({ model }: { model: SettingsModel }) {
  const { providersStatus, inTauri, handleOpenConfigFolder } = model;
  const [breakdown, setBreakdown] = useState<StorageBreakdown | null>(null);
  const [backupCfg, setBackupCfg] = useState<BackupConfig>(DEFAULT_BACKUP_CFG);
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [inspection, setInspection] = useState<BackupInspection | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!inTauri) return;
    try {
      const [bd, cfg, list] = await Promise.all([
        getStorageBreakdown(),
        getBackupSettings(),
        listBackups(),
      ]);
      setBreakdown(bd);
      setBackupCfg(cfg);
      setBackups(list);
    } catch (e) {
      setError(String(e));
    }
  }, [inTauri]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function runTask(fn: () => Promise<void>) {
    if (!inTauri) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const handleConfigChange = (patch: Partial<BackupConfig>) =>
    void runTask(async () => {
      const next = await updateBackupSettings({ ...backupCfg, ...patch });
      setBackupCfg(next);
      setNotice("Backup schedule updated.");
    });

  const handleCreateBackup = () =>
    void runTask(async () => {
      const res = await createBackup();
      setNotice(
        `Verified backup created (${res.filesIncluded} files, ${formatBytes(res.bytes)}): ${res.archivePath}`,
      );
      await refresh();
    });

  const handleInspectForRestore = (archivePath: string) =>
    void runTask(async () => {
      setInspection(await inspectBackup(archivePath));
    });

  const handleConfirmRestore = () => {
    if (!inspection) return;
    void runTask(async () => {
      const res = await restoreBackup(inspection.archivePath);
      setInspection(null);
      setNotice(
        `Restored ${res.filesRestored} item(s). Safety snapshot saved; auth.json preserved; ${res.reindexedChunks} Brain chunk(s) indexed.`,
      );
      await refresh();
    });
  };

  const handleExport = () =>
    void runTask(async () => {
      const res = await exportPersonalData();
      setNotice(
        `Exported ${res.filesIncluded} item(s) (${formatBytes(res.bytes)}) to ${res.archivePath} — zero credentials.`,
      );
    });

  const handleClearCache = () =>
    void runTask(async () => {
      const res = await clearCache();
      setNotice(
        `Cleared ${res.removedFiles} cache file(s) (${formatBytes(res.freedBytes)} freed).`,
      );
      await refresh();
    });

  const handleDeleteAll = async (phrase: string) => {
    await runTask(async () => {
      const res = await deleteAllLocalData(phrase);
      setNotice(
        `Reset complete: removed ${res.removedEntries} item(s) inside ${res.configDir}.`,
      );
      await refresh();
    });
  };

  const total = Math.max(breakdown?.totalBytes ?? 0, 1);
  const segments = [
    { label: "SQLite & Conversations", bytes: breakdown?.databaseBytes ?? 0, color: "bg-mint" },
    { label: "Knowledge & Agents", bytes: breakdown?.knowledgeBytes ?? 0, color: "bg-mint/70" },
    { label: "Artifacts", bytes: breakdown?.artifactsBytes ?? 0, color: "bg-amber" },
    { label: "Logs", bytes: breakdown?.logsBytes ?? 0, color: "bg-sky-400/70" },
    { label: "Cache", bytes: breakdown?.cacheBytes ?? 0, color: "bg-muted" },
  ];

  return (
    <div className="space-y-4">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}
      {notice && (
        <div className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-3 text-xs text-mint">
          {notice}
        </div>
      )}

      <Card>
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <h2 className="text-sm font-medium text-primary">
              Local Data Directory (XDG Plaintext)
            </h2>
            <p className="mt-1.5 font-mono text-xs text-primary">
              {breakdown?.configDir ?? providersStatus?.configDir ?? "~/.config/nexus"}
            </p>
            <p className="mt-2 text-[13px] text-secondary">
              Total local footprint:{" "}
              <span className="font-mono font-medium text-primary">
                {formatBytes(breakdown?.totalBytes ?? 0)}
              </span>
            </p>
          </div>
          <Button
            variant="outlinedAction"
            disabled={!inTauri}
            onClick={() => void handleOpenConfigFolder()}
          >
            <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Open folder</span>
          </Button>
        </div>

        <div className="mt-4 flex h-2.5 w-full overflow-hidden rounded-full bg-canvas">
          {segments.map((seg) => (
            <div
              key={seg.label}
              className={seg.color}
              style={{ width: `${Math.max((seg.bytes / total) * 100, seg.bytes > 0 ? 4 : 0)}%` }}
              title={`${seg.label}: ${formatBytes(seg.bytes)}`}
            />
          ))}
        </div>

        <div className="mt-3 grid grid-cols-2 gap-2 text-xs sm:grid-cols-5">
          {segments.map((seg) => (
            <div key={seg.label} className="rounded-lg border border-border-subtle bg-canvas p-2">
              <div className="flex items-center gap-1.5 text-[11px] text-muted">
                <span className={`h-2 w-2 rounded-full ${seg.color}`} />
                <span className="truncate">{seg.label}</span>
              </div>
              <div className="mt-1 font-mono text-primary">{formatBytes(seg.bytes)}</div>
            </div>
          ))}
        </div>
      </Card>

      <MemorySearchCard model={model} />

      <BackupCard
        inTauri={inTauri}
        busy={busy}
        config={backupCfg}
        backups={backups}
        onConfigChange={handleConfigChange}
        onCreateBackup={handleCreateBackup}
        onInspectForRestore={handleInspectForRestore}
        onExportData={handleExport}
      />

      <DangerZoneCard
        inTauri={inTauri}
        busy={busy}
        onClearCache={handleClearCache}
        onDeleteAll={handleDeleteAll}
      />

      {inspection && (
        <RestoreModal
          inspection={inspection}
          restoring={busy}
          onCancel={() => setInspection(null)}
          onConfirm={handleConfirmRestore}
        />
      )}
    </div>
  );
}
