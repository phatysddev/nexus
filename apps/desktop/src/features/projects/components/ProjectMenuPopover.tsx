import { useState } from "react";
import { Check, Copy, Cpu, GitBranch, SquarePen, Trash2 } from "lucide-react";
import { Select, type SelectOption } from "../../../components/ui";
import { collapseHomePath } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import type { Project, ProjectPermissionMode } from "../../../types";
import { formatCompactRelativeTime } from "../../chat/chatPersistence";
import type { ChatModel } from "../../chat/hooks/useChat";
import { permissionSelectOptions } from "../permissionMeta";

interface ProjectMenuPopoverProps {
  project: Project;
  model: ChatModel;
  updatingPermission: boolean;
  removingProject: boolean;
  onChangePermission: (mode: ProjectPermissionMode) => Promise<void>;
  onRemoveProject: () => Promise<void>;
  onClose: () => void;
}

export function ProjectMenuPopover({
  project,
  model,
  updatingPermission,
  removingProject,
  onChangePermission,
  onRemoveProject,
  onClose,
}: ProjectMenuPopoverProps) {
  const [copiedPath, setCopiedPath] = useState(false);
  const [confirmThreadId, setConfirmThreadId] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const collapsedPath = collapseHomePath(project.rootPath);

  const modelOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto",
      description: model.localOnlyActive ? "Local inference" : "Uses configured default",
      badge: model.localOnlyActive ? "local" : "auto",
      icon: <Cpu className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...model.modelChoices.map((choice) => {
      const slash = choice.indexOf("/");
      return slash > 0
        ? { value: choice, label: choice.slice(slash + 1), description: choice, mono: true }
        : { value: choice, label: choice, mono: true };
    }),
  ];

  async function handleCopyPath() {
    try {
      await navigator.clipboard.writeText(collapsedPath);
      setCopiedPath(true);
      window.setTimeout(() => setCopiedPath(false), 1500);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  }

  return (
    <div className="flex max-h-[calc(100vh-72px)] flex-col overflow-hidden">
      <div className="border-b border-border-subtle p-2">
        <button
          type="button"
          disabled={model.sending}
          onClick={() => {
            model.handleNewChat();
            onClose();
          }}
          className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
        >
          <SquarePen className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <span>New chat</span>
        </button>
      </div>

      <div className="max-h-[200px] space-y-0.5 overflow-y-auto border-b border-border-subtle p-2">
        <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
          Project threads
        </div>
        {model.threads.length === 0 ? (
          <div className="px-2.5 py-3 text-xs text-muted">
            {model.threadsLoading ? "Loading threads..." : "No threads in this project yet"}
          </div>
        ) : (
          model.threads.map((thread) => {
            const isActive = thread.id === model.conversationId;
            const cleanTitle = redactSecrets(thread.title);
            const rel = formatCompactRelativeTime(thread.lastActivityAt);
            const confirming = confirmThreadId === thread.id;
            return (
              <div
                key={thread.id}
                className={`group relative flex items-center gap-1 rounded-lg transition-colors ${
                  isActive ? "bg-mint-bg" : "hover:bg-surface-elevated"
                }`}
              >
                <button
                  type="button"
                  disabled={model.sending}
                  onClick={() => {
                    setConfirmThreadId(null);
                    void model.handleSwitchThread(thread.id);
                    onClose();
                  }}
                  className="min-w-0 flex-1 px-2.5 py-1.5 text-left disabled:opacity-50"
                >
                  <div className={`truncate text-xs font-medium ${isActive ? "text-primary" : "text-secondary group-hover:text-primary"}`}>
                    {cleanTitle}
                  </div>
                  {rel && (
                    <div className="font-mono text-[10.5px] tabular-nums text-muted">
                      {rel}
                    </div>
                  )}
                </button>
                {confirming ? (
                  <button
                    type="button"
                    onClick={() => {
                      setConfirmThreadId(null);
                      void model.handleDeleteThread(thread.id);
                    }}
                    onBlur={() => setConfirmThreadId(null)}
                    className="mr-1 shrink-0 rounded-md bg-danger-bg px-2 py-0.5 text-[10.5px] font-medium text-danger"
                  >
                    Delete?
                  </button>
                ) : (
                  <button
                    type="button"
                    aria-label={`Delete ${cleanTitle}`}
                    onClick={() => setConfirmThreadId(thread.id)}
                    className="mr-1 flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted opacity-0 transition-opacity hover:bg-danger-bg hover:text-danger focus-visible:opacity-100 group-hover:opacity-100"
                  >
                    <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                  </button>
                )}
              </div>
            );
          })
        )}
      </div>

      <div className="space-y-3 overflow-y-auto p-3.5">
        <div className="px-0.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
          Project settings
        </div>

        <button
          type="button"
          onClick={() => void handleCopyPath()}
          className="flex w-full items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 py-1.5 text-left transition-colors hover:border-border-strong"
          title="Copy working directory path"
        >
          <span className="truncate font-mono text-[11px] text-secondary">{collapsedPath}</span>
          {copiedPath ? (
            <Check className="h-3.5 w-3.5 shrink-0 text-mint" strokeWidth={1.75} />
          ) : (
            <Copy className="h-3.5 w-3.5 shrink-0 text-muted" strokeWidth={1.75} />
          )}
        </button>

        {project.gitConnected && project.gitBranch && (
          <div className="flex items-center gap-1.5 px-0.5 font-mono text-[11px] text-secondary">
            <GitBranch className="h-3.5 w-3.5 shrink-0 text-mint" strokeWidth={1.75} />
            <span className="truncate">{project.gitBranch}</span>
          </div>
        )}

        <div className="space-y-1">
          <label htmlFor="project-permission-select" className="block text-[11px] font-medium text-secondary">
            Permission level
          </label>
          <Select
            id="project-permission-select"
            ariaLabel="Permission level"
            size="sm"
            value={project.permissionMode ?? "ask"}
            disabled={updatingPermission}
            onChange={(value) => void onChangePermission(value as ProjectPermissionMode)}
            options={permissionSelectOptions()}
          />
        </div>

        <div className="space-y-1">
          <label htmlFor="project-model-select" className="block text-[11px] font-medium text-secondary">
            Model
          </label>
          <Select
            id="project-model-select"
            ariaLabel="Select Model"
            size="sm"
            value={model.selectedModel}
            disabled={model.sending}
            onChange={model.setSelectedModel}
            options={modelOptions}
          />
        </div>

        <div className="border-t border-border-subtle pt-2.5">
          {confirmRemove ? (
            <div className="space-y-2 rounded-lg border border-danger/30 bg-danger-bg p-2.5">
              <p className="text-[11px] leading-relaxed text-danger">
                Remove from NEXUS? Files on disk will not be deleted.
              </p>
              <div className="flex justify-end gap-1.5">
                <button
                  type="button"
                  disabled={removingProject}
                  onClick={() => setConfirmRemove(false)}
                  className="rounded-md px-2 py-1 text-[11px] text-secondary hover:text-primary"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={removingProject}
                  onClick={() => void onRemoveProject()}
                  className="rounded-md bg-danger px-2 py-1 text-[11px] font-medium text-danger-text disabled:opacity-50"
                >
                  {removingProject ? "Removing..." : "Remove"}
                </button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmRemove(true)}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs text-muted transition-colors hover:bg-danger-bg hover:text-danger"
            >
              <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Remove project</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
