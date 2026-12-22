import { type AgentSummary, type MemoryEntry, type Project, type ProvidersStatus } from "../../types";

import type { SettingsSection } from "../../app/routes";

export interface AgentsViewProps {
  agents: AgentSummary[];
  memories: MemoryEntry[];
  projects: Project[];
  onRefreshAgents: () => Promise<void>;
  onRefreshProjects?: () => Promise<void>;
  onRefreshTelemetry?: () => Promise<void>;
  onChatWithAgent: (name: string) => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  providersStatus: ProvidersStatus | null;
  localOnlyActive: boolean;
  onOpenSettings: (section: SettingsSection) => void;
}

export const TABS = ["My Agents", "Routing", "Schedules"] as const;

export type AgentsTab = (typeof TABS)[number];

export const agentTypeOptions = [
  { value: "all", label: "All types" },
  { value: "native", label: "Native" },
  { value: "external", label: "External" },
  { value: "generative", label: "Generative" },
] as const;

export type AgentTypeFilter = (typeof agentTypeOptions)[number]["value"];
