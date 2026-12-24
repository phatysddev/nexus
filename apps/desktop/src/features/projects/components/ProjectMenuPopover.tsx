import { useState } from "react";
import {
  ArrowLeft,
  Check,
  ChevronRight,
  Copy,
  Cpu,
  GitBranch,
  History,
  SlidersHorizontal,
  SquarePen,
  Trash2,
} from "lucide-react";
import { Select, type SelectOption, StatusDot } from "../../../components/ui";
import { collapseHomePath } from "../../../lib/format";
import type { Project, ProjectPermissionMode } from "../../../types";
import type { ChatModel } from "../../chat/hooks/useChat";
import { permissionSelectOptions } from "../permissionMeta";

interface ProjectMenuPopoverProps {
  view: "main" | "advanced";
  project: Project;
  model: ChatModel;
  updatingPermission: boolean;
  removingProject: boolean;
  onOpenHistory: () => void;
  onOpenAdvanced: () => void;
  onBack: () => void;
  onChangePermission: (mode: ProjectPermissionMode) => Promise<void>;
  onRemoveProject: () => Promise<void>;
  onClose: () => void;
}

export function ProjectMenuPopover({
  view,
  project,
  model,
  updatingPermission,
  removingProject,
  onOpenHistory,
  onOpenAdvanced,
  onBack,
  onChangePermission,
  onRemoveProject,
  onClose,
}: ProjectMenuPopoverProps) {
  const [copiedPath, setCopiedPath] = useState(false);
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

  if (view === "advanced") {
    return (
      <div className="flex min-h-0 flex-col">
        <div className="flex items-center border-b border-border-subtle px-2 py-2">
          <button
            type="button"
            onClick={() => {
              setConfirmRemove(false);
              onBack();
            }}
            className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
          >
            <ArrowLeft className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Advanced</span>
          </button>
        </div>

        <div className="space-y-3 overflow-y-auto p-3">
          <div className="space-y-1.5">
            <label
              htmlFor="project-model-select"
              className="block text-[11px] font-medium text-secondary"
            >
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

          <div className="space-y-2 border-t border-border-subtle pt-3">
            <button
              type="button"
              onClick={() => void handleCopyPath()}
              className="flex w-full items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 py-1.5 text-left transition-colors hover:border-border-strong"
              title="Copy working directory path"
            >
              <span className="truncate font-mono text-[11px] text-secondary">
                {collapsedPath}
              </span>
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

  return (
    <div className="flex flex-col">
      <div className="space-y-0.5 p-1.5">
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

        <button
          type="button"
          onClick={onOpenHistory}
          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
        >
          <span className="flex items-center gap-2">
            <History className="h-4 w-4 text-secondary" strokeWidth={1.75} />
            <span>History</span>
          </span>
          <span className="flex items-center gap-1.5 text-muted">
            {model.threads.length > 0 && (
              <span className="font-mono text-[11px] tabular-nums">
                {model.threads.length}
              </span>
            )}
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
          </span>
        </button>
      </div>

      <div className="border-t border-border-subtle p-1.5">
        <div className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5">
          <label
            htmlFor="project-permission-select"
            className="shrink-0 text-xs font-medium text-muted"
          >
            Permission
          </label>
          <Select
            id="project-permission-select"
            ariaLabel="Permission level"
            size="sm"
            align="right"
            value={project.permissionMode ?? "ask"}
            disabled={updatingPermission}
            onChange={(value) =>
              void onChangePermission(value as ProjectPermissionMode)
            }
            options={permissionSelectOptions()}
            className="w-[144px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface-elevated/60"
          />
        </div>
      </div>

      <div className="border-t border-border-subtle p-1.5">
        <button
          type="button"
          onClick={onOpenAdvanced}
          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
        >
          <span className="flex items-center gap-2">
            <SlidersHorizontal
              className="h-4 w-4 text-secondary"
              strokeWidth={1.75}
            />
            <span>Advanced</span>
          </span>
          <span className="flex items-center gap-1.5 text-muted">
            {Boolean(model.selectedModel) && <StatusDot tone="mint" />}
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
          </span>
        </button>
      </div>
    </div>
  );
}
