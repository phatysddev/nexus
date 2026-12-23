import { useCallback, useEffect, useState } from "react";
import { Copy, FolderOpen } from "lucide-react";
import { collapseEmbeddedHomePaths, collapseHomePath } from "../../../lib/format";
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
import { BackupCard } from "./BackupCard";
import { DangerZoneCard } from "./DangerZoneCard";
import { MemorySearchCard } from "./MemorySearchCard";
import { RestoreModal } from "./RestoreModal";
import { SettingsGroup, SettingsPageHeader } from "./SettingsPrimitives";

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
  const [copiedPath, setCopiedPath] = useState(false);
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
        `Verified backup created (${res.filesIncluded} files, ${formatBytes(res.bytes)}): ${collapseHomePath(res.archivePath)}`,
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
        `Exported ${res.filesIncluded} item(s) (${formatBytes(res.bytes)}) to ${collapseHomePath(res.archivePath)} — zero credentials.`,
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
        `Reset complete: removed ${res.removedEntries} item(s) inside ${collapseHomePath(res.configDir)}.`,
      );
      await refresh();
    });
  };

  const rawConfigDir =
    breakdown?.configDir ?? providersStatus?.configDir ?? "~/.config/nexus";
  const displayConfigDir = collapseHomePath(rawConfigDir);

  async function handleCopyPath() {
    await navigator.clipboard?.writeText(displayConfigDir);
    setCopiedPath(true);
    window.setTimeout(() => setCopiedPath(false), 1800);
  }

  const total = Math.max(breakdown?.totalBytes ?? 0, 1);
  const segments = [
    { label: "SQLite", bytes: breakdown?.databaseBytes ?? 0, color: "bg-mint" },
    { label: "Knowledge", bytes: breakdown?.knowledgeBytes ?? 0, color: "bg-mint/55" },
    { label: "Artifacts", bytes: breakdown?.artifactsBytes ?? 0, color: "bg-amber" },
    { label: "Logs", bytes: breakdown?.logsBytes ?? 0, color: "bg-secondary" },
    { label: "Cache", bytes: breakdown?.cacheBytes ?? 0, color: "bg-muted/60" },
  ];

  return (
    <div className="pb-6">
      <SettingsPageHeader
        title="Storage & Backup"
        description="Plaintext XDG directory, local database, and backups."
      />

      {error && (
        <div
          role="alert"
          className="mb-5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          {collapseEmbeddedHomePaths(error)}
        </div>
      )}
      {notice && (
        <div
          role="status"
          className="mb-5 rounded-lg border border-mint/30 bg-mint-bg px-3 py-2 text-xs text-mint"
        >
          {collapseEmbeddedHomePaths(notice)}
        </div>
      )}

      <SettingsGroup title="Local data & footprint" divided={false}>
        <div className="py-3.5">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="min-w-0 flex-1">
              <div className="truncate font-mono text-[13.5px] font-medium text-primary">
                {displayConfigDir}
              </div>
              <p className="mt-0.5 text-xs text-muted">
                Total local footprint:{" "}
                <span className="font-mono tabular-nums text-secondary">
                  {formatBytes(breakdown?.totalBytes ?? 0)}
                </span>
              </p>
            </div>

            <div className="flex shrink-0 items-center gap-2 text-xs">
              <button
                type="button"
                onClick={() => void handleCopyPath()}
                className="inline-flex items-center gap-1 rounded-lg px-2 py-1.5 text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
              >
                <Copy className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>{copiedPath ? "Copied" : "Copy"}</span>
              </button>
              <button
                type="button"
                disabled={!inTauri}
                onClick={() => void handleOpenConfigFolder()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle px-2.5 py-1.5 text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-45"
              >
                <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Open folder</span>
              </button>
            </div>
          </div>

          <div className="mt-4 flex h-2 w-full overflow-hidden rounded-full bg-surface-recessed">
            {segments.map((seg) => (
              <div
                key={seg.label}
                className={seg.color}
                style={{
                  width: `${Math.max((seg.bytes / total) * 100, seg.bytes > 0 ? 3 : 0)}%`,
                }}
                title={`${seg.label}: ${formatBytes(seg.bytes)}`}
              />
            ))}
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1.5 text-xs">
            {segments.map((seg) => (
              <span key={seg.label} className="inline-flex items-center gap-1.5">
                <span className={`h-2 w-2 shrink-0 rounded-full ${seg.color}`} />
                <span className="text-muted">{seg.label}</span>
                <span className="font-mono tabular-nums text-primary">
                  {formatBytes(seg.bytes)}
                </span>
              </span>
            ))}
          </div>
        </div>
      </SettingsGroup>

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
