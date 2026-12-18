import {
  FolderKanban
} from "lucide-react";
import { InspectorPanel, MasterDetailLayout, StatusPill } from "../../components/ui";

export function ProjectsShellView() {
  return (
    <MasterDetailLayout>
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex items-center justify-between gap-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Projects
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Scoped local workspaces, git branches, and project context docs.
            </p>
          </div>
          <StatusPill tone="neutral" label="Local workspaces" />
        </div>

        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
          <FolderKanban
            className="mx-auto h-6 w-6 text-muted"
            strokeWidth={1.75}
          />
          <p className="mt-3 text-sm font-medium text-primary">
            No projects linked yet
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            Link local repositories to bind project Markdown context and
            external agent isolation boundaries.
          </p>
        </div>
      </div>

      <InspectorPanel
        title="Project Inspector"
        subtitle="Select a project to inspect"
      >
        <p className="text-[13px] text-secondary">
          Displays workspace path, active git branch, connected agents, and
          associated Personal Brain context files.
        </p>
      </InspectorPanel>
    </MasterDetailLayout>
  );
}
