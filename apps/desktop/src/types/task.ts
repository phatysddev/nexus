import type { ExternalAdapterKind } from "./agent";
import type { ApprovalRecord } from "./approval";
import type { WorkspaceAccess } from "./project";

export type TaskStatus =
  | "todo"
  | "in_progress"
  | "awaiting_approval"
  | "done"
  | "failed"
  | "cancelled";

export type TaskPriority = "high" | "medium" | "normal";

export interface TaskRecord {
  id: string;
  title: string;
  projectId: string | null;
  goalPrompt: string;
  assignedAgentId: string | null;
  participatingAgents: string[];
  status: TaskStatus;
  priority: TaskPriority;
  scheduledAt: number | null;
  startedAt: number | null;
  completedAt: number | null;
  outputArtifactPath: string | null;
  approvalId: number | null;
  summary: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface TaskRunRecord {
  id: string;
  taskId: string;
  agentId: string;
  adapter: ExternalAdapterKind | null;
  status: TaskStatus;
  focusArea: string;
  startedAt: number;
  completedAt: number | null;
  exitCode: number | null;
  logLines: string[];
  logPath?: string | null;
  parseWarning?: string | null;
}

export interface TaskLogEvent {
  taskId: string;
  runId: string;
  agentId: string;
  stream: string;
  line: string;
  ts: number;
}

export interface CreateTaskInput {
  title: string;
  projectId?: string | null;
  goalPrompt: string;
  assignedAgentId?: string | null;
  priority?: TaskPriority;
  scheduledAt?: number | null;
}

export interface AuditFinding {
  severity: string;
  finding: string;
  file: string;
  recommendation: string;
  reportedBy: string[];
}

export interface PlannedSubTask {
  agentId: string;
  adapter: ExternalAdapterKind;
  focusArea: string;
  prompt: string;
  workspaceAccess: WorkspaceAccess;
  timeoutMins: number;
  maxConcurrentRuns: number;
  executablePath: string | null;
}

export interface ExecutionPlan {
  goalPrompt: string;
  title: string;
  projectId: string | null;
  projectName: string;
  workspacePath: string;
  workspaceAccess: WorkspaceAccess;
  exportToSheets: boolean;
  modelUsed: string;
  brainSources: string[];
  subTasks: PlannedSubTask[];
}

export interface PlanAndDispatchInput {
  goalPrompt: string;
  projectId?: string | null;
  priority?: TaskPriority;
  synthetic?: boolean;
}

export interface GoalDispatchResult {
  task: TaskRecord;
  plan: ExecutionPlan;
  runs: TaskRunRecord[];
  findings: AuditFinding[];
  artifactPath: string | null;
  pendingApproval: ApprovalRecord | null;
  markdownSummary: string;
}
