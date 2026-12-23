import type { ApprovalRecord } from "../../types";

export const excludedFromScope =
  /delete_project_files|delete project files|filesystem:delete|delete_file|send_email|delete_email|git_push|git:push|git push/i;

export function sourceBadgeLabel(item: ApprovalRecord): string {
  const raw = item.sourceLabel?.trim().toLowerCase() ?? "";
  if (raw.includes("schedul") || raw.includes("cron")) return "Scheduled";
  if (raw.includes("worktree") || item.serverId === "worktree") return "Worktree";
  if (raw.includes("remote")) return "Remote";
  return "Background";
}

export function historyStatusMeta(status: ApprovalRecord["status"]): {
  label: string;
  tone: "mint" | "amber" | "danger" | "neutral";
} {
  switch (status) {
    case "approved_once":
      return { label: "Approved", tone: "mint" };
    case "approved_scoped":
      return { label: "Scoped", tone: "mint" };
    case "denied":
      return { label: "Denied", tone: "neutral" };
    case "emergency_stopped":
      return { label: "Stopped", tone: "danger" };
    case "failed":
      return { label: "Failed", tone: "danger" };
    case "executing":
      return { label: "Executing", tone: "amber" };
    default:
      return { label: "Pending", tone: "amber" };
  }
}

export function canAllowScoped(item: ApprovalRecord): boolean {
  return (
    item.serverId !== "worktree" &&
    item.serverId !== "builtin" &&
    !excludedFromScope.test(`${item.serverId} ${item.toolName} ${item.actionLabel}`)
  );
}
