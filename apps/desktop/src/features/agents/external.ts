import type {
  AgentSummary,
  ExternalAdapterKind,
  MemoryEntry,
  Project,
  SaveAgentInput,
  ToolPermission,
} from "../../types";

import type { AgentTemplateDraft } from "./templates";

export interface ExternalAgentWizardProps {
  templateDraft?: AgentTemplateDraft;
  initialAgent: AgentSummary | null;
  memories: MemoryEntry[];
  projects: Project[];
  onCancel: () => void;
  onSaved: (agent: AgentSummary) => Promise<void>;
}

export interface AdapterMeta {
  id: ExternalAdapterKind;
  name: string;
  binaryHint: string;
  tagline: string;
  defaultSlug: string;
  defaultDescription: string;
  defaultInstructions: string;
}

export const EXTERNAL_ADAPTERS: AdapterMeta[] = [
  {
    id: "codex",
    name: "Codex CLI",
    binaryHint: "codex",
    tagline: "OpenAI Codex local CLI with read-only sandbox & structured diff output.",
    defaultSlug: "sec-audit-codex",
    defaultDescription:
      "Runs read-only static security audits and architecture checks via local Codex CLI.",
    defaultInstructions:
      "Audit the scoped repository in read-only mode. Report findings with severity, file paths, and remediation steps without modifying source files.",
  },
  {
    id: "claude_code",
    name: "Claude Code",
    binaryHint: "claude",
    tagline: "Anthropic Claude Code CLI orchestrated in plan/read-only permission mode.",
    defaultSlug: "sec-audit-claude",
    defaultDescription:
      "Deep codebase review and dependency risk analysis powered by local Claude Code.",
    defaultInstructions:
      "Inspect the target codebase using plan/read-only permissions. Summarize vulnerabilities and cite exact symbol names and file lines.",
  },
  {
    id: "antigravity",
    name: "Antigravity",
    binaryHint: "agy / antigravity",
    tagline: "IDE & MCP bridge agent supporting scoped workspace delegation and artifacts.",
    defaultSlug: "sec-audit-antigravity",
    defaultDescription:
      "Coordinates multi-file analysis and structured exports through Antigravity CLI/MCP bridge.",
    defaultInstructions:
      "Analyze the linked project workspace within NEXUS isolation bounds and emit a structured audit report ready for approval.",
  },
];

export const DEFAULT_EXTERNAL_PERMISSIONS: Array<{
  key: string;
  label: string;
  hint: string;
  defaultPolicy: ToolPermission;
}> = [
  {
    key: "filesystem:read",
    label: "Workspace Read",
    hint: "Read files inside the scoped project root.",
    defaultPolicy: "allow",
  },
  {
    key: "git:diff",
    label: "Git Status & Diff",
    hint: "Inspect branch state and read-only diffs.",
    defaultPolicy: "allow",
  },
  {
    key: "filesystem:write",
    label: "Workspace Write",
    hint: "Create or modify files inside workspace.",
    defaultPolicy: "ask",
  },
  {
    key: "terminal:exec",
    label: "Shell / Test Commands",
    hint: "Run linters or unit tests inside sandbox.",
    defaultPolicy: "ask",
  },
  {
    key: "filesystem:delete",
    label: "Delete project files",
    hint: "Worktree deletions cannot be applied.",
    defaultPolicy: "deny",
  },
  {
    key: "git:push",
    label: "Push Git commits",
    hint: "Requires separate approval. NEXUS never pushes automatically.",
    defaultPolicy: "ask",
  },
  {
    key: "secrets:read",
    label: "API Keys & Env Secrets",
    hint: "Access OPENAI_API_KEY, GEMINI_API_KEY, or auth.json.",
    defaultPolicy: "deny",
  },
];

export function initialExternalPermissions(): Record<string, ToolPermission> {
  return Object.fromEntries(
    DEFAULT_EXTERNAL_PERMISSIONS.map((item) => [item.key, item.defaultPolicy]),
  );
}

export function buildExternalSaveInput(
  form: {
    name: string;
    description: string;
    selectedBrain: string[];
    systemPrompt: string;
    category: string;
    capabilitiesInput: string;
    selectedMcp: string[];
    toolPermissions: Record<string, ToolPermission>;
    adapter: ExternalAdapterKind;
    executionRuntime: SaveAgentInput["executionRuntime"];
    remoteServerId: string;
    sandboxImage: string;
    sandboxNetworkMode: "" | "none" | "bridge";
    projectId: string;
    workspacePath: string;
    workspaceAccess: SaveAgentInput["workspaceAccess"];
    executablePath: string;
    timeoutMins: string;
    maxConcurrentRuns: string;
    sessionStrategy: SaveAgentInput["sessionStrategy"];
  },
  enabled: boolean,
): SaveAgentInput {
  return {
    name: form.name.trim(),
    description: form.description.trim(),
    archetype: "external",
    enabled,
    brain: form.selectedBrain,
    systemPrompt: form.systemPrompt.trim(),
    category: form.category.trim() || null,
    capabilities: form.capabilitiesInput
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean),
    mcpServers: form.selectedMcp,
    toolPermissions: form.toolPermissions,
    adapter: form.adapter,
    executionRuntime: form.executionRuntime,
    remoteServerId:
      form.executionRuntime === "remote"
        ? form.remoteServerId.trim() || null
        : null,
    sandboxImage:
      form.executionRuntime === "docker_sandbox"
        ? form.sandboxImage.trim() || null
        : null,
    sandboxNetworkMode:
      form.executionRuntime === "docker_sandbox" && form.sandboxNetworkMode
        ? form.sandboxNetworkMode
        : null,
    projectId: form.projectId.trim() || null,
    workspacePath: form.workspacePath.trim() || null,
    workspaceAccess: form.workspaceAccess,
    executablePath: form.executablePath.trim() || null,
    timeoutMins: Math.max(1, Number(form.timeoutMins) || 30),
    maxConcurrentRuns: Math.max(1, Number(form.maxConcurrentRuns) || 1),
    sessionStrategy: form.sessionStrategy,
  };
}
