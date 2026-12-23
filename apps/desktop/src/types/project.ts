export type WorkspaceAccess = "read_only" | "worktree" | "direct";
export type ProjectPermissionMode = "ask" | "auto_workspace" | "full_access";

export interface Project {
  id: string;
  name: string;
  rootPath: string;
  gitConnected: boolean;
  gitBranch: string | null;
  defaultAccess: WorkspaceAccess;
  permissionMode: ProjectPermissionMode;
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
  permissionMode?: ProjectPermissionMode;
  description?: string;
  brainDoc?: string | null;
  linkedAgents?: string[];
  createBrainDoc?: boolean;
}
