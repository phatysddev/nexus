import type { AgentSummary, Project, TaskPriority, TaskStatus } from "../../types";

export interface TasksViewProps {
  projects: Project[];
  agents: AgentSummary[];
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  localOnlyActive: boolean;
  onOpenSettings: (section: "preferences" | "runtime") => void;
  onOpenChat: (prompt?: string) => void;
  onOpenApprovals: (approvalId?: number) => void;
  onRefreshApprovals: () => Promise<void>;
}

export type TasksViewMode = "board" | "list" | "backlog" | "sprint";

export const VIEW_MODES: Array<{ id: TasksViewMode; label: string }> = [
  { id: "board", label: "Board" },
  { id: "list", label: "List" },
  { id: "backlog", label: "Backlog" },
  { id: "sprint", label: "Sprint" },
];

export const BOARD_COLUMNS: Array<{
  id: TaskStatus;
  label: string;
  dotClass: string;
}> = [
  { id: "todo", label: "To Do", dotClass: "bg-muted" },
  { id: "in_progress", label: "In Progress", dotClass: "bg-mint" },
  { id: "blocked", label: "Blocked", dotClass: "bg-amber" },
  { id: "in_review", label: "In Review", dotClass: "bg-mint" },
  { id: "done", label: "Done", dotClass: "bg-mint" },
];

export const STATUS_LABEL: Record<TaskStatus, string> = {
  todo: "To Do",
  in_progress: "In Progress",
  blocked: "Blocked",
  in_review: "In Review",
  awaiting_approval: "Waiting for approval",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
};

export function statusTone(
  status: TaskStatus,
): "neutral" | "mint" | "amber" | "danger" {
  switch (status) {
    case "in_progress":
    case "in_review":
    case "done":
      return "mint";
    case "blocked":
    case "awaiting_approval":
      return "amber";
    case "failed":
    case "cancelled":
      return "danger";
    default:
      return "neutral";
  }
}

export function priorityTone(
  priority: TaskPriority,
): "neutral" | "amber" | "danger" {
  switch (priority) {
    case "high":
      return "danger";
    case "medium":
      return "amber";
    default:
      return "neutral";
  }
}

export function priorityDotClass(priority: TaskPriority): string {
  switch (priority) {
    case "high":
      return "bg-danger";
    case "medium":
      return "bg-amber";
    default:
      return "bg-muted";
  }
}

export function nextCycleStatus(status: TaskStatus): TaskStatus {
  switch (status) {
    case "todo":
      return "in_progress";
    case "in_progress":
      return "in_review";
    case "in_review":
      return "done";
    case "blocked":
    case "awaiting_approval":
      return "in_progress";
    default:
      return "todo";
  }
}

export function formatDueMeta(
  dueDate?: string | null,
): { label: string; tone: "danger" | "amber" | "muted" } | null {
  if (!dueDate) return null;
  const parsed = new Date(`${dueDate}T00:00:00`);
  if (Number.isNaN(parsed.getTime())) {
    return { label: dueDate, tone: "muted" };
  }
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const diffDays = Math.round((parsed.getTime() - today.getTime()) / 86_400_000);
  const label = new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
  }).format(parsed);
  if (diffDays < 0) return { label, tone: "danger" };
  if (diffDays === 0) return { label: "Today", tone: "amber" };
  return { label, tone: "muted" };
}

export function shortenHomePath(path: string): string {
  return path.replace(/^\/(?:Users|home)\/[^/]+/, "~");
}

export function defaultGoalSuggestion(project?: Project | null): string {
  if (project?.name?.trim()) {
    return `Run a read-only security audit on ${project.name.trim()} and prepare a summary report.`;
  }
  return "Run a read-only security audit on the selected project and prepare a summary report.";
}
