import { Folder, FolderGit2, FolderSearch, GitBranch, Layers } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { collapseHomePath } from "../../../lib/format";
import type { Project } from "../../../types";
import { PERMISSION_META } from "../permissionMeta";

interface ProjectEmptyStateProps {
  project: Project;
  runtimeOnline: boolean;
  onSelectPrompt: (prompt: string) => void;
}

export function ProjectEmptyState({
  project,
  runtimeOnline,
  onSelectPrompt,
}: ProjectEmptyStateProps) {
  const Icon = project.gitConnected ? FolderGit2 : Folder;
  const permission = PERMISSION_META[project.permissionMode ?? "ask"];
  const collapsedPath = collapseHomePath(project.rootPath);

  const starters = [
    project.gitConnected
      ? { label: "Inspect git status", icon: GitBranch }
      : { label: "List project files", icon: FolderSearch },
    { label: "Explore project files", icon: FolderSearch },
    { label: "Summarize structure", icon: Layers },
  ];

  return (
    <section
      aria-labelledby="project-welcome"
      className="mx-auto my-auto w-full max-w-xl py-6"
    >
      <div className="flex flex-col items-center text-center">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl border border-border-subtle bg-surface text-mint highlight-top">
          <Icon className="h-5 w-5" strokeWidth={1.75} />
        </div>
        <h1
          id="project-welcome"
          className="mt-3 text-lg font-semibold tracking-tight text-primary"
        >
          {project.name}
        </h1>
        <p className="mt-1 max-w-md truncate font-mono text-[11.5px] text-muted">
          Scoped to {collapsedPath} · {permission.label}
        </p>
        {!runtimeOnline && (
          <StatusPill tone="danger" dot label="Local runtime offline" className="mt-2" />
        )}
      </div>

      <ul className="mt-4 flex flex-wrap justify-center gap-2">
        {starters.map(({ label, icon: StarterIcon }) => (
          <li key={label}>
            <button
              type="button"
              onClick={() => onSelectPrompt(label)}
              className="inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface px-2.5 py-1.5 text-left text-[11px] text-secondary transition-colors hover:border-border-strong hover:text-primary focus-visible:outline-2 focus-visible:outline-mint"
            >
              <StarterIcon aria-hidden="true" size={13} strokeWidth={1.75} className="shrink-0 text-muted" />
              {label}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
