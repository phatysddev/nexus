import { useEffect, useRef, useState } from "react";
import { Folder, FolderGit2, Menu } from "lucide-react";
import { NavHeader } from "../../../app/NavHeader";
import type { Project, ProjectPermissionMode } from "../../../types";
import { ChatHistoryPopoverView } from "../../chat/components/ChatHistoryPopoverView";
import type { ChatModel } from "../../chat/hooks/useChat";
import { PERMISSION_META } from "../permissionMeta";
import { ProjectMenuPopover } from "./ProjectMenuPopover";

type ProjectPopoverView = "main" | "history" | "advanced";

interface ProjectHeaderProps {
  project: Project;
  model: ChatModel;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  updatingPermission: boolean;
  removingProject: boolean;
  onChangePermission: (mode: ProjectPermissionMode) => Promise<void>;
  onRemoveProject: () => Promise<void>;
}

export function ProjectHeader({
  project,
  model,
  sidebarOpen,
  onToggleSidebar,
  updatingPermission,
  removingProject,
  onChangePermission,
  onRemoveProject,
}: ProjectHeaderProps) {
  const [open, setOpen] = useState(false);
  const [popoverView, setPopoverView] = useState<ProjectPopoverView>("main");
  const containerRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const Icon = project.gitConnected ? FolderGit2 : Folder;
  const permission = PERMISSION_META[project.permissionMode ?? "ask"];
  const { refreshThreads } = model;

  function closePopover() {
    setOpen(false);
    setPopoverView("main");
  }

  useEffect(() => {
    if (!open) {
      setPopoverView("main");
      return;
    }
    void refreshThreads();
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Element | null;
      if (target?.closest?.("[data-nexus-portal]")) return;
      if (!containerRef.current?.contains(target)) {
        setOpen(false);
        setPopoverView("main");
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (popoverView !== "main") {
        setPopoverView("main");
      } else {
        setOpen(false);
        buttonRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, popoverView, refreshThreads]);

  const dialogLabel =
    popoverView === "history"
      ? "Project conversation history"
      : popoverView === "advanced"
        ? "Advanced project options"
        : "Project options";

  return (
    <NavHeader
      sidebarOpen={sidebarOpen}
      onToggleSidebar={onToggleSidebar}
      left={
        <div className="flex min-w-0 items-center gap-2">
          <Icon className="h-4 w-4 shrink-0 text-muted" strokeWidth={1.75} />
          <span className="truncate text-[13px] font-medium text-primary">
            {project.name}
          </span>
          <button
            type="button"
            onClick={() => {
              setPopoverView("main");
              setOpen(true);
            }}
            title={`Permission level: ${permission.label}`}
            className={`shrink-0 rounded-full border px-2 py-0.5 text-[10.5px] font-medium transition-colors hover:border-border-strong ${
              permission.tone === "amber"
                ? "border-amber/30 bg-amber-bg text-amber"
                : "border-border-subtle bg-surface text-secondary"
            }`}
          >
            {permission.shortLabel}
          </button>
        </div>
      }
      menu={
        <div ref={containerRef} className="relative">
          <button
            ref={buttonRef}
            type="button"
            aria-label="Project options"
            aria-haspopup="dialog"
            aria-expanded={open}
            aria-controls="project-options"
            onClick={() => (open ? closePopover() : setOpen(true))}
            className={`flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
              open
                ? "bg-surface-elevated text-primary"
                : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            <Menu className="h-4 w-4" strokeWidth={1.75} />
          </button>
          {open && (
            <div
              id="project-options"
              role="dialog"
              aria-label={dialogLabel}
              className={`popover-surface absolute right-0 top-full mt-2 flex max-h-[calc(100vh-64px)] max-w-[calc(100vw-32px)] flex-col overflow-hidden rounded-2xl border border-border-subtle ${
                popoverView === "main" ? "w-[264px]" : "w-[304px]"
              }`}
            >
              {popoverView === "history" ? (
                <ChatHistoryPopoverView
                  model={model}
                  onBack={() => setPopoverView("main")}
                  onClose={closePopover}
                />
              ) : (
                <ProjectMenuPopover
                  view={popoverView}
                  project={project}
                  model={model}
                  updatingPermission={updatingPermission}
                  removingProject={removingProject}
                  onOpenHistory={() => {
                    void refreshThreads();
                    setPopoverView("history");
                  }}
                  onOpenAdvanced={() => setPopoverView("advanced")}
                  onBack={() => setPopoverView("main")}
                  onChangePermission={onChangePermission}
                  onRemoveProject={onRemoveProject}
                  onClose={closePopover}
                />
              )}
            </div>
          )}
        </div>
      }
    />
  );
}
