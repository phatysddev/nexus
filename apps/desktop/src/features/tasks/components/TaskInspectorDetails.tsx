import { ExternalLink, FileText } from "lucide-react";
import { collapseHomePath } from "../../../lib/format";
import type { Project, SprintRecord, TaskRecord } from "../../../types";

export function TaskInspectorDetails({ task, projects, sprints, onRevealArtifact }: {
  task: TaskRecord;
  projects: Project[];
  sprints: SprintRecord[];
  onRevealArtifact: (path: string) => Promise<unknown>;
}) {
  const project = projects.find((p) => p.id === task.projectId) ?? null;
  const sprint = sprints.find((s) => s.id === task.sprintId) ?? null;
  const agent = task.assigneeId ?? task.assignedAgentId;

  const artifactPath = task.outputArtifactPath;
  return (
    <>
      {/* 2-column hairline metadata */}
      <dl className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
        <MetaRow label="Project" value={project?.name ?? "None"} />
        <MetaRow label="Assignee" value={agent ? `@${agent}` : "Owner"} mono={Boolean(agent)} />
        <MetaRow label="Due date" value={task.dueDate ?? "—"} mono />
        <MetaRow label="Sprint" value={sprint?.name ?? "Backlog"} />
        {project?.rootPath && (
          <MetaRow label="Workspace" value={collapseHomePath(project.rootPath)} mono truncate />
        )}
      </dl>

      {/* Artifacts (conditional) */}
      {artifactPath && (
        <section className="space-y-2">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Artifact
          </div>
          <button
            type="button"
            onClick={() => void onRevealArtifact(artifactPath)}
            className="flex w-full items-center justify-between gap-2 rounded-xl border border-border-subtle bg-surface px-3 py-2 text-left hover:bg-surface-elevated"
          >
            <span className="flex min-w-0 items-center gap-2">
              <FileText className="size-4 shrink-0 text-mint" strokeWidth={1.75} />
              <span className="truncate font-mono text-[11px] text-primary">
                {collapseHomePath(artifactPath)}
              </span>
            </span>
            <ExternalLink className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
          </button>
        </section>
      )}
    </>
  );
}

function MetaRow({ label, value, mono, truncate }: { label: string; value: string; mono?: boolean; truncate?: boolean }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <dt className="shrink-0 text-muted">{label}</dt>
      <dd className={`min-w-0 text-right text-primary ${mono ? "font-mono text-[11px] tabular-nums" : ""} ${truncate ? "truncate" : ""}`} title={truncate ? value : undefined}>
        {value}
      </dd>
    </div>
  );
}
