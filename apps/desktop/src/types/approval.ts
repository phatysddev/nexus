export type RiskLevel = "high" | "medium";
export type ApprovalStatus =
  | "pending"
  | "approved_once"
  | "approved_scoped"
  | "denied";
export type ApprovalDecision = "approve_once" | "approve_scoped" | "deny";

export interface ApprovalRecord {
  id: number;
  runId: string;
  agentId: string;
  projectName: string;
  serverId: string;
  toolName: string;
  actionLabel: string;
  destination: string;
  riskLevel: RiskLevel;
  status: ApprovalStatus;
  payloadJson: string;
  createdAt: number;
  resolvedAt: number | null;
}

export interface ApprovalResolutionResult {
  approval: ApprovalRecord;
  executed: boolean;
  executionOutcome: string;
  toolResult: Record<string, unknown> | null;
}
