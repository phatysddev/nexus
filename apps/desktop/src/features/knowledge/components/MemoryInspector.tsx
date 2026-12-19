import { Save, Trash2 } from "lucide-react";
import { InspectorPanel, PolicyBadge, StatusPill } from "../../../components/ui";
import { formatMemoryTime } from "../../../lib/format";
import { type KnowledgeModel } from "../hooks/useKnowledge";

export function MemoryInspector({ model }: { model: KnowledgeModel }) {
  const {
    setEditorContent, editorContent, setConfirmingDelete, confirmingDelete,
    busy, activeEntry, handleSaveExisting, handleDelete,
    dirty,
  } = model;
  return (
    <InspectorPanel
      title={activeEntry ? activeEntry.title : "Memory Inspector"}
      subtitle={activeEntry ? activeEntry.path : "Select a Markdown entry"}
      footer={
        activeEntry && (
          <div className="space-y-2">
            {confirmingDelete ? (
              <div className="flex items-center justify-between gap-2 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs">
                <span className="truncate text-danger">
                  Delete {activeEntry.path}?
                </span>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setConfirmingDelete(false)}
                    disabled={busy}
                    className="rounded border border-border-subtle bg-surface px-2 py-1 text-[11px] text-secondary hover:text-primary"
                  >
                    Cancel
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDelete()}
                    disabled={busy}
                    className="rounded-lg bg-danger px-2.5 py-1 text-[11px] font-semibold text-danger-text hover:opacity-90 disabled:opacity-50"
                  >
                    {busy ? "Deleting…" : "Confirm delete"}
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void handleSaveExisting()}
                  disabled={busy || !dirty}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-mint px-3 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <Save className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>
                    {busy ? "Saving…" : dirty ? "Save changes" : "Saved"}
                  </span>
                </button>
                {dirty && (
                  <button
                    type="button"
                    onClick={() => setEditorContent(activeEntry.content)}
                    disabled={busy}
                    className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-2 text-xs text-secondary hover:border-border-strong hover:text-primary disabled:opacity-50"
                  >
                    Discard
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setConfirmingDelete(true)}
                  disabled={busy}
                  title="Delete memory"
                  className="inline-flex items-center justify-center rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs font-medium text-danger transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                </button>
              </div>
            )}
          </div>
        )
      }
    >
      {!activeEntry ? (
        <p className="text-[13px] text-secondary">
          Select any Markdown memory document to inspect and edit its contents.
        </p>
      ) : (
        <div className="space-y-4 text-xs">
          <dl className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Scope</dt>
              <dd className="capitalize text-primary">{activeEntry.scope}</dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Storage</dt>
              <dd>
                <StatusPill tone="mint" label="Local-only" />
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Source</dt>
              <dd className="truncate font-mono text-secondary">
                brain/{activeEntry.path}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Updated</dt>
              <dd className="text-secondary">
                {formatMemoryTime(activeEntry.updatedAtUnix)}
              </dd>
            </div>
          </dl>

          <div>
            <div className="mb-1.5 flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-muted">
              <span>Markdown Content</span>
              {dirty && (
                <span className="font-medium normal-case text-amber">
                  Unsaved changes
                </span>
              )}
            </div>
            <textarea
              rows={12}
              value={editorContent}
              onChange={(e) => setEditorContent(e.target.value)}
              className="w-full resize-y rounded-lg border border-border-subtle bg-canvas p-3 font-mono text-xs leading-relaxed text-primary focus:border-border-strong focus:outline-none"
            />
          </div>

          <div className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3.5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Access & Privacy
            </div>
            <div className="flex items-center justify-between">
              <span className="text-secondary">Authorized agents read</span>
              <PolicyBadge policy="allowed" />
            </div>
            <div className="flex items-center justify-between">
              <span className="text-secondary">External cloud sync</span>
              <PolicyBadge policy="denied" />
            </div>
          </div>
        </div>
      )}
    </InspectorPanel>
  );
}
