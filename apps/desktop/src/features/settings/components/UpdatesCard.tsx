import { ChevronDown, ChevronUp, Download, RefreshCw, RotateCcw } from "lucide-react";
import { Button, Card, StatusPill, ToggleSwitch } from "../../../components/ui";
import type { UpdateChannel } from "../../../types";
import { useUpdater } from "../hooks/useUpdater";

const CHANNELS: Array<{ id: UpdateChannel; label: string }> = [
  { id: "stable", label: "Stable" },
  { id: "beta", label: "Beta" },
  { id: "development", label: "Development" },
];

export function UpdatesCard() {
  const {
    settings,
    checkResult,
    checking,
    downloading,
    readyToRestart,
    progress,
    notesOpen,
    setNotesOpen,
    saving,
    error,
    saveSettings,
    handleCheckManual,
    handleInstallAndRestart,
  } = useUpdater();

  const statusPill = downloading
    ? { tone: "amber" as const, label: `Downloading… ${progress?.percent ?? 0}%` }
    : readyToRestart
      ? { tone: "mint" as const, label: "Ready to restart" }
      : checkResult?.blockedByLocalOnly
        ? { tone: "amber" as const, label: "Paused (Local-only mode)" }
        : checkResult?.available
          ? { tone: "mint" as const, label: `Update available: v${checkResult.latestVersion}` }
          : checkResult
            ? { tone: "neutral" as const, label: "Up to date" }
            : { tone: "neutral" as const, label: "Not checked" };

  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Application Updates
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Signed Tauri v2 updates verified against NEXUS release keys.
          </p>
        </div>
        <StatusPill tone={statusPill.tone} label={statusPill.label} />
      </div>

      {error && (
        <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {error}
        </div>
      )}

      <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4 text-xs">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="font-medium text-primary">Release channel</div>
            <div className="text-[11px] text-muted">
              Select which signed manifest feed NEXUS checks.
            </div>
          </div>
          <div className="inline-flex rounded-lg border border-border-subtle bg-surface p-0.5">
            {CHANNELS.map((ch) => (
              <button
                key={ch.id}
                type="button"
                disabled={saving}
                onClick={() => void saveSettings({ ...settings, channel: ch.id })}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  settings.channel === ch.id
                    ? "bg-mint-bg text-mint"
                    : "text-secondary hover:text-primary"
                }`}
              >
                {ch.label}
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
          <div>
            <div className="font-medium text-primary">Auto-check on startup</div>
            <div className="text-[11px] text-muted">
              Local-only mode blocks automatic checks, manual checks and downloads.
            </div>
          </div>
          <ToggleSwitch
            checked={settings.autoCheckOnStartup}
            disabled={saving}
            label="Auto-check on startup"
            onChange={(next) =>
              void saveSettings({ ...settings, autoCheckOnStartup: next })
            }
          />
        </div>

        {downloading && progress && (
          <div className="space-y-1.5 border-t border-border-subtle pt-3">
            <div className="flex items-center justify-between font-mono text-[11px] text-secondary">
              <span>Downloading signed package…</span>
              <span>{progress.percent}%</span>
            </div>
            <div className="h-1.5 overflow-hidden rounded-full bg-surface">
              <div
                className="h-full rounded-full bg-mint transition-all"
                style={{ width: `${Math.max(4, progress.percent)}%` }}
              />
            </div>
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              disabled={checking || downloading}
              onClick={() => void handleCheckManual()}
            >
              <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{checking ? "Checking…" : "Check for updates"}</span>
            </Button>

            {(checkResult?.available || readyToRestart) && (
              <Button
                variant="primarySmall"
                disabled={downloading}
                onClick={() => void handleInstallAndRestart()}
              >
                {readyToRestart ? (
                  <RotateCcw className="h-3.5 w-3.5" strokeWidth={1.75} />
                ) : (
                  <Download className="h-3.5 w-3.5" strokeWidth={1.75} />
                )}
                <span>
                  {readyToRestart
                    ? "Restart now"
                    : downloading
                      ? "Installing…"
                      : "Install & Restart"}
                </span>
              </Button>
            )}
          </div>

          {checkResult?.releaseNotes && (
            <button
              type="button"
              onClick={() => setNotesOpen((v) => !v)}
              className="inline-flex items-center gap-1 text-[11px] font-medium text-secondary hover:text-primary"
            >
              <span>Release notes</span>
              {notesOpen ? (
                <ChevronUp className="h-3.5 w-3.5" strokeWidth={1.75} />
              ) : (
                <ChevronDown className="h-3.5 w-3.5" strokeWidth={1.75} />
              )}
            </button>
          )}
        </div>

        {notesOpen && checkResult?.releaseNotes && (
          <pre className="max-h-40 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-surface p-3 font-mono text-[11px] text-secondary">
            {checkResult.releaseNotes}
          </pre>
        )}
      </div>
    </Card>
  );
}
