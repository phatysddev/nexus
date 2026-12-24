import { useEffect, useRef, useState } from "react";
import { FolderOpen, X } from "lucide-react";
import { collapseHomePath } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import type { Project, ProjectPermissionMode } from "../../../types";
import { isTauriRuntime, pickDirectory, saveProject } from "../api";
import { basenameFromPath } from "../permissionMeta";
import { ProjectPermissionField } from "./ProjectPermissionField";

interface CreateProjectOverlayProps {
  onClose: () => void;
  onCreated: (project: Project) => void;
}

export function CreateProjectOverlay({
  onClose,
  onCreated,
}: CreateProjectOverlayProps) {
  const [name, setName] = useState("");
  const [rootPath, setRootPath] = useState("");
  const [pathInput, setPathInput] = useState("");
  const [permissionMode, setPermissionMode] = useState<ProjectPermissionMode>("ask");
  const [picking, setPicking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const nameInputRef = useRef<HTMLInputElement>(null);
  const hasCustomName = useRef(false);

  const picker = useRef<AbortController>(null);

  useEffect(() => {
    nameInputRef.current?.focus();
    return () => picker.current?.abort();
  }, []);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape" && !saving) {
        event.preventDefault();
        onClose();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, saving]);

  function suggestName(path: string) {
    const basename = basenameFromPath(path);
    if (!hasCustomName.current) setName(["~", ".", ".."].includes(basename) ? "" : basename);
  }

  async function handlePickFolder() {
    if (picker.current) return;
    if (!isTauriRuntime()) return setError("Folder picker requires the desktop runtime.");
    const controller = new AbortController();
    picker.current = controller;
    setPicking(true);
    setError(null);
    try {
      const selected = await pickDirectory(controller.signal);
      if (selected && !controller.signal.aborted) {
        setRootPath(selected);
        setPathInput(collapseHomePath(selected));
        suggestName(selected);
      }
    } catch (err) {
      if (!controller.signal.aborted) setError(redactSecrets(String(err)));
    } finally {
      if (picker.current === controller) {
        picker.current = null;
        if (!controller.signal.aborted) setPicking(false);
      }
    }
  }

  function stopPicking() {
    const controller = picker.current;
    picker.current = null;
    controller?.abort();
    setPicking(false);
  }

  async function handleCreate() {
    if (!rootPath.trim() || saving) return;
    stopPicking();
    setSaving(true);
    setError(null);
    try {
      onCreated(
        await saveProject({
          name: name.trim(),
          rootPath,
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

  const canCreate = rootPath.trim().length > 0 && !saving;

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
            <div role="alert" className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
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
              onChange={(event) => {
                hasCustomName.current = Boolean(event.target.value.trim());
                setName(event.target.value);
              }}
              placeholder="my-project"
              disabled={saving}
              className="h-9 w-full rounded-lg border border-[var(--border-subtle)] bg-surface-recessed px-3 text-[13px] text-primary placeholder:text-muted focus:border-mint/50 focus:outline-none disabled:opacity-50"
            />
          </div>

          <div>
            <label htmlFor="create-project-path" className="mb-1.5 block text-xs font-medium text-secondary">
              Working directory
            </label>
            <div className="flex items-center gap-2">
              <input
                id="create-project-path"
                type="text"
                value={pathInput}
                placeholder="~/workspace/project"
                disabled={saving}
                spellCheck={false}
                onChange={(event) => {
                  const path = event.target.value;
                  if (picker.current) stopPicking();
                  setPathInput(path);
                  setRootPath(path);
                  setError(null);
                }}
                onBlur={() => {
                  setPathInput(collapseHomePath(rootPath));
                  suggestName(rootPath);
                }}
                className="h-9 min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted focus:border-mint/50 focus:outline-none disabled:opacity-50"
              />
              <button
                type="button"
                disabled={picking || saving}
                onClick={() => void handlePickFolder()}
                className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 text-xs text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
              >
                <FolderOpen className="size-4" strokeWidth={1.75} />
                {picking ? "Opening picker…" : "Choose folder…"}
              </button>
            </div>
          </div>

          <ProjectPermissionField
            value={permissionMode}
            disabled={saving}
            onChange={setPermissionMode}
          />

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
