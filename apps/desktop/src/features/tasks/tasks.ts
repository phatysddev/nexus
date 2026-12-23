import type { Project, TaskPriority, TaskStatus } from "../../types";

export interface TasksViewProps {
  projects: Project[];
  onOpenApprovals: (approvalId?: number) => void;
  onRefreshApprovals: () => Promise<void>;
}

export type TasksViewMode = "board" | "list" | "backlog" | "sprint";

export const BOARD_COLUMNS: Array<{
  id: TaskStatus;
  label: string;
  tone: "neutral" | "mint" | "amber" | "danger";
}> = [
  { id: "todo", label: "To Do", tone: "neutral" },
  { id: "in_progress", label: "In Progress", tone: "mint" },
  { id: "blocked", label: "Blocked", tone: "amber" },
  { id: "in_review", label: "In Review", tone: "mint" },
  { id: "done", label: "Done", tone: "mint" },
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

export function defaultGoalSuggestion(project?: Project | null): string {
  if (project?.name?.trim()) {
    return `Run a read-only security audit on ${project.name.trim()} and prepare a summary report.`;
  }
  return "Run a read-only security audit on the selected project and prepare a summary report.";
}
