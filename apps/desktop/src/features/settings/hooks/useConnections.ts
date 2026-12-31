import { useCallback, useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import {
  type BuiltinToolsSettings,
  type GoogleAuthStatus,
  type McpConnectionTestResult,
  type McpServerSummary,
  type McpTool,
  type ToolPermission,
} from "../../../types";
import {
  getBuiltinToolsSettings,
  getGoogleAuthStatus,
  isTauriRuntime,
  listMcpServers,
  subscribe,
  testMcpConnection,
  updateBuiltinToolsSettings,
} from "../api";
import {
  EMPTY_GOOGLE_AUTH_STATUS,
  OFFLINE_FALLBACK_SERVERS,
  type DirectoryTab,
  type ManageDraft,
  type PluginStatusFilter,
} from "../plugins";

export function useConnections() {
  const inTauri = isTauriRuntime();
  const toast = useToast();
  const [servers, setServers] = useState<McpServerSummary[]>(
    inTauri ? [] : OFFLINE_FALLBACK_SERVERS,
  );
  const [googleAuth, setGoogleAuth] = useState<GoogleAuthStatus>(
    EMPTY_GOOGLE_AUTH_STATUS,
  );
  const [builtinTools, setBuiltinTools] = useState<BuiltinToolsSettings | null>(null);
  const builtinRef = useRef<BuiltinToolsSettings | null>(null);
  const builtinRevRef = useRef(0);
  const builtinQueueRef = useRef<Promise<void>>(Promise.resolve());
  const [localBuiltinsEnabled, setLocalBuiltinsEnabled] = useState(true);
  const [savingBuiltins, setSavingBuiltins] = useState(false);
  const [loading, setLoading] = useState(inTauri);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [directoryTab, setDirectoryTab] = useState<DirectoryTab>("plugins");
  const [statusFilter, setStatusFilter] = useState<PluginStatusFilter>("all");
  const [searchQuery, setSearchQuery] = useState("");

  const [testingId, setTestingId] = useState<string | null>(null);
  const [switchingModeId, setSwitchingModeId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<
    Record<string, McpConnectionTestResult>
  >({});

  // Google OAuth modal state
  const [googleModalOpen, setGoogleModalOpen] = useState(false);
  const [oauthPending, setOauthPending] = useState(false);
  const [oauthMessage, setOauthMessage] = useState<string | null>(null);

  // Manage / Create drawer state
  const [creatingServer, setCreatingServer] = useState(false);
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
      setGoogleAuth(EMPTY_GOOGLE_AUTH_STATUS);
      setLoading(false);
      return;
    }
    setLoading(true);
    setLoadError(null);
    try {
      const [list, authStatus, builtins] = await Promise.all([
        listMcpServers(),
        getGoogleAuthStatus().catch(() => EMPTY_GOOGLE_AUTH_STATUS),
        getBuiltinToolsSettings().catch(() => null),
      ]);
      setServers(list);
      setGoogleAuth(authStatus);
      if (builtinRevRef.current === 0) {
        builtinRef.current = builtins;
        setBuiltinTools(builtins);
      }
    } catch (err) {
      setLoadError(String(err));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void refreshServers();
  }, [refreshServers]);

  useEffect(() => {
    if (!inTauri) return;
    return subscribe("mcp:oauth_completed", (payload) => {
      setOauthPending(false);
      setGoogleAuth(payload.status);
      if (payload.ok) {
        setOauthMessage(null);
        if (payload.status.accountEmail) {
          toast.success(`Connected Google Workspace (${payload.status.accountEmail}).`);
        }
      } else {
        setOauthMessage(
          `Error: ${payload.error ?? "Google OAuth flow did not complete."}`,
        );
      }
      void refreshServers();
    });
  }, [inTauri, refreshServers, toast]);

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
      if (res.mode === "live_native") {
        const authStatus = await getGoogleAuthStatus().catch(() => null);
        if (authStatus) setGoogleAuth(authStatus);
      }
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

  function handleToggleBuiltinTools(enableBuiltinTools: boolean) {
    setLocalBuiltinsEnabled(enableBuiltinTools);
    const prev = builtinRef.current;
    if (prev) {
      const next: BuiltinToolsSettings = { ...prev, enableBuiltinTools };
      builtinRef.current = next;
      setBuiltinTools(next);
    }
    if (!inTauri) return;

    const rev = ++builtinRevRef.current;
    builtinQueueRef.current = builtinQueueRef.current.then(async () => {
      try {
        const updated = await updateBuiltinToolsSettings({ enableBuiltinTools });
        if (rev === builtinRevRef.current) {
          builtinRef.current = updated;
          setBuiltinTools(updated);
          toast.success(
            enableBuiltinTools ? "Built-in chat tools enabled" : "Built-in chat tools disabled",
          );
        }
      } catch (err) {
        if (rev === builtinRevRef.current && prev) {
          builtinRef.current = prev;
          setBuiltinTools(prev);
          setLocalBuiltinsEnabled(prev.enableBuiltinTools);
        }
        toast.error(String(err));
      }
    });
  }

  async function handleSetBuiltinToolPolicy(name: string, permission: ToolPermission) {
    if (!inTauri) return;
    setSavingBuiltins(true);
    try {
      const updated = await updateBuiltinToolsSettings({ policies: { [name]: permission } });
      builtinRef.current = updated;
      setBuiltinTools(updated);
    } catch (err) {
      toast.error(String(err));
    } finally {
      setSavingBuiltins(false);
    }
  }

  return {
    inTauri, setServers, servers, googleAuth, setGoogleAuth, loading,
    builtinTools, localBuiltinsEnabled, savingBuiltins, handleToggleBuiltinTools, handleSetBuiltinToolPolicy,
    loadError, directoryTab, setDirectoryTab, statusFilter, setStatusFilter, searchQuery,
    setSearchQuery, testingId, switchingModeId, setSwitchingModeId,
    testResults, googleModalOpen, setGoogleModalOpen, oauthPending,
    setOauthPending, oauthMessage, setOauthMessage,
    creatingServer, setCreatingServer, setManagingServer,
    managingServer, setDraft, draft, setModalTools,
    modalTools, setLoadingTools, loadingTools, setToolsError,
    toolsError, setSaving, saving, setSaveMessage,
    saveMessage, refreshServers, handleTestConnection,
  };
}
