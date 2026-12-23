import { type AgentSummary } from "../../types";

export interface OverviewViewProps {
  agents: AgentSummary[];
  pendingApprovals: number;
  onOpenChat: (initialPrompt?: string) => void;
  onOpenApprovals: (approvalId?: number) => void;
  onOpenAgents: () => void;
  onRefreshApprovals: () => Promise<void>;
}
