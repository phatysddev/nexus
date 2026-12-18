import { type AgentSummary } from "../../types";

export interface OverviewViewProps {
  agents: AgentSummary[];
  pendingApprovals: number;
  onOpenChat: (initialPrompt?: string) => void;
  onOpenApprovals: () => void;
  onOpenAgents: () => void;
  onRefreshApprovals: () => Promise<void>;
}
