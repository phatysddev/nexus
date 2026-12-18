import { Database, RefreshCw, SlidersHorizontal } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { formatRelativeTime } from "../../../lib/format";
import { type KnowledgeModel } from "../hooks/useKnowledge";

export function BrainIndexStatusBar({ model }: { model: KnowledgeModel }) {
  const { indexStatus, reindexing, handleReindex, onOpenSearchSettings } = model;

  const sourceTone = !indexStatus?.semanticSearchEnabled
    ? "neutral"
    : indexStatus.vectorChunks > 0
      ? "mint"
      : "amber";

  const sourceLabel = indexStatus?.activeSource ?? "Indexing…";
  const lastSyncedLabel = indexStatus?.lastSyncedAt
    ? formatRelativeTime(indexStatus.lastSyncedAt)
    : "Not synced";

  return (
    <div className="mt-4 flex flex-wrap items-center justify-between gap-2.5 rounded-xl border border-border-subtle bg-surface px-3.5 py-2.5 text-xs">
      <div className="flex flex-wrap items-center gap-2.5">
        <span className="inline-flex items-center gap-1.5 font-medium text-primary">
          <Database className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>Semantic Index</span>
        </span>
        <StatusPill tone={sourceTone} dot label={sourceLabel} />
        <span className="font-mono text-[11px] text-secondary tabular-nums">
          {indexStatus?.indexedFiles ?? 0} files · {indexStatus?.indexedChunks ?? 0} chunks
        </span>
        <span className="text-[11px] text-muted">
          Synced {lastSyncedLabel}
        </span>
        <StatusPill
          tone={indexStatus?.watcherRunning ? "mint" : "neutral"}
          dot={Boolean(indexStatus?.watcherRunning)}
          label={indexStatus?.watcherRunning ? "Watcher active" : "Watcher idle"}
        />
      </div>

      <div className="flex items-center gap-2">
        {onOpenSearchSettings && (
          <button
            type="button"
            onClick={onOpenSearchSettings}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
          >
            <SlidersHorizontal className="h-3 w-3" strokeWidth={1.75} />
            <span>Search settings</span>
          </button>
        )}
        <button
          type="button"
          onClick={() => void handleReindex()}
          disabled={reindexing}
          className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-primary transition-colors hover:border-border-strong disabled:opacity-50"
        >
          <RefreshCw
            className={`h-3 w-3 ${reindexing ? "animate-spin text-mint" : ""}`}
            strokeWidth={1.75}
          />
          <span>{reindexing ? "Re-indexing…" : "Re-index"}</span>
        </button>
      </div>
    </div>
  );
}
