import { type BrainScope, type MemoryEntry } from "../../types";

export interface KnowledgeViewProps {
  memories: MemoryEntry[];
  configDir?: string | null;
  onRefreshMemories: () => Promise<void>;
  onOpenSearchSettings?: () => void;
}

export type MemoryTab = "all" | BrainScope;

export const TABS: Array<{ id: MemoryTab; label: string }> = [
  { id: "all", label: "All Memories" },
  { id: "personal", label: "Personal" },
  { id: "agents", label: "Agents" },
  { id: "projects", label: "Projects" },
];
