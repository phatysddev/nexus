import { useCallback, useEffect, useState } from "react";
import { Archive, FolderOpen, Trash2 } from "lucide-react";
import { Button, Card } from "../../../components/ui";
import type { StorageBreakdown } from "../../../types";
import { clearCache, createBackup, getStorageBreakdown } from "../api";
import { type SettingsModel } from "../hooks/useSettings";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function StorageView({ model }: { model: SettingsModel }) {
  const { providersStatus, inTauri, handleOpenConfigFolder } = model;
  const [breakdown, setBreakdown] = useState<StorageBreakdown | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!inTauri) return;
    try {
      setBreakdown(await getStorageBreakdown());
    } catch (e) {
      setError(String(e));
    }
  }, [inTauri]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function handleBackup() {
    if (!inTauri) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const res = await createBackup();
      setNotice(
        `Backup created (${res.filesIncluded} files, ${formatBytes(res.bytes)}): ${res.archivePath} — auth.json excluded.`,
      );
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleClearCache() {
    if (!inTauri) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const res = await clearCache();
      setNotice(
        `Cleared ${res.removedFiles} cache file(s) (${formatBytes(res.freedBytes)} freed).`,
      );
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const total = Math.max(breakdown?.totalBytes ?? 0, 1);
  const segments = [
    { label: "SQLite & Conversations", bytes: breakdown?.databaseBytes ?? 0, color: "bg-mint" },
    { label: "Knowledge & Agents", bytes: breakdown?.knowledgeBytes ?? 0, color: "bg-emerald-400/70" },
    { label: "Artifacts", bytes: breakdown?.artifactsBytes ?? 0, color: "bg-amber" },
    { label: "Logs", bytes: breakdown?.logsBytes ?? 0, color: "bg-sky-400/70" },
    { label: "Cache", bytes: breakdown?.cacheBytes ?? 0, color: "bg-slate-500" },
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
              <div className="mt-1 font-mono text-primary">
                {formatBytes(seg.bytes)}
              </div>
            </div>
          ))}
        </div>
      </Card>

      <Card>
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h2 className="text-sm font-medium text-primary">
              Backup &amp; Cache Maintenance
            </h2>
            <p className="mt-1 text-xs text-secondary">
              Zips <code className="font-mono text-primary">config.jsonc</code>,{" "}
              <code className="font-mono text-primary">brain/</code>,{" "}
              <code className="font-mono text-primary">agents/</code>, and{" "}
              <code className="font-mono text-primary">nexus.db</code>.{" "}
              <span className="text-mint">Explicitly excludes auth.json.</span>
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              disabled={!inTauri || busy}
              onClick={() => void handleClearCache()}
            >
              <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Clear temporary cache</span>
            </Button>
            <Button
              variant="primarySmall"
              disabled={!inTauri || busy}
              onClick={() => void handleBackup()}
            >
              <span className="inline-flex items-center gap-1.5">
                <Archive className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Create backup now</span>
              </span>
            </Button>
          </div>
        </div>
      </Card>
    </div>
  );
}
