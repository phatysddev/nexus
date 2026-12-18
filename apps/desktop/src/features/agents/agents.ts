import { type AgentSummary, type MemoryEntry } from "../../types";

export interface AgentsViewProps {
  agents: AgentSummary[];
  memories: MemoryEntry[];
  onRefreshAgents: () => Promise<void>;
  onRefreshTelemetry?: () => Promise<void>;
  onChatWithAgent: (name: string) => void;
  onWizardModeChange: (label: string | null) => void;
}

export const TABS = ["My Agents", "Runs", "Activity"] as const;
