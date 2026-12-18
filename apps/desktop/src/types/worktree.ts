export type WorktreeStrategy = "keep_branch" | "apply_patch";
export interface Worktree {
  runId: string;
  projectId: string;
  branchName: string;
  worktreePath: string;
  status: "active" | "awaiting_approval" | "applied" | "discarded" | "orphaned";
  approvalId: number | null;
  filesChanged: number;
  insertions: number;
  deletions: number;
}
export interface WorktreeDiff {
  branch: string;
  tree: string;
  files: {
    path: string;
    status: "added" | "modified" | "deleted";
    insertions: number;
    deletions: number;
  }[];
  insertions: number;
  deletions: number;
  preview: string;
  truncated: boolean;
}
