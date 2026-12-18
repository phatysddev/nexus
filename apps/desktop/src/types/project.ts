export type WorkspaceAccess = "read_only" | "worktree" | "direct";

export interface Project {
  id: string;
  name: string;
  rootPath: string;
  gitConnected: boolean;
  gitBranch: string | null;
  defaultAccess: WorkspaceAccess;
  description: string;
  brainDoc: string | null;
  linkedAgents: string[];
  createdAt: number;
  updatedAt: number;
}

export interface SaveProjectInput {
  id?: string | null;
  name: string;
  rootPath: string;
  defaultAccess?: WorkspaceAccess;
  description?: string;
  brainDoc?: string | null;
  linkedAgents?: string[];
  createBrainDoc?: boolean;
}
