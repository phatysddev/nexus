import { useEffect, useState } from "react";
import {
  BookOpen,
  FileText,
  Plus,
  RefreshCw,
  Save,
  Search,
  Trash2,
  X,
} from "lucide-react";
import {
  type BrainScope,
  type MemoryEntry,
  deleteMemory,
  isTauriRuntime,
  saveMemory,
} from "../lib/nexus";
import { InspectorPanel, PolicyBadge, StatusPill } from "../components/ui";

interface KnowledgeViewProps {
  memories: MemoryEntry[];
  configDir?: string | null;
  onRefreshMemories: () => Promise<void>;
}

type MemoryTab = "all" | BrainScope;

const TABS: Array<{ id: MemoryTab; label: string }> = [
  { id: "all", label: "All Memories" },
  { id: "personal", label: "Personal" },
  { id: "agents", label: "Agents" },
  { id: "projects", label: "Projects" },
];

function formatUnix(ts: number): string {
  if (!ts) return "Unknown";
  return new Intl.DateTimeFormat("en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(ts * 1000));
}

export function KnowledgeView({
  memories,
  configDir,
  onRefreshMemories,
}: KnowledgeViewProps) {
  const [tab, setTab] = useState<MemoryTab>("all");
  const [search, setSearch] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(
    () => memories[0]?.path ?? null,
  );
  const [editorContent, setEditorContent] = useState("");
  const [creating, setCreating] = useState(false);
  const [newScope, setNewScope] = useState<BrainScope>("personal");
  const [newFilename, setNewFilename] = useState("");
  const [newContent, setNewContent] = useState("# New Memory\n\n");
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const brainDirDisplay = configDir
    ? `${configDir.replace(/\/+$/, "")}/brain/`
    : "~/.config/nexus/brain/";

  const scopeCounts: Record<MemoryTab, number> = {
    all: memories.length,
    personal: memories.filter((m) => m.scope === "personal").length,
    agents: memories.filter((m) => m.scope === "agents").length,
    projects: memories.filter((m) => m.scope === "projects").length,
  };

  const filtered = memories.filter((m) => {
    if (tab !== "all" && m.scope !== tab) return false;
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      m.path.toLowerCase().includes(q) ||
      m.title.toLowerCase().includes(q) ||
      m.content.toLowerCase().includes(q)
    );
  });

  const activeEntry =
    filtered.find((m) => m.path === selectedPath) ?? filtered[0] ?? null;

  useEffect(() => {
    setEditorContent(activeEntry?.content ?? "");
    setConfirmingDelete(false);
  }, [activeEntry?.path, activeEntry?.content]);

  function handleToggleCreate() {
    setError(null);
    setCreating((prev) => {
      const next = !prev;
      if (next && tab !== "all") {
        setNewScope(tab);
      }
      return next;
    });
  }

  async function handleSaveExisting() {
    if (!activeEntry) return;
    if (!isTauriRuntime()) {
      setError("Saving memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await saveMemory({
        path: activeEntry.path,
        content: editorContent,
      });
      await onRefreshMemories();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateMemory(e: React.FormEvent) {
    e.preventDefault();
    if (!newFilename.trim()) return;
    if (!isTauriRuntime()) {
      setError("Creating memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      const created = await saveMemory({
        scope: newScope,
        filename: newFilename.trim(),
        content: newContent,
      });
      await onRefreshMemories();
      if (tab !== "all" && tab !== newScope) {
        setTab(newScope);
      }
      setSelectedPath(created.path);
      setCreating(false);
      setNewFilename("");
      setNewContent("# New Memory\n\n");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleDelete() {
    if (!activeEntry) return;
    if (!isTauriRuntime()) {
      setError("Deleting memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await deleteMemory(activeEntry.path);
      setConfirmingDelete(false);
      setSelectedPath(null);
      await onRefreshMemories();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const dirty = Boolean(activeEntry && editorContent !== activeEntry.content);

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* Center Master List */}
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
              <button
                type="button"
                onClick={() => void onRefreshMemories()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
                Refresh
              </button>
              <button
                type="button"
                onClick={handleToggleCreate}
                className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90"
              >
                <Plus className="h-4 w-4" strokeWidth={1.75} />
                <span>Add memory</span>
              </button>
            </div>
          </div>

          {error && (
            <div className="mt-4 rounded-lg border border-danger/30 bg-danger-bg px-3.5 py-2 text-xs text-danger">
              {error}
            </div>
          )}

          {/* Create Memory Inline Drawer */}
          {creating && (
            <form
              onSubmit={(e) => void handleCreateMemory(e)}
              className="mt-5 space-y-3 rounded-xl border border-border-strong bg-surface p-4"
            >
              <div className="flex items-center justify-between">
                <span className="text-sm font-medium text-primary">
                  New Markdown Memory
                </span>
                <button
                  type="button"
                  onClick={() => setCreating(false)}
                  className="rounded-lg p-1 text-muted hover:text-primary"
                >
                  <X className="h-4 w-4" strokeWidth={1.75} />
                </button>
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <select
                  aria-label="Memory scope"
                  value={newScope}
                  onChange={(e) => setNewScope(e.target.value as BrainScope)}
                  className="rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs text-primary outline-none"
                >
                  <option value="personal">Personal</option>
                  <option value="agents">Agents</option>
                  <option value="projects">Projects</option>
                </select>
                <input
                  type="text"
                  required
                  value={newFilename}
                  onChange={(e) => setNewFilename(e.target.value)}
                  placeholder="coding-style.md"
                  className="rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong sm:col-span-2"
                />
              </div>

              <textarea
                rows={4}
                value={newContent}
                onChange={(e) => setNewContent(e.target.value)}
                className="w-full rounded-lg border border-border-subtle bg-canvas p-3 font-mono text-xs text-primary outline-none focus:border-border-strong"
              />

              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setCreating(false)}
                  className="rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-secondary hover:text-primary"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={busy || !newFilename.trim()}
                  className="rounded-lg bg-mint px-3.5 py-1.5 text-xs font-semibold text-mint-text disabled:opacity-50"
                >
                  {busy ? "Saving…" : "Save memory"}
                </button>
              </div>
            </form>
          )}

          {/* Scope Tabs & Search */}
          <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
            <div className="flex items-center gap-1">
              {TABS.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTab(t.id)}
                  className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors ${
                    tab === t.id
                      ? "bg-mint-bg text-primary"
                      : "text-secondary hover:bg-surface-elevated hover:text-primary"
                  }`}
                >
                  <span>{t.label}</span>
                  <span className="rounded-full bg-surface px-1.5 py-0.5 text-[10px] tabular-nums text-muted">
                    {scopeCounts[t.id]}
                  </span>
                </button>
              ))}
            </div>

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

          {/* Memory List */}
          {filtered.length === 0 ? (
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

      {/* Right Memory Inspector */}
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
                      className="rounded bg-danger px-2.5 py-1 text-[11px] font-semibold text-white hover:opacity-90 disabled:opacity-50"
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
                  {formatUnix(activeEntry.updatedAtUnix)}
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
    </div>
  );
}
