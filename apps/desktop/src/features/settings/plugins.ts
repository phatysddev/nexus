import { type ActionPolicy, type StatusTone } from "../../components/ui";
import {
  type GoogleAuthStatus,
  type McpServerMode,
  type McpServerSummary,
  type ToolPermission,
  type UpdateMcpServerInput,
} from "../../types";

export type DirectoryTab = "plugins" | "local";
export type PluginStatusFilter = "all" | "connected" | "available";

export interface ComingSoonPlugin {
  id: string;
  label: string;
  description: string;
  icon: "drive" | "calendar";
}

export interface LocalToolItem {
  id: string;
  label: string;
  description: string;
  icon: "filesystem" | "terminal" | "git" | "image" | "brain" | "tasks" | "system";
  scope: "general_chat" | "external_only";
  policies: { label: string; policy: ActionPolicy }[];
}

export const COMING_LATER_CLOUD: ComingSoonPlugin[] = [];

export const LOCAL_TOOLS: LocalToolItem[] = [
  {
    id: "brain",
    label: "Personal Brain",
    description:
      "Semantic/FTS5 search, bounded reads, and governed Markdown writes inside brain/.",
    icon: "brain",
    scope: "general_chat",
    policies: [
      { label: "Search / Read", policy: "allowed" },
      { label: "Write", policy: "ask" },
    ],
  },
  {
    id: "tasks-approvals",
    label: "Tasks & Approvals",
    description:
      "List local tasks and redacted approvals; create or update tasks with governed approval.",
    icon: "tasks",
    scope: "general_chat",
    policies: [
      { label: "List", policy: "allowed" },
      { label: "Create / Update", policy: "ask" },
    ],
  },
  {
    id: "projects-ro",
    label: "Projects & Git (Read-only)",
    description:
      "List registered projects, bounded file reads/search (secret-filtered), and read-only git status/diff.",
    icon: "git",
    scope: "general_chat",
    policies: [
      { label: "Read / Search", policy: "allowed" },
      { label: "Diff", policy: "allowed" },
    ],
  },
  {
    id: "runtime-budget",
    label: "Runtime, Budget & Clock",
    description:
      "Local timestamp, runtime health counts (zero secrets), and billing-cycle spend vs caps.",
    icon: "system",
    scope: "general_chat",
    policies: [{ label: "Inspect", policy: "allowed" }],
  },
  {
    id: "image-generation",
    label: "Image Generation & Editing",
    description:
      "Generate images via routing.imageGen and edit thread images with EXIF stripping and privacy approval.",
    icon: "image",
    scope: "general_chat",
    policies: [
      { label: "Generate", policy: "allowed" },
      { label: "Edit", policy: "ask" },
    ],
  },
  {
    id: "filesystem",
    label: "Project Filesystem (Write)",
    description:
      "Write Markdown and source files (`project_write_file`) inside isolated External Agent worktrees.",
    icon: "filesystem",
    scope: "external_only",
    policies: [{ label: "Write", policy: "ask" }],
  },
  {
    id: "terminal",
    label: "Terminal",
    description:
      "Execute local shell commands and build/test pipelines inside governed External Agent workspaces.",
    icon: "terminal",
    scope: "external_only",
    policies: [{ label: "Execute", policy: "ask" }],
  },
  {
    id: "git-write",
    label: "Git (Write / Push)",
    description:
      "Branch mutations, commits, and worktree merges governed by External Agent approvals.",
    icon: "git",
    scope: "external_only",
    policies: [{ label: "Write", policy: "ask" }],
  },
];

export const EMPTY_GOOGLE_AUTH_STATUS: GoogleAuthStatus = {
  connected: false,
  reauthRequired: false,
  clientIdConfigured: false,
  clientId: null,
  hasClientSecret: false,
  accountEmail: null,
  grantedScopes: [],
  expiresAt: null,
  isExpired: true,
};

export const GOOGLE_WORKSPACE_IDS = new Set([
  "gmail",
  "google-sheets",
  "google-drive",
  "google-calendar",
]);

export function isGoogleWorkspaceServer(serverId: string): boolean {
  return GOOGLE_WORKSPACE_IDS.has(serverId);
}

export function serverModeLabel(mode: McpServerMode): string {
  if (mode === "live_native") return "Live (Google OAuth)";
  if (mode === "stdio") return "Custom MCP (stdio)";
  return "Mock (Offline Test)";
}

