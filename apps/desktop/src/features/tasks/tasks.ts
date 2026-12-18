import type { Project, TaskPriority, TaskStatus } from "../../types";

export interface TasksViewProps {
  projects: Project[];
  onOpenApprovals: () => void;
  onRefreshApprovals: () => Promise<void>;
}

export const BOARD_COLUMNS: Array<{
  id: TaskStatus;
  label: string;
  tone: "neutral" | "mint" | "amber" | "danger";
}> = [
  { id: "todo", label: "To Do", tone: "neutral" },
  { id: "in_progress", label: "In Progress", tone: "mint" },
  { id: "awaiting_approval", label: "Awaiting Approval", tone: "amber" },
  { id: "done", label: "Done", tone: "mint" },
];

export const STATUS_LABEL: Record<TaskStatus, string> = {
  todo: "To Do",
  in_progress: "In Progress",
  awaiting_approval: "Awaiting Approval",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
};

export function statusTone(
  status: TaskStatus,
): "neutral" | "mint" | "amber" | "danger" {
  switch (status) {
    case "in_progress":
    case "done":
      return "mint";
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

export const STORY2_GOAL_SAMPLE =
  "ช่วยทำ Security Audit ของ Proovexa แล้วส่งออกเป็น Google Sheets";
