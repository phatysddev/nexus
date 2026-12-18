import { FolderOpen, X } from "lucide-react";
import { Button, Modal } from "../../../components/ui";
import type { WorkspaceAccess } from "../../../types";
import { type ProjectsModel } from "../hooks/useProjects";
import { ACCESS_META } from "../projects";

export function ProjectModal({ model }: { model: ProjectsModel }) {
  const {
    modalOpen,
    editing,
    name,
    setName,
    rootPath,
    setRootPath,
    defaultAccess,
    setDefaultAccess,
    description,
    setDescription,
    brainDoc,
    setBrainDoc,
    createBrainDoc,
    setCreateBrainDoc,
    projectMemories,
    saving,
    error,
    closeModal,
    handleBrowseDirectory,
    handleSaveProject,
  } = model;

  if (!modalOpen) return null;

  return (
    <Modal variant="settings">
      <div className="w-full max-w-lg rounded-xl border border-border-strong bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between border-b border-border-subtle pb-3">
          <div>
            <h2 className="text-sm font-semibold text-primary">
              {editing ? `Edit ${editing.name}` : "Register Local Project"}
            </h2>
            <p className="text-xs text-secondary">
              Bind a local repository for External Agent workspace isolation.
            </p>
          </div>
          <button
            type="button"
            onClick={closeModal}
            className="rounded-lg p-1 text-muted hover:bg-surface-elevated hover:text-primary"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        <div className="mt-4 space-y-4 text-xs">
          {error && (
            <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-danger">
              {error}
            </div>
          )}

          <div>
            <label className="block font-medium text-secondary">Project Name</label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Proovexa"
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          </div>

          <div>
            <label className="block font-medium text-secondary">
              Local Root Directory
            </label>
            <div className="mt-1.5 flex gap-2">
              <input
                type="text"
                value={rootPath}
                onChange={(e) => setRootPath(e.target.value)}
                placeholder="/Users/you/Workspace/proovexa"
                className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
              />
              <Button variant="secondary" onClick={() => void handleBrowseDirectory()}>
                <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Browse…</span>
              </Button>
            </div>
          </div>

          <div>
            <label className="block font-medium text-secondary">
              Default Workspace Access
            </label>
            <div className="mt-1.5 grid grid-cols-3 gap-2">
              {(["read_only", "worktree", "direct"] as WorkspaceAccess[]).map((mode) => {
                const active = defaultAccess === mode;
                return (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setDefaultAccess(mode)}
                    className={`rounded-lg border px-3 py-2 text-left transition-colors ${
                      active
                        ? "border-mint/50 bg-mint-bg text-mint"
                        : "border-border-subtle bg-canvas text-secondary hover:border-border-strong hover:text-primary"
                    }`}
                  >
                    <div className="font-semibold">{ACCESS_META[mode].label}</div>
                  </button>
                );
              })}
            </div>
          </div>

          <div>
            <label className="block font-medium text-secondary">Description</label>
            <textarea
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Repository purpose, audit scope, or stack notes…"
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          </div>

          <div>
            <label className="block font-medium text-secondary">
              Personal Brain Context (optional)
            </label>
            <input
              type="text"
              list="project-brain-docs"
              value={brainDoc}
              onChange={(e) => setBrainDoc(e.target.value)}
              placeholder="projects/proovexa.md"
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
            <datalist id="project-brain-docs">
              {projectMemories.map((doc) => (
                <option key={doc.path} value={doc.path} />
              ))}
            </datalist>
            {!editing && (
              <label className="mt-2 flex items-center gap-2 text-secondary">
                <input
                  type="checkbox"
                  checked={createBrainDoc}
                  onChange={(e) => setCreateBrainDoc(e.target.checked)}
                  className="rounded border-border-strong bg-canvas"
                />
                <span>Create starter Markdown context under brain/projects/</span>
              </label>
            )}
          </div>
        </div>

        <div className="mt-5 flex justify-end gap-2 border-t border-border-subtle pt-4">
          <Button variant="secondary" onClick={closeModal}>
            Cancel
          </Button>
          <Button
            variant="primarySmall"
            disabled={saving || !name.trim() || !rootPath.trim()}
            onClick={() => void handleSaveProject()}
          >
            {saving ? "Saving…" : editing ? "Save changes" : "Register project"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
