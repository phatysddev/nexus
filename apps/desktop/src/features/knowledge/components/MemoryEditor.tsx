import { X } from "lucide-react";
import { type BrainScope } from "../../../types";
import { type KnowledgeModel } from "../hooks/useKnowledge";

export function MemoryEditor({ model }: { model: KnowledgeModel }) {
  const {
    setCreating, setNewScope, newScope, newFilename,
    setNewFilename, newContent, setNewContent, busy,
    handleCreateMemory,
  } = model;
  return (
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
  );
}
