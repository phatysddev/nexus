import { useEffect, useRef, useState } from "react";
import { FolderOpen, X } from "lucide-react";
import { collapseHomePath } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import type { Project, ProjectPermissionMode } from "../../../types";
import { isTauriRuntime, pickDirectory, saveProject } from "../api";
import { basenameFromPath, PERMISSION_MODES } from "../permissionMeta";

interface CreateProjectOverlayProps {
  open: boolean;
  onClose: () => void;
  onCreated: (project: Project) => void;
}

export function CreateProjectOverlay({
  open,
  onClose,
  onCreated,
}: CreateProjectOverlayProps) {
  const [name, setName] = useState("");
  const [rootPath, setRootPath] = useState("");
  const [permissionMode, setPermissionMode] = useState<ProjectPermissionMode>("ask");
  const [picking, setPicking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const nameInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setName("");
    setRootPath("");
    setPermissionMode("ask");
    setError(null);
    const frame = requestAnimationFrame(() => nameInputRef.current?.focus());
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape" && !saving) {
        event.preventDefault();
        onClose();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, onClose, saving]);

  if (!open) return null;

  async function handlePickFolder() {
    if (!isTauriRuntime() || picking) return setError("Folder picker requires the desktop runtime.");
    setPicking(true);
    setError(null);
    try {
      const selected = await pickDirectory();
      if (selected) {
        setRootPath(selected);
        setName((current) => (current.trim() ? current : basenameFromPath(selected)));
      }
    } catch (err) {
      setError(redactSecrets(String(err)));
    } finally {
      setPicking(false);
    }
  }

  async function handleCreate() {
    const trimmedName = name.trim();
    const trimmedRoot = rootPath.trim();
    if (!trimmedName || !trimmedRoot || saving) return;
    setSaving(true);
    setError(null);
    try {
      onCreated(
        await saveProject({
          name: trimmedName,
          rootPath: trimmedRoot,
          permissionMode,
          defaultAccess: "direct",
          createBrainDoc: true,
        }),
      );
    } catch (err) {
      setError(redactSecrets(String(err)));
    } finally {
      setSaving(false);
    }
  }

  const canCreate = name.trim().length > 0 && rootPath.trim().length > 0 && !saving;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4 backdrop-blur-xs"
      onClick={() => !saving && onClose()}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="create-project-title"
        className="w-full max-w-[440px] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[var(--shadow-popover)]"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <h2 id="create-project-title" className="text-sm font-semibold text-primary">
            New project
          </h2>
          <button
            type="button"
            disabled={saving}
            onClick={onClose}
            aria-label="Close"
            className="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-surface-elevated hover:text-primary disabled:opacity-50"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        <form
          onSubmit={(event) => {
            event.preventDefault();
            void handleCreate();
          }}
          className="space-y-4 px-5 py-4"
        >
          {error && (
            <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
              {error}
            </div>
          )}

          <div>
            <label htmlFor="create-project-name" className="mb-1.5 block text-xs font-medium text-secondary">
              Project name
            </label>
            <input
              ref={nameInputRef}
              id="create-project-name"
              type="text"
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="my-project"
              disabled={saving}
              className="h-9 w-full rounded-lg border border-[var(--border-subtle)] bg-surface-recessed px-3 text-[13px] text-primary placeholder:text-muted focus:border-mint/50 focus:outline-none disabled:opacity-50"
            />
          </div>

          <div>
            <div className="mb-1.5 block text-xs font-medium text-secondary">Working directory</div>
            <button
              type="button"
              disabled={picking || saving}
              onClick={() => void handlePickFolder()}
              className="flex h-10 w-full items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-surface-recessed px-3 text-left transition-colors hover:border-border-strong disabled:opacity-50"
            >
              <span className="flex min-w-0 items-center gap-2">
                <FolderOpen className="h-4 w-4 shrink-0 text-muted" strokeWidth={1.75} />
                {rootPath ? (
                  <span className="truncate font-mono text-xs text-primary" title={collapseHomePath(rootPath)}>
                    {collapseHomePath(rootPath)}
                  </span>
                ) : (
                  <span className="text-xs text-muted">{picking ? "Opening picker..." : "Choose folder..."}</span>
                )}
              </span>
              {rootPath && <span className="shrink-0 text-[11px] font-medium text-mint">Change</span>}
            </button>
          </div>

          <div>
            <div className="mb-1.5 block text-xs font-medium text-secondary">Permission level</div>
            <div role="radiogroup" aria-label="Permission level" className="space-y-2">
              {PERMISSION_MODES.map((mode) => {
                const Icon = mode.icon;
                const active = permissionMode === mode.value;
                return (
                  <button
                    key={mode.value}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    disabled={saving}
                    onClick={() => setPermissionMode(mode.value)}
                    className={`flex w-full items-start gap-3 rounded-xl border px-3 py-2.5 text-left transition-colors disabled:opacity-50 ${
                      active
                        ? "border-mint/50 bg-mint-bg"
                        : "border-[var(--border-subtle)] bg-surface-recessed hover:border-border-strong"
                    }`}
                  >
                    <Icon
                      className={`mt-0.5 h-4 w-4 shrink-0 ${
                        active
                          ? "text-mint"
                          : mode.tone === "amber"
                            ? "text-amber"
                            : "text-muted"
                      }`}
                      strokeWidth={1.75}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="block text-xs font-medium text-primary">
                        {mode.label}
                      </span>
                      <span className="mt-0.5 block text-[11px] leading-relaxed text-secondary">
                        {mode.description}
                      </span>
                      {mode.caution && (
                        <span className="mt-1 block text-[11px] text-amber">
                          {mode.caution}
                        </span>
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="flex items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-3.5">
            <button
              type="button"
              disabled={saving}
              onClick={onClose}
              className="rounded-lg border border-[var(--border-subtle)] px-3.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={!canCreate}
              className="rounded-lg bg-mint px-3.5 py-1.5 text-xs font-medium text-mint-text transition-opacity hover:brightness-105 disabled:cursor-not-allowed disabled:opacity-45"
            >
              {saving ? "Creating..." : "Create project"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
