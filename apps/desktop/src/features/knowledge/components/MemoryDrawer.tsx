import { ChevronDown, ChevronRight, Pencil, Save, Trash2, X } from "lucide-react";
import { useState } from "react";
import { Button, PolicyBadge, SegmentedControl, Select } from "../../../components/ui";
import type { BrainScope } from "../../../types";
import { ChatMarkdown } from "../../chat/components/ChatMarkdown";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import { displayMemoryTitle, formatShortRelativeTime, SCOPE_LABEL } from "../knowledge";

export function MemoryDrawer({ model }: { model: KnowledgeModel }) {
  const {
    drawerOpen, creating, activeEntry, drawerMode, setDrawerMode,
    newScope, setNewScope, newFilename, setNewFilename, newContent, setNewContent,
    editorContent, setEditorContent, brainDirDisplay, busy, error, dirty,
    confirmingDelete, setConfirmingDelete, confirmingDiscard, setConfirmingDiscard,
    requestCloseDrawer, forceCloseDrawer, handleCreateMemory, handleSaveExisting, handleDelete,
  } = model;

  const [accessOpen, setAccessOpen] = useState(false);

  if (!drawerOpen) return null;

  const currentText = creating ? newContent : editorContent;
  const lineCount = currentText ? currentText.split(/\r?\n/).length : 0;
  const charCount = currentText.length;

  return (
    <div
      className="fixed inset-0 z-30 flex justify-end bg-scrim"
      onClick={requestCloseDrawer}
    >
      <aside
        aria-label={creating ? "New memory" : "Memory inspector"}
        onClick={(e) => e.stopPropagation()}
        className="flex h-full w-[500px] max-w-[92vw] flex-col border-l border-border-subtle bg-[var(--surface-glass)] shadow-[var(--shadow-popover)] backdrop-blur-xl"
      >
        {/* Sticky Header */}
        <header className="shrink-0 space-y-2.5 border-b border-border-subtle px-5 py-3.5">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0 flex-1">
              {creating ? (
                <div className="space-y-2">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                    New Memory
                  </div>
                  <div className="flex items-center gap-2">
                    <div className="w-[120px] shrink-0">
                      <Select
                        ariaLabel="Memory scope"
                        size="sm"
                        value={newScope}
                        onChange={(val) => setNewScope(val as BrainScope)}
                        options={[
                          { value: "personal", label: "Personal" },
                          { value: "agents", label: "Agents" },
                          { value: "projects", label: "Projects" },
                        ]}
                      />
                    </div>
                    <input
                      autoFocus
                      type="text"
                      value={newFilename}
                      onChange={(e) => setNewFilename(e.target.value)}
                      placeholder="coding-style.md"
                      aria-label="Memory filename"
                      className="h-8 min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-2.5 font-mono text-xs text-primary outline-none placeholder:text-muted focus:border-mint/50"
                    />
                  </div>
                </div>
              ) : activeEntry ? (
                <>
                  <div className="flex items-center gap-2 text-[11px] text-muted">
                    <span>{SCOPE_LABEL[activeEntry.scope]}</span>
                    <span>·</span>
                    <span className="truncate font-mono">
                      {brainDirDisplay}
                      {activeEntry.path}
                    </span>
                  </div>
                  <h2 className="mt-0.5 truncate text-base font-semibold tracking-tight text-primary">
                    {displayMemoryTitle(activeEntry)}
                  </h2>
                </>
              ) : null}
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {!creating && activeEntry && (
                <>
                  <SegmentedControl<"preview" | "edit">
                    ariaLabel="Memory view mode"
                    value={drawerMode}
                    onChange={setDrawerMode}
                    options={[
                      { value: "preview", label: "Preview" },
                      { value: "edit", label: "Edit" },
                    ]}
                  />
                  <button
                    type="button"
                    aria-label="Delete memory"
                    title="Delete memory"
                    disabled={busy}
                    onClick={() => setConfirmingDelete(true)}
                    className="flex h-8 w-8 items-center justify-center rounded-lg text-muted transition-colors hover:bg-danger-bg hover:text-danger disabled:opacity-50"
                  >
                    <Trash2 className="size-4" strokeWidth={1.75} />
                  </button>
                </>
              )}
              <button
                type="button"
                aria-label="Close memory drawer"
                onClick={requestCloseDrawer}
                className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
              >
                <X className="size-4" strokeWidth={1.75} />
              </button>
            </div>
          </div>

          {error && (
            <div role="alert" className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
              {error}
            </div>
          )}

          {confirmingDiscard && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-amber/30 bg-amber-bg px-3 py-2 text-xs">
              <span className="text-amber">Discard unsaved changes?</span>
              <div className="flex shrink-0 items-center gap-1.5">
                <Button variant="secondary" onClick={() => setConfirmingDiscard(false)}>Keep editing</Button>
                <button
                  type="button"
                  onClick={forceCloseDrawer}
                  className="rounded-lg bg-amber px-2.5 py-1.5 text-[11px] font-semibold text-amber-text hover:opacity-90"
                >
                  Discard
                </button>
              </div>
            </div>
          )}

          {confirmingDelete && activeEntry && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-danger/30 bg-danger-bg px-3 py-2 text-xs">
              <span className="truncate text-danger">Delete {activeEntry.path}?</span>
              <div className="flex shrink-0 items-center gap-1.5">
                <Button variant="secondary" disabled={busy} onClick={() => setConfirmingDelete(false)}>Cancel</Button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleDelete()}
                  className="rounded-lg bg-danger px-2.5 py-1.5 text-[11px] font-semibold text-danger-text hover:opacity-90 disabled:opacity-50"
                >
                  {busy ? "Deleting…" : "Confirm delete"}
                </button>
              </div>
            </div>
          )}
        </header>

        {/* Body */}
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 py-4">
          {!creating && activeEntry && drawerMode === "preview" ? (
            <div className="space-y-4">
              <ChatMarkdown content={activeEntry.content} />
              <div className="pt-2">
                <button
                  type="button"
                  onClick={() => setDrawerMode("edit")}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                >
                  <Pencil className="size-3.5" strokeWidth={1.75} />
                  <span>Edit (E)</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="flex min-h-0 flex-1 flex-col gap-2">
              <textarea
                autoFocus={!creating && drawerMode === "edit"}
                value={currentText}
                onChange={(e) =>
                  creating ? setNewContent(e.target.value) : setEditorContent(e.target.value)
                }
                placeholder="# Memory title\n\nWrite Markdown notes here…"
                aria-label="Markdown content"
                className="min-h-[320px] w-full flex-1 resize-none rounded-xl border border-border-subtle bg-canvas p-3.5 font-mono text-[12.5px] leading-relaxed text-primary outline-none placeholder:text-muted focus:border-mint/50"
              />
              <div className="flex items-center justify-between font-mono text-[11px] tabular-nums text-muted">
                <span>
                  {lineCount} line{lineCount === 1 ? "" : "s"} · {charCount} chars
                </span>
                <span>⌘S to save</span>
              </div>
            </div>
          )}
        </div>

        {/* Compact collapsible footer */}
        <footer className="shrink-0 space-y-2.5 border-t border-border-subtle px-5 py-3 text-xs">
          {!creating && activeEntry && (
            <div className="space-y-2">
              <button
                type="button"
                onClick={() => setAccessOpen((prev) => !prev)}
                className="flex w-full items-center justify-between gap-2 text-[11px] text-muted transition-colors hover:text-primary"
              >
                <span className="font-mono tabular-nums">
                  Local-only · Markdown · Updated {formatShortRelativeTime(activeEntry.updatedAtUnix)}
                </span>
                <span className="inline-flex items-center gap-1">
                  <span>Access &amp; privacy</span>
                  {accessOpen ? (
                    <ChevronDown className="size-3" strokeWidth={1.75} />
                  ) : (
                    <ChevronRight className="size-3" strokeWidth={1.75} />
                  )}
                </span>
              </button>
              {accessOpen && (
                <div className="flex items-center justify-between gap-3 rounded-lg border border-border-subtle bg-surface-recessed px-3 py-2 text-[11px]">
                  <span className="flex items-center gap-2 text-secondary">
                    Authorized agents <PolicyBadge policy="allowed" />
                  </span>
                  <span className="flex items-center gap-2 text-secondary">
                    Cloud sync <PolicyBadge policy="denied" />
                  </span>
                </div>
              )}
            </div>
          )}

          {(creating || dirty) && (
            <div className="flex items-center justify-end gap-2">
              <Button variant="secondary" disabled={busy} onClick={requestCloseDrawer}>
                Cancel
              </Button>
              <button
                type="button"
                disabled={busy || (creating && !newFilename.trim())}
                onClick={() => void (creating ? handleCreateMemory() : handleSaveExisting())}
                className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3.5 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                <Save className="size-3.5" strokeWidth={1.75} />
                <span>{busy ? "Saving…" : creating ? "Save memory" : "Save changes"}</span>
              </button>
            </div>
          )}
        </footer>
      </aside>
    </div>
  );
}
