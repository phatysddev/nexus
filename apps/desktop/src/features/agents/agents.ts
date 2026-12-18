import { type AgentSummary, type MemoryEntry, type Project } from "../../types";

export interface AgentsViewProps {
  agents: AgentSummary[];
  memories: MemoryEntry[];
  projects: Project[];
  onRefreshAgents: () => Promise<void>;
  onRefreshProjects?: () => Promise<void>;
  onRefreshTelemetry?: () => Promise<void>;
  onChatWithAgent: (name: string) => void;
  onWizardModeChange: (label: string | null) => void;
}

export const TABS = ["My Agents", "Runs", "Activity"] as const;
