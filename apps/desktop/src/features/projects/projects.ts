import type { MemoryEntry, Project, WorkspaceAccess } from "../../types";

export interface ProjectsViewProps {
  projects: Project[];
  memories: MemoryEntry[];
  onRefreshProjects: () => Promise<void>;
  onRefreshMemories: () => Promise<void>;
}

export const ACCESS_META: Record<
  WorkspaceAccess,
  { label: string; hint: string; tone: "mint" | "amber" | "danger" }
> = {
  read_only: {
    label: "Read-only",
    hint: "Enforces read-only inspection; direct mutations denied.",
    tone: "mint",
  },
  worktree: {
    label: "Isolated Worktree",
    hint: "Edits stay on a separate branch. The agent never edits your main checkout directly.",
    tone: "amber",
  },
  direct: {
    label: "Direct Write",
    hint: "Scoped directly to repository root; use with explicit approval.",
    tone: "danger",
  },
};
