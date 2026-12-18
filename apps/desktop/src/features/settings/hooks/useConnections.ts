import { useCallback, useEffect, useState } from "react";
import {
  type GoogleAuthStatus,
  type McpConnectionTestResult,
  type McpServerSummary,
  type McpTool,
} from "../../../types";
import {
  getGoogleAuthStatus,
  isTauriRuntime,
  listMcpServers,
  subscribe,
  testMcpConnection,
} from "../api";
import {
  EMPTY_GOOGLE_AUTH_STATUS,
  OFFLINE_FALLBACK_SERVERS,
  type ManageDraft,
  type PluginTab,
} from "../plugins";

export function useConnections() {
  const inTauri = isTauriRuntime();
  const [servers, setServers] = useState<McpServerSummary[]>(
    inTauri ? [] : OFFLINE_FALLBACK_SERVERS,
  );
  const [googleAuth, setGoogleAuth] = useState<GoogleAuthStatus>(
    EMPTY_GOOGLE_AUTH_STATUS,
  );
  const [loading, setLoading] = useState(inTauri);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [activeTab, setActiveTab] = useState<PluginTab>("all");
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
      setGoogleAuth(EMPTY_GOOGLE_AUTH_STATUS);
      setLoading(false);
      return;
    }
    setLoading(true);
    setLoadError(null);
    try {
      const [list, authStatus] = await Promise.all([
        listMcpServers(),
        getGoogleAuthStatus().catch(() => EMPTY_GOOGLE_AUTH_STATUS),
      ]);
      setServers(list);
      setGoogleAuth(authStatus);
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
        setOauthMessage(
          payload.status.accountEmail
            ? `Connected as ${payload.status.accountEmail}.`
            : "Google Workspace disconnected.",
        );
      } else {
        setOauthMessage(
          `Error: ${payload.error ?? "Google OAuth flow did not complete."}`,
        );
      }
      void refreshServers();
    });
  }, [inTauri, refreshServers]);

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

  return {
    inTauri, setServers, servers, googleAuth, setGoogleAuth, loading,
    loadError, activeTab, setActiveTab, searchQuery,
    setSearchQuery, testingId, switchingModeId, setSwitchingModeId,
    testResults, googleModalOpen, setGoogleModalOpen, oauthPending,
    setOauthPending, oauthMessage, setOauthMessage, setManagingServer,
    managingServer, setDraft, draft, setModalTools,
    modalTools, setLoadingTools, loadingTools, setToolsError,
    toolsError, setSaving, saving, setSaveMessage,
    saveMessage, refreshServers, handleTestConnection,
  };
}
