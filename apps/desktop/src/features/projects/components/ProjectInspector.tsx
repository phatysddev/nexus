import { BookOpen, Bot, Edit3, GitBranch, Trash2 } from "lucide-react";
import { Button, InspectorPanel, StatusPill } from "../../../components/ui";
import { type ProjectsModel } from "../hooks/useProjects";
import { ACCESS_META } from "../projects";

import { ActiveWorktrees } from "./ActiveWorktrees";

export function ProjectInspector({ model }: { model: ProjectsModel }) {
  const {
    activeProject,
    deleting,
    error,
    openEditModal,
    handleDeleteProject,
  } = model;

  const access = activeProject ? ACCESS_META[activeProject.defaultAccess] : null;

  return (
    <InspectorPanel
      title={activeProject ? activeProject.name : "Project Inspector"}
      subtitle={activeProject ? `#${activeProject.id}` : "Select a project"}
      footer={
        activeProject && (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => openEditModal(activeProject)}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
            >
              <Edit3 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Edit policy</span>
            </button>
            <Button
              variant="dismiss"
              disabled={deleting}
              onClick={() => void handleDeleteProject(activeProject)}
              title="Unregister project"
            >
              <Trash2 className="h-4 w-4 text-danger" strokeWidth={1.75} />
            </Button>
          </div>
        )
      }
    >
      {error && (
        <div className="mb-3 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {error}
        </div>
      )}

      {!activeProject ? (
        <p className="text-[13px] text-secondary">
          Select a project to inspect its local workspace path, Git branch,
          linked External Agents, and Personal Brain context.
        </p>
      ) : (
        <div className="space-y-5 text-[13px]">
          <ActiveWorktrees key={activeProject.id} projectId={activeProject.id} />
          <p className="leading-relaxed text-secondary">
            {activeProject.description || "No project description provided."}
          </p>

          <dl className="space-y-2.5 rounded-xl border border-border-subtle bg-canvas p-3.5 text-xs">
            <div>
              <dt className="text-muted">Workspace Path</dt>
              <dd className="mt-0.5 break-all font-mono text-[11px] text-primary">
                {activeProject.rootPath}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Git Repository</dt>
              <dd className="flex items-center gap-1.5">
                {activeProject.gitConnected ? (
                  <StatusPill
                    tone="mint"
                    label={activeProject.gitBranch ?? "Connected"}
                  />
                ) : (
                  <StatusPill tone="neutral" label="Not initialized" dot={false} />
                )}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Default Access</dt>
              <dd>
                {access && (
                  <StatusPill tone={access.tone} label={access.label} dot={false} />
                )}
              </dd>
            </div>
          </dl>

          {access && (
            <div className="rounded-xl border border-border-subtle bg-canvas p-3 text-xs text-secondary">
              <div className="flex items-center gap-1.5 font-medium text-primary">
                <GitBranch className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
                Isolation Boundary
              </div>
              <p className="mt-1 leading-relaxed text-muted">{access.hint}</p>
            </div>
          )}

          <div>
            <div className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
              <BookOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
              Brain Context
            </div>
            {activeProject.brainDoc ? (
              <span className="inline-block rounded-full border border-border-subtle bg-canvas px-2.5 py-0.5 font-mono text-[11px] text-mint">
                {activeProject.brainDoc}
              </span>
            ) : (
              <p className="text-xs text-muted">No linked project Markdown doc.</p>
            )}
          </div>

          <div>
            <div className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
              <Bot className="h-3.5 w-3.5" strokeWidth={1.75} />
              Linked Agents ({activeProject.linkedAgents.length})
            </div>
            {activeProject.linkedAgents.length === 0 ? (
              <p className="text-xs text-muted">
                No agents bound to this project yet.
              </p>
            ) : (
              <div className="flex flex-wrap gap-1.5">
                {activeProject.linkedAgents.map((agent) => (
                  <span
                    key={agent}
                    className="rounded-full border border-mint/30 bg-mint-bg px-2.5 py-0.5 font-mono text-[11px] text-mint"
                  >
                    @{agent}
                  </span>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </InspectorPanel>
  );
}
