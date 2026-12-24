import type { SettingsSection } from "../../app/routes";
import type { AgentSummary, BudgetStatus } from "../../types";

export interface OverviewViewProps {
  displayName: string;
  timezone: string;
  agents: AgentSummary[];
  budget: BudgetStatus[];
  pendingApprovals: number;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  localOnlyActive: boolean;
  onOpenChat: (initialPrompt?: string) => void;
  onQuickAskSend: (prompt: string) => void;
  onOpenCommandPalette: () => void;
  onOpenApprovals: (approvalId?: number) => void;
  onOpenAgents: () => void;
  onOpenTasks: () => void;
  onChatWithAgent: (name: string) => void;
  onOpenSettings: (section?: SettingsSection) => void;
  onRefreshApprovals: () => Promise<void>;
}

export function formatEventWindow(start: string, end: string): { when: string; range: string } {
  const startDate = new Date(start);
  const endDate = new Date(end);
  if (Number.isNaN(startDate.getTime())) {
    return { when: start, range: "" };
  }
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const target = new Date(startDate.getFullYear(), startDate.getMonth(), startDate.getDate());
  const diffDays = Math.round((target.getTime() - today.getTime()) / 86_400_000);

  const dayLabel =
    diffDays === 0
      ? "Today"
      : diffDays === 1
        ? "Tomorrow"
        : new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric" }).format(startDate);
  const timeFmt = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false });
  const range = Number.isNaN(endDate.getTime())
    ? timeFmt.format(startDate)
    : `${timeFmt.format(startDate)}–${timeFmt.format(endDate)}`;
  return { when: dayLabel, range };
}
