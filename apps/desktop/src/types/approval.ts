import type { ChatActivityStepEvent } from "./chat";
import type { ToolCallTrace } from "./mcp";
export type RiskLevel = "high" | "medium";
export type ApprovalStatus =
  | "pending"
  | "executing"
  | "failed"
  | "emergency_stopped"
  | "approved_once"
  | "approved_scoped"
  | "denied";
export type ApprovalOrigin = "autonomous" | "chat_inline";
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
  executionError?: string | null;
  origin: ApprovalOrigin;
  sourceLabel?: string | null;
}

export interface ApprovalArtifact {
  artifactId: string;
  parentArtifactId: string | null;
  variantIndex: number;
  filePath: string;
  width: number | null;
  height: number | null;
  exifStripped: boolean;
  costUsd: number;
  imageDataUrl?: string;
}

export interface ApprovalDelivery {
  approvalId: number;
  status: ApprovalStatus;
  threadId: string | null;
  origin?: ApprovalOrigin | null;
  actionLabel: string;
  destination: string;
  summaryText: string;
  structuredOutput: unknown;
  error: string | null;
  artifacts: ApprovalArtifact[];
  editedFrom: string | null;
  durationMs?: number | null;
  executionCostUsd?: number | null;
  enhancedPrompt?: string | null;
  steps?: ChatActivityStepEvent[];
  messagePatch?: {
    content?: string;
    toolCalls?: ToolCallTrace[];
    steps?: ChatActivityStepEvent[];
    enhancedPrompt?: string | null;
    statusMessage?: string | null;
    model?: string;
    imageModel?: string;
    costUsd?: number;
    artifactId?: string;
    artifactPath?: string;
    editedFrom?: string | null;
    exifStripped?: boolean;
    totalMs?: number;
  } | null;
}

export interface ApprovalResolutionResult {
  approval: ApprovalRecord;
  executed: boolean;
  executionOutcome: string;
  toolResult: Record<string, unknown> | null;
  delivery: ApprovalDelivery | null;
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
