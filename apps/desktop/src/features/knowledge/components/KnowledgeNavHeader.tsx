import { Check, Copy, Database, Menu, PanelLeft, RefreshCw, SlidersHorizontal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NotificationBell } from "../../../components/notifications/NotificationBell";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import { formatIndexMode, formatShortRelativeTime } from "../knowledge";

const actionRow =
  "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50";

export function KnowledgeNavHeader({ model }: { model: KnowledgeModel }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  const mode = formatIndexMode(model.indexStatus);
  const syncedLabel = formatShortRelativeTime(model.indexStatus?.lastSyncedAt);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (!(event.target instanceof Element) || event.target.closest("[data-nexus-portal]")) return;
      if (!container.current?.contains(event.target)) setOpen(false);
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    }
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  function run(callback: () => void) {
    setOpen(false);
    trigger.current?.focus();
    callback();
  }

  function copyPath() {
    void navigator.clipboard?.writeText(model.brainDirDisplay).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  }

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button
        type="button"
        aria-label="Toggle sidebar"
        aria-controls="app-sidebar"
        aria-expanded={model.sidebarOpen}
        onClick={model.onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
      >
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>

      <div className="flex items-center gap-1">
        <NotificationBell />
        <div ref={container} className="relative shrink-0">
          <button
            ref={trigger}
            type="button"
            aria-label="Knowledge options"
            aria-haspopup="dialog"
            aria-controls="knowledge-options"
            aria-expanded={open}
            onClick={() => setOpen((prev) => !prev)}
            className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
              open
                ? "bg-surface-elevated text-primary"
                : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            <Menu className="size-4" strokeWidth={1.75} />
          </button>

          {open && (
            <div
              id="knowledge-options"
              role="dialog"
              aria-label="Knowledge options"
              className="popover-surface absolute right-0 top-full mt-2 max-h-[calc(100vh-64px)] w-[292px] max-w-[calc(100vw-32px)] overflow-y-auto rounded-2xl border border-border-subtle"
            >
              {/* Index status summary */}
              <div className="space-y-2 border-b border-border-subtle p-3.5 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                    <Database className="size-3.5" strokeWidth={1.75} />
                    Index status
                  </span>
                  <span
                    className={`font-medium ${
                      mode.tone === "mint"
                        ? "text-mint"
                        : mode.tone === "amber"
                          ? "text-amber"
                          : "text-muted"
                    }`}
                  >
                    {mode.label}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2 font-mono text-[11px] tabular-nums text-secondary">
                  <span>
                    {model.indexStatus?.indexedFiles ?? 0} files ·{" "}
                    {model.indexStatus?.indexedChunks ?? 0} chunks
                  </span>
                  <span className="text-muted">
                    {model.indexStatus?.watcherRunning ? "Watcher active" : "Watcher idle"}
                  </span>
                </div>
                <div className="font-mono text-[11px] tabular-nums text-muted">
                  Synced {syncedLabel}
                </div>
              </div>

              {/* Actions */}
              <div className="space-y-0.5 p-2.5">
                <button
                  type="button"
                  disabled={model.reindexing}
                  className={actionRow}
                  onClick={() => run(() => void model.handleReindex())}
                >
                  <RefreshCw
                    className={`size-4 text-secondary ${model.reindexing ? "animate-spin text-mint" : ""}`}
                    strokeWidth={1.75}
                  />
                  <span>{model.reindexing ? "Re-indexing brain…" : "Re-index brain"}</span>
                </button>
                {model.onOpenSearchSettings && (
                  <button
                    type="button"
                    className={actionRow}
                    onClick={() => run(() => model.onOpenSearchSettings?.())}
                  >
                    <SlidersHorizontal className="size-4 text-secondary" strokeWidth={1.75} />
                    <span>Search settings</span>
                  </button>
                )}
                <button
                  type="button"
                  className={actionRow}
                  onClick={() => run(() => void model.onRefreshMemories())}
                >
                  <RefreshCw className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>Refresh list</span>
                </button>
              </div>

              {/* Recessed footer */}
              <div className="space-y-1.5 border-t border-border-subtle bg-surface-recessed px-3.5 py-3 text-[11px]">
                <button
                  type="button"
                  onClick={copyPath}
                  title="Copy Personal Brain path"
                  className="flex w-full items-center justify-between gap-2 rounded-md font-mono text-secondary transition-colors hover:text-primary"
                >
                  <span className="truncate">{model.brainDirDisplay}</span>
                  {copied ? (
                    <Check className="size-3.5 shrink-0 text-mint" strokeWidth={1.75} />
                  ) : (
                    <Copy className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
                  )}
                </button>
                <div className="flex items-center gap-1.5 text-secondary">
                  <span aria-hidden className="size-1.5 rounded-full bg-mint" />
                  <span>Local-only Markdown storage</span>
                </div>
                <p className="text-[10.5px] leading-snug text-muted">
                  Temporary chats never write to Personal Brain.
                </p>
              </div>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
