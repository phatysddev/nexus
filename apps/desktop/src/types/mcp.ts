export interface BuiltinToolInfo {
  name: string;
  label: string;
  category: string;
  description: string;
  defaultPermission: ToolPermission;
  permission: ToolPermission;
  mutating: boolean;
}

export interface BuiltinToolsSettings {
  enableBuiltinTools: boolean;
  enableCodingTools: boolean;
  tools: BuiltinToolInfo[];
}

export interface UpdateBuiltinToolsSettingsInput {
  enableBuiltinTools?: boolean;
  enableCodingTools?: boolean;
  policies?: Record<string, ToolPermission>;
}

export interface ToolCallTrace {
  serverId: string;
  toolName: string;
  status: string;
  sourceCount: number | null;
  summary: string;
}

export interface SourceCitation {
  label: string;
  count: number;
  serverId: string;
}

export interface SyntheticTestCheck {
  label: string;
  passed: boolean;
  detail: string;
}

export interface NativeSyntheticTestRequest {
  agentName: string;
  prompt: string;
  preferredCurrency?: string | null;
  mcpServers: string[];
  toolPermissions: Record<string, ToolPermission>;
  maxToolCalls?: number | null;
  executionBudgetUsd?: number | null;
}

export interface NativeSyntheticTestResult {
  passed: boolean;
  previewMarkdown: string;
  statusMessage: string;
  totalMonthlyThb: number;
  currency: string;
  checks: SyntheticTestCheck[];
  citations: SourceCitation[];
  toolCalls: ToolCallTrace[];
}

export type ToolPermission = "allow" | "ask" | "deny";

export type McpServerMode = "mock" | "live_native" | "stdio";

export interface GoogleAuthStatus {
  connected: boolean;
  reauthRequired: boolean;
  clientIdConfigured: boolean;
  clientId: string | null;
  hasClientSecret: boolean;
  accountEmail: string | null;
  grantedScopes: string[];
  expiresAt: number | null;
  isExpired: boolean;
}

export interface StartGoogleOAuthInput {
  clientId?: string | null;
  clientSecret?: string | null;
}

export interface StartGoogleOAuthResponse {
  authorizationUrl: string;
  redirectUri: string;
  scopes: string[];
}

export interface GoogleOAuthCompletedEvent {
  ok: boolean;
  status: GoogleAuthStatus;
  error: string | null;
}

export interface PermissionSummary {
  allow: number;
  ask: number;
  deny: number;
}

export interface McpServerSummary {
  id: string;
  label: string;
  description: string;
  enabled: boolean;
  mode: McpServerMode;
  synthetic: boolean;
  command: string | null;
  args: string[];
  env: Record<string, string>;
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
  status: "connected" | "disabled" | "unconfigured" | "reauth_required" | string;
  permissionSummary: PermissionSummary;
}

export interface McpTool {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  permission: ToolPermission;
}

export interface McpConnectionTestResult {
  serverId: string;
  ok: boolean;
  mode: string;
  latencyMs: number;
  protocolVersion: string | null;
  serverInfo: string | null;
  toolCount: number;
  message: string;
}

export interface UpdateMcpServerInput {
  serverId: string;
  label: string | null;
  description: string | null;
  enabled: boolean;
  mode?: McpServerMode;
  synthetic: boolean;
  command: string | null;
  args: string[];
  env: Record<string, string>;
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
}
