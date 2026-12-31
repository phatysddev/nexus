import { Plus, RefreshCw } from "lucide-react";
import { SearchInput, UnderlineTabs } from "../../../components/ui";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import { formatIndexMode, TABS, type MemoryTab } from "../knowledge";

function tabId(tab: MemoryTab) {
  return `knowledge-tab-${tab}`;
}

export function KnowledgeSubHeader({ model }: { model: KnowledgeModel }) {
  const {
    tab,
    setTab,
    scopeCounts,
    search,
    setSearch,
    searching,
    openCreateDrawer,
    indexStatus,
    reindexing,
    handleReindex,
    onOpenSearchSettings,
  } = model;

  const mode = formatIndexMode(indexStatus);

  return (
    <div className="shrink-0 bg-canvas">
      <div className="mx-auto w-full max-w-[960px] px-6 sm:px-8">
        {/* Single Sub-Header Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle py-2.5">
          <UnderlineTabs
            label="Memory scope"
            tabs={TABS.map((item) => ({ ...item, count: scopeCounts[item.id] }))}
            value={tab}
            onChange={setTab}
            tabId={tabId}
          />

          <div className="flex min-w-0 items-center gap-2">
            <SearchInput label="Search memories" value={search} onChange={setSearch}
              widthClassName="w-[200px] focus-within:w-[248px]" busy={searching} blurOnEscape />

            <button
              type="button"
              title="Add memory (N)"
              onClick={openCreateDrawer}
              className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-mint px-3 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="size-3.5" strokeWidth={1.75} />
              <span className="whitespace-nowrap">Add memory</span>
            </button>
          </div>
        </div>

        {/* Whisper-quiet 1-line index status */}
        <div className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-[12px] text-muted">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="inline-flex items-center gap-1.5">
              <span
                aria-hidden
                className={`size-1.5 rounded-full ${
                  mode.tone === "mint"
                    ? "bg-mint"
                    : mode.tone === "amber"
                      ? "bg-amber"
                      : "bg-muted"
                }`}
              />
              <span className={mode.tone === "amber" ? "text-amber" : "text-secondary"}>
                {mode.shortLabel}
              </span>
            </span>
            <span>·</span>
            <span className="font-mono tabular-nums">
              {indexStatus?.indexedFiles ?? 0} files · {indexStatus?.indexedChunks ?? 0} chunks
            </span>
            <span>·</span>
            <span>
              {indexStatus?.watcherRunning ? "Watcher active" : "Watcher idle"}
            </span>
            {mode.tone === "amber" && indexStatus?.fallbackReason && (
              <>
                <span>·</span>
                <span
                  title={indexStatus.fallbackReason}
                  className="max-w-[260px] truncate text-amber/90"
                >
                  {indexStatus.fallbackReason}
                </span>
              </>
            )}
          </div>

          <div className="flex items-center gap-3">
            <button
              type="button"
              disabled={reindexing}
              onClick={() => void handleReindex()}
              className="inline-flex items-center gap-1 transition-colors hover:text-primary disabled:opacity-50"
            >
              <RefreshCw
                className={`size-3 ${reindexing ? "animate-spin text-mint motion-reduce:animate-none" : ""}`}
                strokeWidth={1.75}
              />
              <span>{reindexing ? "Re-indexing…" : "Re-index"}</span>
            </button>
            {onOpenSearchSettings && (
              <button
                type="button"
                onClick={onOpenSearchSettings}
                className="transition-colors hover:text-primary"
              >
                Search settings
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
