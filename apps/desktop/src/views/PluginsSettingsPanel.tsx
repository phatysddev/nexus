import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  Calendar,
  FolderOpen,
  GitBranch,
  HardDrive,
  Image as ImageIcon,
  Mail,
  Plug,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  Sheet,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import {
  type McpConnectionTestResult,
  type McpServerSummary,
  type McpTool,
  type ToolPermission,
  isTauriRuntime,
  listMcpServers,
  listMcpTools,
  testMcpConnection,
  updateMcpServerConfig,
} from "../lib/nexus";
import {
  type ActionPolicy,
  PolicyBadge,
  StatusPill,
  type StatusTone,
  ToggleSwitch,
} from "../components/ui";

type PluginTab = "all" | "connected" | "available";

interface ComingSoonPlugin {
  id: string;
  label: string;
  description: string;
  icon: "drive" | "calendar";
}

interface LocalToolItem {
  id: string;
  label: string;
  description: string;
  icon: "filesystem" | "terminal" | "git" | "image";
  policies: { label: string; policy: ActionPolicy }[];
}

const COMING_LATER_CLOUD: ComingSoonPlugin[] = [
  {
    id: "google-drive",
    label: "Google Drive",
    description:
      "Read project docs, PDFs, and shared folders as scoped knowledge sources.",
    icon: "drive",
  },
  {
    id: "google-calendar",
    label: "Google Calendar",
    description:
      "Check upcoming schedule events and surface proactive reminders in Overview.",
    icon: "calendar",
  },
];

const LOCAL_TOOLS: LocalToolItem[] = [
  {
    id: "filesystem",
    label: "Filesystem",
    description:
      "Read and write Markdown files inside scoped project directories and ~/.config/nexus/.",
    icon: "filesystem",
    policies: [
      { label: "Read", policy: "allowed" },
      { label: "Write", policy: "ask" },
    ],
  },
  {
    id: "terminal",
    label: "Terminal",
    description:
      "Execute local shell commands and build/test pipelines inside governed workspaces.",
    icon: "terminal",
    policies: [{ label: "Execute", policy: "ask" }],
  },
  {
    id: "git",
    label: "Git",
    description:
      "Inspect repository status, branches, diffs, and isolated git-worktree sandboxes.",
    icon: "git",
    policies: [
      { label: "Read", policy: "allowed" },
      { label: "Write", policy: "ask" },
    ],
  },
  {
    id: "image-generation",
    label: "Image Generation",
    description:
      "Generate style-consistent visual assets via configured OpenAI & Gemini image models.",
    icon: "image",
    policies: [{ label: "Generate", policy: "allowed" }],
  },
];

const OFFLINE_FALLBACK_SERVERS: McpServerSummary[] = [
  {
    id: "gmail",
    label: "Gmail",
    description:
      "Search and read receipt emails for subscription tracking and summaries.",
    enabled: true,
    synthetic: true,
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
    status: "connected",
    permissionSummary: { allow: 2, ask: 1, deny: 2 },
  },
  {
    id: "google-sheets",
    label: "Google Sheets",
    description:
      "Append structured rows and update spreadsheets for reports and audits.",
    enabled: true,
    synthetic: true,
    command: null,
    args: [],
    env: {},
    permissions: {
      append_rows: "ask",
      update_sheet: "ask",
    },
    defaultPermission: "ask",
    status: "connected",
    permissionSummary: { allow: 0, ask: 2, deny: 0 },
  },
];

function cloudIcon(id: string) {
  if (id === "gmail") return Mail;
  if (id === "google-sheets") return Sheet;
  if (id === "google-drive") return HardDrive;
  if (id === "google-calendar") return Calendar;
  return Plug;
}

function localToolIcon(icon: LocalToolItem["icon"]) {
  switch (icon) {
    case "filesystem":
      return FolderOpen;
    case "terminal":
      return Terminal;
    case "git":
      return GitBranch;
    case "image":
      return ImageIcon;
  }
}