export const OFFLINE_FALLBACK_SERVERS: McpServerSummary[] = [
  {
    id: "gmail",
    label: "Gmail",
    description:
      "Search and read receipt emails for subscription tracking and summaries.",
    enabled: true,
    mode: "live_native",
    synthetic: false,
    command: null,
    args: [],
    env: {},
    permissions: {
      search_messages: "allow",
      read_message: "allow",
      create_draft: "ask",
      send_email: "deny",
      delete_email: "deny",
    },
    defaultPermission: "ask",
    status: "unconfigured",
    permissionSummary: { allow: 2, ask: 1, deny: 2 },
  },
  {
    id: "google-sheets",
    label: "Google Sheets",
    description:
      "Append structured rows and update spreadsheets for reports and audits.",
    enabled: true,
    mode: "live_native",
    synthetic: false,
    command: null,
    args: [],
    env: {},
    permissions: {
      read_sheet: "allow",
      append_rows: "ask",
      update_sheet: "ask",
    },
    defaultPermission: "ask",
    status: "unconfigured",
    permissionSummary: { allow: 1, ask: 2, deny: 0 },
  },
  {
    id: "google-drive",
    label: "Google Drive",
    description:
      "Search, read metadata, and export text from Drive files; governed uploads and sharing.",
    enabled: true,
    mode: "live_native",
    synthetic: false,
    command: null,
    args: [],
    env: {},
    permissions: {
      search_files: "allow",
      read_file_metadata: "allow",
      export_text: "allow",
      upload_file: "ask",
      update_file: "ask",
      share_file: "ask",
      delete_file: "deny",
    },
    defaultPermission: "ask",
    status: "unconfigured",
    permissionSummary: { allow: 3, ask: 3, deny: 1 },
  },
  {
    id: "google-calendar",
    label: "Google Calendar",
    description:
      "Inspect upcoming events and free slots for Overview reminders; governed event writes.",
    enabled: true,
    mode: "live_native",
    synthetic: false,
    command: null,
    args: [],
    env: {},
    permissions: {
      list_events: "allow",
      get_event: "allow",
      find_free_slots: "allow",
      create_event: "ask",
      update_event: "ask",
      delete_event: "deny",
    },
    defaultPermission: "ask",
    status: "unconfigured",
    permissionSummary: { allow: 3, ask: 2, deny: 1 },
  },
];

export function serverStatusBadge(status: string): { tone: StatusTone; label: string } {
  if (status === "connected") return { tone: "mint", label: "Connected" };
  if (status === "reauth_required") return { tone: "amber", label: "Re-authenticate" };
  if (status === "disabled") return { tone: "neutral", label: "Disabled" };
  return { tone: "amber", label: "Needs setup" };
}

export function honestServerStatus(
  server: McpServerSummary,
  googleAuth: GoogleAuthStatus,
): { tone: "mint" | "amber" | "muted"; label: string; live: boolean; hollow?: boolean } {
  if (!server.enabled || server.status === "disabled") {
    return { tone: "muted", label: "Disabled", live: false, hollow: true };
  }
  if (server.mode === "mock") {
    return { tone: "amber", label: "Mock", live: false };
  }
  if (server.mode === "live_native") {
    if (server.status === "reauth_required" || googleAuth.reauthRequired) {
      return { tone: "amber", label: "Re-auth required", live: false };
    }
    if (server.status === "connected" && googleAuth.connected) {
      return { tone: "mint", label: "Live", live: true };
    }
    return { tone: "muted", label: "Not connected", live: false, hollow: true };
  }
  if (server.status === "connected") {
    return { tone: "mint", label: "Stdio", live: true };
  }
  return { tone: "amber", label: "Needs setup", live: false };
}

export function summarizePermissions(summary: McpServerSummary["permissionSummary"]): string {
  return `${summary.allow} allow · ${summary.ask} ask · ${summary.deny} deny`;
}

export interface EnvRow {
  key: string;
  value: string;
}

export interface ManageDraft {
  serverId: string;
  label: string;
  description: string;
  enabled: boolean;
  mode: McpServerMode;
  synthetic: boolean;
  command: string;
  argsText: string;
  envRows: EnvRow[];
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
}

export function buildEmptyStdioDraft(): ManageDraft {
  return {
    serverId: "",
    label: "",
    description: "",
    enabled: true,
    mode: "stdio",
    synthetic: false,
    command: "",
    argsText: "",
    envRows: [],
    permissions: {},
    defaultPermission: "ask",
  };
}

export function buildDraft(server: McpServerSummary): ManageDraft {
  const mode: McpServerMode = server.mode ?? (server.synthetic ? "mock" : "stdio");
  return {
    serverId: server.id,
    label: server.label,
    description: server.description,
    enabled: server.enabled,
    mode,
    synthetic: mode === "mock",
    command: server.command ?? "",
    argsText: server.args.join(" "),
    envRows: Object.entries(server.env).map(([key, value]) => ({ key, value })),
    permissions: { ...server.permissions },
    defaultPermission: server.defaultPermission,
  };
}

export function draftToUpdateInput(draft: ManageDraft): UpdateMcpServerInput {
  const args = draft.argsText.split(/\s+/).map((s) => s.trim()).filter(Boolean);
  const env: Record<string, string> = {};
  for (const row of draft.envRows) {
    const k = row.key.trim();
    if (k) env[k] = row.value;
  }
  return {
    serverId: draft.serverId,
    label: draft.label.trim() || null,
    description: draft.description.trim() || null,
    enabled: draft.enabled,
    mode: draft.mode,
    synthetic: draft.mode === "mock",
    command: draft.command.trim() || null,
    args,
    env,
    permissions: draft.permissions,
    defaultPermission: draft.defaultPermission,
  };
}
