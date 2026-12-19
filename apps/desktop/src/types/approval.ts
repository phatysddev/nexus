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

export interface ScopedApprovalRule {
  id: string;
  agentId: string;
  projectId: string | null;
  toolName: string;
  actionKind: string;
  destinationPattern: string;
  maxUses: number | null;
  usesCount: number;
  expiresAt: string | null;
  active: boolean;
  createdAt: string;
  revokedAt: string | null;
  createdFromApprovalId: number | null;
}

export interface ScopedApprovalConfigInput {
  agentId?: string | null;
  projectId?: string | null;
  toolName?: string | null;
  actionKind?: string | null;
  destinationPattern?: string | null;
  maxUses?: number | null;
  expiresAt?: string | null;
}

export interface AuditLogEntry {
  id: number;
  timestamp: string;
  actor: string;
  action: string;
  toolName: string | null;
  destination: string | null;
  projectId: string | null;
  runId: string | null;
  riskLevel: string;
  outcome: string;
  detailsJson: string;
}

export interface AuditLogQuery {
  search?: string | null;
  actor?: string | null;
  riskLevel?: string | null;
  outcome?: string | null;
  fromDate?: string | null;
  toDate?: string | null;
  limit?: number | null;
  offset?: number | null;
}

export interface AuditLogPage {
  entries: AuditLogEntry[];
  total: number;
  limit: number;
  offset: number;
}
