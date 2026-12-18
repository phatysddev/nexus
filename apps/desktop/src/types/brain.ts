export type BrainScope = "personal" | "agents" | "projects";

export interface MemoryEntry {
  path: string;
  title: string;
  scope: BrainScope;
  content: string;
  updatedAtUnix: number;
}

export interface SaveMemoryInput {
  path?: string;
  scope?: BrainScope;
  filename?: string;
  content: string;
}
