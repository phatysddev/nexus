import { FolderGit2, FolderKanban, Plus, Search, Shield } from "lucide-react";
import { Button, StatusPill } from "../../../components/ui";
import { type ProjectsModel } from "../hooks/useProjects";
import { ACCESS_META } from "../projects";

export function ProjectList({ model }: { model: ProjectsModel }) {
  const {
    filteredProjects,
    activeProject,
    search,
    setSearch,
    setSelectedId,
    openCreateModal,
  } = model;

  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      <div className="border-b border-border-subtle px-6 py-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Projects
            </h1>
            <p className="mt-0.5 text-[13px] text-secondary">
              Scoped local repositories, Git status, and Personal Brain context links.
            </p>
          </div>
          <Button variant="primary" onClick={openCreateModal}>
            <Plus className="h-4 w-4" strokeWidth={2} />
            <span>Register project</span>
          </Button>
        </div>

        <div className="relative mt-4">
          <Search
            className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-muted"
            strokeWidth={1.75}
          />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Filter projects by name, path, or description…"
            className="w-full rounded-lg border border-border-subtle bg-surface py-1.5 pr-3 pl-8 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
          />
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-6 py-4">
        {filteredProjects.length === 0 ? (
          <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <FolderKanban
              className="mx-auto h-6 w-6 text-muted"
              strokeWidth={1.75}
            />
            <p className="mt-3 text-sm font-medium text-primary">
              {search ? "No matching projects" : "No projects linked yet"}
            </p>
            <p className="mt-1 text-[13px] text-secondary">
              Register a local repository (e.g. Proovexa) to enforce read-only
              audit boundaries and link Personal Brain docs.
            </p>
          </div>
        ) : (
          <div className="space-y-2">
            {filteredProjects.map((project) => {
              const selected = activeProject?.id === project.id;
              const access = ACCESS_META[project.defaultAccess];
              return (
                <button
                  key={project.id}
                  type="button"
                  onClick={() => setSelectedId(project.id)}
                  className={`relative flex w-full items-start justify-between gap-4 rounded-xl border px-4 py-3.5 text-left transition-colors ${
                    selected
                      ? "border-mint/40 bg-surface-elevated"
                      : "border-border-subtle bg-surface hover:border-border-strong hover:bg-surface-elevated"
                  }`}
                >
                  {selected && (
                    <span className="absolute inset-y-2 left-0 w-0.5 rounded-r bg-mint" />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-medium text-primary">
                        {project.name}
                      </span>
                      <span className="font-mono text-[11px] text-muted">
                        #{project.id}
                      </span>
                      {project.gitConnected && (
                        <StatusPill
                          tone="mint"
                          label={project.gitBranch ?? "git"}
                          dot={false}
                        />
                      )}
                    </div>
                    <div className="mt-1 truncate font-mono text-[11px] text-secondary">
                      {project.rootPath}
                    </div>
                    {project.description && (
                      <p className="mt-1 line-clamp-1 text-xs text-muted">
                        {project.description}
                      </p>
                    )}
                  </div>

                  <div className="flex shrink-0 flex-col items-end gap-1.5">
                    <span className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-canvas px-2 py-0.5 text-[11px] text-secondary">
                      <Shield className="h-3 w-3 text-mint" strokeWidth={1.75} />
                      {access.label}
                    </span>
                    <span className="inline-flex items-center gap-1 text-[11px] text-muted">
                      <FolderGit2 className="h-3 w-3" strokeWidth={1.75} />
                      {project.linkedAgents.length} linked
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