function serverStatusBadge(status: string): { tone: StatusTone; label: string } {
  if (status === "connected") return { tone: "mint", label: "Connected" };
  if (status === "disabled") return { tone: "neutral", label: "Disabled" };
  return { tone: "amber", label: "Needs command" };
}

function permissionToPolicy(perm: ToolPermission): ActionPolicy {
  if (perm === "allow") return "allowed";
  if (perm === "deny") return "denied";
  return "ask";
}

interface EnvRow {
  key: string;
  value: string;
}

interface ManageDraft {
  serverId: string;
  label: string;
  description: string;
  enabled: boolean;
  synthetic: boolean;
  command: string;
  argsText: string;
  envRows: EnvRow[];
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
}

function buildDraft(server: McpServerSummary): ManageDraft {
  return {
    serverId: server.id,
    label: server.label,
    description: server.description,
    enabled: server.enabled,
    synthetic: server.synthetic,
    command: server.command ?? "",
    argsText: server.args.join(" "),
    envRows: Object.entries(server.env).map(([key, value]) => ({ key, value })),
    permissions: { ...server.permissions },
    defaultPermission: server.defaultPermission,
  };
}

export function PluginsSettingsPanel() {
  const inTauri = isTauriRuntime();
  const [servers, setServers] = useState<McpServerSummary[]>(
    inTauri ? [] : OFFLINE_FALLBACK_SERVERS,
  );
  const [loading, setLoading] = useState(inTauri);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [activeTab, setActiveTab] = useState<PluginTab>("all");
  const [searchQuery, setSearchQuery] = useState("");

  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<
    Record<string, McpConnectionTestResult>
  >({});

  // Manage modal state
  const [managingServer, setManagingServer] = useState<McpServerSummary | null>(
    null,
  );
  const [draft, setDraft] = useState<ManageDraft | null>(null);
  const [modalTools, setModalTools] = useState<McpTool[]>([]);
  const [loadingTools, setLoadingTools] = useState(false);
  const [toolsError, setToolsError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);

  const refreshServers = useCallback(async () => {
    if (!inTauri) {
      setServers(OFFLINE_FALLBACK_SERVERS);
      setLoading(false);
      return;
    }
    setLoading(true);
    setLoadError(null);
    try {
      const list = await listMcpServers();
      setServers(list);
    } catch (err) {
      setLoadError(String(err));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void refreshServers();
  }, [refreshServers]);

  async function handleTestConnection(serverId: string) {
    if (!inTauri) {
      setTestResults((prev) => ({
        ...prev,
        [serverId]: {
          serverId,
          ok: false,
          mode: "synthetic",
          latencyMs: 0,
          protocolVersion: null,
          serverInfo: null,
          toolCount: 0,
          message: "Testing MCP connections requires the Tauri desktop runtime.",
        },
      }));
      return;
    }

    setTestingId(serverId);
    try {
      const res = await testMcpConnection(serverId);
      setTestResults((prev) => ({ ...prev, [serverId]: res }));
    } catch (err) {
      setTestResults((prev) => ({
        ...prev,
        [serverId]: {
          serverId,
          ok: false,
          mode: "stdio",
          latencyMs: 0,
          protocolVersion: null,
          serverInfo: null,
          toolCount: 0,
          message: String(err),
        },
      }));
    } finally {
      setTestingId(null);
    }
  }

  async function openManageModal(server: McpServerSummary) {
    setManagingServer(server);
    setDraft(buildDraft(server));
    setSaveMessage(null);
    setToolsError(null);
    setModalTools([]);

    if (!inTauri) {
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: `Configured tool policy for ${name}.`,
          inputSchema: {},
          permission,
        })),
      );
      return;
    }

    if (!server.enabled) {
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: "Server is disabled; enable to discover live MCP tools.",
          inputSchema: {},
          permission,
        })),
      );
      return;
    }

    setLoadingTools(true);
    try {
      const tools = await listMcpTools(server.id);
      setModalTools(tools);
      setDraft((prev) => {
        if (!prev) return prev;
        const merged = { ...prev.permissions };
        for (const t of tools) {
          if (!(t.name in merged)) {
            merged[t.name] = t.permission;
          }
        }
        return { ...prev, permissions: merged };
      });
    } catch (err) {
      setToolsError(String(err));
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: "Loaded from saved config permissions.",
          inputSchema: {},
          permission,
        })),
      );
    } finally {
      setLoadingTools(false);
    }
  }

  async function handleSaveDraft() {
    if (!draft) return;
    if (!inTauri) {
      setSaveMessage("Saving configuration requires the Tauri desktop runtime.");
      return;
    }

    setSaving(true);
    setSaveMessage(null);
    try {
      const parsedArgs = draft.argsText
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const envObj: Record<string, string> = {};
      for (const row of draft.envRows) {
        const k = row.key.trim();
        if (k) envObj[k] = row.value;
      }

      const updated = await updateMcpServerConfig({
        serverId: draft.serverId,
        label: draft.label.trim() || null,
        description: draft.description.trim() || null,
        enabled: draft.enabled,
        synthetic: draft.synthetic,
        command: draft.command.trim() || null,
        args: parsedArgs,
        env: envObj,
        permissions: draft.permissions,
        defaultPermission: draft.defaultPermission,
      });

      setServers((prev) =>
        prev.map((s) => (s.id === updated.id ? updated : s)),
      );
      setManagingServer(updated);
      setDraft(buildDraft(updated));
      setSaveMessage("Saved to config.jsonc.");
    } catch (err) {
      setSaveMessage(`Error: ${String(err)}`);
    } finally {
      setSaving(false);
    }
  }

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filteredServers = useMemo(() => {
    return servers.filter((s) => {
      const isConnected = s.status === "connected";
      if (activeTab === "connected" && !isConnected) return false;
      if (activeTab === "available" && isConnected) return false;
      if (!normalizedQuery) return true;
      const toolNames = Object.keys(s.permissions).join(" ").toLowerCase();
      return (
        s.label.toLowerCase().includes(normalizedQuery) ||
        s.id.toLowerCase().includes(normalizedQuery) ||
        s.description.toLowerCase().includes(normalizedQuery) ||
        toolNames.includes(normalizedQuery)
      );
    });
  }, [servers, activeTab, normalizedQuery]);

  const filteredComingLater = useMemo(() => {
    if (activeTab === "connected") return [];
    return COMING_LATER_CLOUD.filter((item) => {
      if (!normalizedQuery) return true;
      return (
        item.label.toLowerCase().includes(normalizedQuery) ||
        item.id.toLowerCase().includes(normalizedQuery) ||
        item.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [activeTab, normalizedQuery]);

  const filteredLocalTools = useMemo(() => {
    if (activeTab === "available") return [];
    return LOCAL_TOOLS.filter((tool) => {
      if (!normalizedQuery) return true;
      return (
        tool.label.toLowerCase().includes(normalizedQuery) ||
        tool.id.toLowerCase().includes(normalizedQuery) ||
        tool.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [activeTab, normalizedQuery]);

  const tabCounts = useMemo(() => {
    const connectedCloud = servers.filter((s) => s.status === "connected").length;
    const availableCloud =
      servers.filter((s) => s.status !== "connected").length +
      COMING_LATER_CLOUD.length;
    const total = servers.length + COMING_LATER_CLOUD.length + LOCAL_TOOLS.length;
    const connected = connectedCloud + LOCAL_TOOLS.length;
    return {
      all: total,
      connected,
      available: availableCloud,
    };
  }, [servers]);

  const noMatches =
    filteredServers.length === 0 &&
    filteredComingLater.length === 0 &&
    filteredLocalTools.length === 0;

  return (
    <div className="space-y-5">
      {/* Tabs + Search + Refresh */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div
          className="inline-flex items-center rounded-lg border border-border-subtle bg-surface p-1"
          role="tablist"
          aria-label="Plugin filters"
        >
          {(
            [
              ["all", "All Plugins", tabCounts.all],
              ["connected", "Connected", tabCounts.connected],
              ["available", "Available", tabCounts.available],
            ] as const
          ).map(([id, label, count]) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setActiveTab(id)}
                className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                  active
                    ? "bg-mint-bg text-mint"
                    : "text-secondary hover:text-primary"
                }`}
              >
                <span>{label}</span>
                <span
                  className={`rounded-full px-1.5 py-0.2 text-[10px] font-mono ${
                    active
                      ? "bg-mint/20 text-mint"
                      : "bg-surface-elevated text-muted"
                  }`}
                >
                  {count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-1 items-center justify-end gap-2 sm:flex-initial">
          <div className="relative w-full sm:w-64">
            <Search
              className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-muted"
              strokeWidth={1.75}
            />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search plugins or tools..."
              className="w-full rounded-lg border border-border-subtle bg-surface py-1.5 pr-3 pl-8 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          </div>
          <button
            type="button"
            onClick={() => void refreshServers()}
            disabled={loading}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.75}
            />
            Refresh
          </button>
        </div>
      </div>

      {loadError && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 font-mono text-xs text-danger">
          Failed to load MCP servers: {loadError}
        </div>
      )}

      {/* CLOUD CONNECTIONS */}
      {(filteredServers.length > 0 || filteredComingLater.length > 0) && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              CLOUD CONNECTIONS
            </h2>
            <span className="text-[11px] text-muted">
              MCP stdio &amp; synthetic connectors
            </span>
          </div>

          <div className="space-y-2.5">
            {filteredServers.map((server) => {
              const Icon = cloudIcon(server.id);
              const status = serverStatusBadge(server.status);
              const testRes = testResults[server.id];
              const isTesting = testingId === server.id;

              return (
                <div
                  key={server.id}
                  className="rounded-xl border border-border-subtle bg-surface p-4 transition-colors hover:border-border-strong"
                >
                  <div className="flex flex-wrap items-start justify-between gap-4">
                    <div className="flex min-w-0 flex-1 items-start gap-3">
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-mint">
                        <Icon className="h-4 w-4" strokeWidth={1.75} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-medium text-primary">
                            {server.label}
                          </span>
                          <StatusPill
                            tone={status.tone}
                            dot
                            label={status.label}
                          />
                          <StatusPill
                            tone="neutral"
                            label={server.synthetic ? "Synthetic" : "Stdio"}
                          />
                          {testRes && (
                            <StatusPill
                              tone={testRes.ok ? "mint" : "danger"}
                              label={
                                testRes.ok
                                  ? `${testRes.toolCount} tools · ${testRes.latencyMs}ms`
                                  : "Test failed"
                              }
                            />
                          )}
                        </div>
                        <p className="mt-1 text-[13px] text-secondary">
                          {server.description || `MCP server (${server.id})`}
                        </p>

                        {/* Permission summary */}
                        <div className="mt-2.5 flex flex-wrap items-center gap-2">
                          <span className="text-[11px] font-medium text-muted">
                            Permissions:
                          </span>
                          <span className="inline-flex items-center gap-1 rounded-full bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
                            {server.permissionSummary.allow} Allowed
                          </span>
                          <span className="inline-flex items-center gap-1 rounded-full bg-amber-bg px-2 py-0.5 text-[11px] font-medium text-amber">
                            {server.permissionSummary.ask} Ask
                          </span>
                          <span className="inline-flex items-center gap-1 rounded-full bg-danger-bg px-2 py-0.5 text-[11px] font-medium text-danger">
                            {server.permissionSummary.deny} Denied
                          </span>
                          {!server.synthetic && server.command && (
                            <span className="truncate font-mono text-[11px] text-muted">
                              {server.command} {server.args.join(" ")}
                            </span>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                      <button
                        type="button"
                        onClick={() => void handleTestConnection(server.id)}
                        disabled={isTesting}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
                      >
                        <Activity
                          className="h-3.5 w-3.5 text-mint"
                          strokeWidth={1.75}
                        />
                        <span>
                          {isTesting ? "Testing…" : "Test connection"}
                        </span>
                      </button>
                      <button
                        type="button"
                        onClick={() => void openManageModal(server)}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface-elevated px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint"
                      >
                        <Settings2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                        <span>Manage</span>
                      </button>
                    </div>
                  </div>

                  {testRes && (
                    <div
                      className={`mt-3 rounded-lg border px-3 py-2 font-mono text-[11px] ${
                        testRes.ok
                          ? "border-mint/30 bg-mint-bg text-mint"
                          : "border-danger/30 bg-danger-bg text-danger"
                      }`}
                    >
                      {testRes.message}
                      {testRes.serverInfo ? ` · ${testRes.serverInfo}` : ""}
                      {testRes.protocolVersion
                        ? ` · MCP ${testRes.protocolVersion}`
                        : ""}
                    </div>
                  )}
                </div>
              );
            })}

            {filteredComingLater.map((item) => {
              const Icon = cloudIcon(item.id);
              return (
                <div
                  key={item.id}
                  className="rounded-xl border border-border-subtle bg-surface/60 p-4 opacity-80"
                >
                  <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex min-w-0 flex-1 items-start gap-3">
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-muted">
                        <Icon className="h-4 w-4" strokeWidth={1.75} />
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-sm font-medium text-primary">
                            {item.label}
                          </span>
                          <StatusPill tone="neutral" label="Coming later" />
                        </div>
                        <p className="mt-1 text-[13px] text-secondary">
                          {item.description}
                        </p>
                      </div>
                    </div>

                    <button
                      type="button"
                      disabled
                      className="inline-flex cursor-not-allowed items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs font-medium text-muted opacity-60"
                    >
                      Coming later
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* LOCAL TOOLS */}
      {filteredLocalTools.length > 0 && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              LOCAL TOOLS
            </h2>
            <span className="text-[11px] text-muted">
              Built-in Rust host capabilities
            </span>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {filteredLocalTools.map((tool) => {
              const Icon = localToolIcon(tool.icon);
              return (
                <div
                  key={tool.id}
                  className="flex flex-col justify-between rounded-xl border border-border-subtle bg-surface p-4"
                >
                  <div className="flex items-start gap-3">
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-mint">
                      <Icon className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium text-primary">
                          {tool.label}
                        </span>
                        <StatusPill tone="mint" dot label="Built-in" />
                      </div>
                      <p className="mt-1 text-[13px] text-secondary">
                        {tool.description}
                      </p>
                    </div>
                  </div>

                  <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-border-subtle pt-2.5">
                    {tool.policies.map((p) => (
                      <div
                        key={p.label}
                        className="inline-flex items-center gap-1.5 text-[11px] text-secondary"
                      >
                        <span className="text-muted">{p.label}:</span>
                        <PolicyBadge policy={p.policy} />
                      </div>
                    ))}
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {noMatches && (
        <div className="rounded-xl border border-border-subtle bg-surface p-8 text-center">
          <p className="text-sm font-medium text-primary">
            No plugins match "{searchQuery}"
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            Try switching tabs or clearing your search filter.
          </p>
        </div>
      )}

      {/* Manage MCP Server Modal */}
      {managingServer && draft && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-xs"
          role="dialog"
          aria-modal="true"
          aria-label={`Manage ${managingServer.label}`}
        >
          <div className="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-border-strong bg-surface shadow-2xl">
            {/* Modal Header */}
            <div className="flex items-center justify-between border-b border-border-subtle px-5 py-4">
              <div>
                <div className="flex items-center gap-2">
                  <h3 className="text-base font-semibold text-primary">
                    Manage {managingServer.label}
                  </h3>
                  <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 font-mono text-[11px] text-muted">
                    {managingServer.id}
                  </span>
                </div>
                <p className="mt-0.5 text-xs text-secondary">
                  Configure transport, environment interpolation, and per-tool
                  governed autonomy policies.
                </p>
              </div>
              <button
                type="button"
                onClick={() => {
                  setManagingServer(null);
                  setDraft(null);
                }}
                className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
                aria-label="Close"
              >
                <X className="h-4 w-4" strokeWidth={1.75} />
              </button>
            </div>

            {/* Modal Body */}
            <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                  <div>
                    <div className="text-[13px] font-medium text-primary">
                      Enabled
                    </div>
                    <div className="text-[11px] text-muted">
                      Allow agents to access this server
                    </div>
                  </div>
                  <ToggleSwitch
                    checked={draft.enabled}
                    onChange={(enabled) => setDraft({ ...draft, enabled })}
                  />
                </div>

                <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                  <div>
                    <div className="text-[13px] font-medium text-primary">
                      Synthetic / Mock mode
                    </div>
                    <div className="text-[11px] text-muted">
                      Offline fixtures without live credentials
                    </div>
                  </div>
                  <ToggleSwitch
                    checked={draft.synthetic}
                    onChange={(synthetic) => setDraft({ ...draft, synthetic })}
                  />
                </div>
              </div>

              {/* Stdio Command & Args */}
              <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                  Stdio Transport
                </div>
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Command
                    </label>
                    <input
                      type="text"
                      value={draft.command}
                      onChange={(e) =>
                        setDraft({ ...draft, command: e.target.value })
                      }
                      placeholder="e.g. npx or /usr/local/bin/gmail-mcp"
                      className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Arguments
                    </label>
                    <input
                      type="text"
                      value={draft.argsText}
                      onChange={(e) =>
                        setDraft({ ...draft, argsText: e.target.value })
                      }
                      placeholder="e.g. -y @modelcontextprotocol/server-gmail"
                      className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                    />
                  </div>
                </div>

                {/* Environment variables */}
                <div className="pt-1">
                  <div className="flex items-center justify-between">
                    <label className="text-xs font-medium text-secondary">
                      Environment Variables{" "}
                      <span className="font-mono text-[11px] text-muted">
                        (supports {"{env:VAR_NAME}"})
                      </span>
                    </label>
                    <button
                      type="button"
                      onClick={() =>
                        setDraft({
                          ...draft,
                          envRows: [...draft.envRows, { key: "", value: "" }],
                        })
                      }
                      className="inline-flex items-center gap-1 rounded-md border border-border-subtle bg-surface px-2 py-1 text-[11px] font-medium text-secondary hover:border-border-strong hover:text-primary"
                    >
                      <Plus className="h-3 w-3" strokeWidth={1.75} />
                      Add variable
                    </button>
                  </div>

                  {draft.envRows.length === 0 ? (
                    <p className="mt-1.5 text-xs text-muted">
                      No custom environment variables configured.
                    </p>
                  ) : (
                    <div className="mt-2 space-y-2">
                      {draft.envRows.map((row, idx) => (
                        <div key={idx} className="flex items-center gap-2">
                          <input
                            type="text"
                            value={row.key}
                            onChange={(e) => {
                              const next = [...draft.envRows];
                              next[idx] = { ...row, key: e.target.value };
                              setDraft({ ...draft, envRows: next });
                            }}
                            placeholder="ENV_KEY"
                            className="w-44 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                          />
                          <input
                            type="text"
                            value={row.value}
                            onChange={(e) => {
                              const next = [...draft.envRows];
                              next[idx] = { ...row, value: e.target.value };
                              setDraft({ ...draft, envRows: next });
                            }}
                            placeholder="{env:MY_SECRET}"
                            className="flex-1 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                          />
                          <button
                            type="button"
                            onClick={() => {
                              const next = draft.envRows.filter(
                                (_, i) => i !== idx,
                              );
                              setDraft({ ...draft, envRows: next });
                            }}
                            className="rounded-lg p-1.5 text-muted hover:bg-danger-bg hover:text-danger"
                            aria-label="Remove variable"
                          >
                            <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              {/* Per-Tool Permissions */}
              <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                      Tool Permissions
                    </div>
                    <p className="mt-0.5 text-xs text-secondary">
                      Controls whether each MCP tool executes automatically,
                      pauses in Approvals, or is blocked.
                    </p>
                  </div>
                  <div className="flex items-center gap-2 text-xs">
                    <span className="text-muted">Default:</span>
                    <select
                      value={draft.defaultPermission}
                      onChange={(e) =>
                        setDraft({
                          ...draft,
                          defaultPermission: e.target.value as ToolPermission,
                        })
                      }
                      className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-xs text-primary focus:border-border-strong focus:outline-none"
                    >
                      <option value="allow">Allow</option>
                      <option value="ask">Ask</option>
                      <option value="deny">Deny</option>
                    </select>
                  </div>
                </div>

                {loadingTools ? (
                  <p className="text-xs text-secondary">
                    Discovering MCP tools…
                  </p>
                ) : (
                  <>
                    {toolsError && (
                      <div className="rounded-lg border border-amber/30 bg-amber-bg px-3 py-2 font-mono text-[11px] text-amber">
                        Could not query live tools ({toolsError}). Showing saved
                        permission overrides.
                      </div>
                    )}
                    <div className="divide-y divide-border-subtle overflow-hidden rounded-lg border border-border-subtle bg-surface">
                      {modalTools.length === 0 ? (
                        <div className="px-3 py-3 text-xs text-muted">
                          No tools discovered yet. Save configuration and run
                          Test connection.
                        </div>
                      ) : (
                        modalTools.map((tool) => {
                          const current =
                            draft.permissions[tool.name] ??
                            draft.defaultPermission;
                          return (
                            <div
                              key={tool.name}
                              className="flex flex-wrap items-center justify-between gap-3 px-3 py-2.5"
                            >
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-2">
                                  <span className="font-mono text-xs font-medium text-primary">
                                    {tool.name}
                                  </span>
                                  <PolicyBadge
                                    policy={permissionToPolicy(current)}
                                  />
                                </div>
                                {tool.description && (
                                  <p className="mt-0.5 text-[11px] text-secondary">
                                    {tool.description}
                                  </p>
                                )}
                              </div>

                              <div className="inline-flex rounded-lg border border-border-subtle bg-canvas p-0.5">
                                {(["allow", "ask", "deny"] as const).map(
                                  (perm) => {
                                    const selected = current === perm;
                                    const activeClass =
                                      perm === "allow"
                                        ? "bg-mint-bg text-mint"
                                        : perm === "ask"
                                          ? "bg-amber-bg text-amber"
                                          : "bg-danger-bg text-danger";
                                    return (
                                      <button
                                        key={perm}
                                        type="button"
                                        onClick={() =>
                                          setDraft({
                                            ...draft,
                                            permissions: {
                                              ...draft.permissions,
                                              [tool.name]: perm,
                                            },
                                          })
                                        }
                                        className={`rounded-md px-2.5 py-1 text-[11px] font-medium capitalize transition-colors ${
                                          selected
                                            ? activeClass
                                            : "text-muted hover:text-primary"
                                        }`}
                                      >
                                        {perm}
                                      </button>
                                    );
                                  },
                                )}
                              </div>
                            </div>
                          );
                        })
                      )}
                    </div>
                  </>
                )}
              </div>

              {saveMessage && (
                <div
                  className={`rounded-lg border px-3 py-2 font-mono text-xs ${
                    saveMessage.startsWith("Error")
                      ? "border-danger/30 bg-danger-bg text-danger"
                      : "border-mint/30 bg-mint-bg text-mint"
                  }`}
                >
                  {saveMessage}
                </div>
              )}
            </div>

            {/* Modal Footer */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border-subtle px-5 py-3.5">
              <button
                type="button"
                onClick={() => void handleTestConnection(managingServer.id)}
                disabled={testingId === managingServer.id}
                className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
              >
                <Activity
                  className="h-3.5 w-3.5 text-mint"
                  strokeWidth={1.75}
                />
                {testingId === managingServer.id
                  ? "Testing…"
                  : "Test connection"}
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setManagingServer(null);
                    setDraft(null);
                  }}
                  className="rounded-lg border border-border-subtle bg-canvas px-3.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                >
                  Close
                </button>
                <button
                  type="button"
                  onClick={() => void handleSaveDraft()}
                  disabled={saving}
                  className="rounded-lg bg-mint px-4 py-1.5 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  {saving ? "Saving…" : "Save changes"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
