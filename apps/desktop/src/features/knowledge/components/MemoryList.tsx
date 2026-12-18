import { BookOpen, FileText, Plus, RefreshCw, Search } from "lucide-react";
import { Button, Tabs } from "../../../components/ui";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import { TABS } from "../knowledge";
import { BrainIndexStatusBar } from "./BrainIndexStatusBar";
import { BrainSearchResults } from "./BrainSearchResults";
import { MemoryEditor } from "./MemoryEditor";

export function MemoryList({ model }: { model: KnowledgeModel }) {
  const {
    onRefreshMemories, tab, setTab, search,
    setSearch, setSelectedPath, creating, error,
    brainDirDisplay, scopeCounts, filtered, activeEntry,
    inTauri, handleToggleCreate,
  } = model;
  const usingHybridSearch = inTauri && search.trim().length > 0;
  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Knowledge
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Markdown-first Personal Brain stored in{" "}
              <code className="font-mono text-primary">
                {brainDirDisplay}
              </code>
            </p>
          </div>

          <div className="flex items-center gap-2">
            <Button
              onClick={() => void onRefreshMemories()}
              variant="secondary"
           >
              <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
              Refresh
            </Button>
            <Button
              onClick={handleToggleCreate}
              variant="primary"
           >
              <Plus className="h-4 w-4" strokeWidth={1.75} />
              <span>Add memory</span>
            </Button>
          </div>
        </div>

        {error && (
          <div className="mt-4 rounded-lg border border-danger/30 bg-danger-bg px-3.5 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {/* Semantic Index Status Bar */}
        <BrainIndexStatusBar model={model} />

        {/* Create Memory Inline Drawer */}
        {creating && (
          <MemoryEditor model={model} />
        )}

        {/* Scope Tabs & Search */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
          <Tabs items={TABS.map((t) => t.id)} value={tab} onChange={setTab} variant="count">
          {(id) => (
            <>
              <span>{TABS.find((t) => t.id === id)?.label}</span>
              <span className="rounded-full bg-surface px-1.5 py-0.5 text-[10px] tabular-nums text-muted">
                {scopeCounts[id]}
              </span>
            </>
          )}
        </Tabs>

          <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 focus-within:border-border-strong">
            <Search className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search memories..."
              className="w-40 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
            />
          </div>
        </div>

        {/* Memory List or Hybrid Search Results */}
        {usingHybridSearch ? (
          <BrainSearchResults model={model} />
        ) : filtered.length === 0 ? (
          <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <BookOpen
              className="mx-auto h-6 w-6 text-muted"
              strokeWidth={1.75}
            />
            <p className="mt-3 text-sm font-medium text-primary">
              No memories in this scope
            </p>
            <p className="mt-1 text-[13px] text-secondary">
              Click &ldquo;Add memory&rdquo; to create a Markdown file under{" "}
              <code className="font-mono text-primary">brain/</code>.
            </p>
          </div>
        ) : (
          <div className="mt-4 divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
            {filtered.map((entry) => {
              const selected = activeEntry?.path === entry.path;
              return (
                <button
                  key={entry.path}
                  type="button"
                  onClick={() => setSelectedPath(entry.path)}
                  className={`flex w-full items-center justify-between gap-4 border-l-2 px-4 py-3 text-left transition-colors ${
                    selected
                      ? "border-l-mint bg-surface-elevated"
                      : "border-l-transparent hover:bg-surface-elevated/60"
                  }`}
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <div
                      className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border ${
                        selected
                          ? "border-mint/40 bg-mint-bg text-mint"
                          : "border-border-subtle bg-canvas text-secondary"
                      }`}
                    >
                      <FileText className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0">
                      <div className="truncate text-[13px] font-medium text-primary">
                        {entry.title}
                      </div>
                      <div className="truncate font-mono text-[11px] text-muted">
                        {entry.path}
                      </div>
                    </div>
                  </div>

                  <span className="shrink-0 rounded-full border border-border-subtle bg-canvas px-2.5 py-0.5 text-[11px] capitalize text-secondary">
                    {entry.scope}
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* Footer Reminder */}
      <div className="border-t border-border-subtle bg-canvas px-6 py-2.5 text-xs text-muted">
        Temporary chats do not create long-term memories.
      </div>
    </div>
  );
}
