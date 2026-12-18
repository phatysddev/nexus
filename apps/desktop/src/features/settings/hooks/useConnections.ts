import { useCallback, useEffect, useState } from "react";
import { type McpConnectionTestResult, type McpServerSummary, type McpTool } from "../../../types";
import { isTauriRuntime, listMcpServers, testMcpConnection } from "../api";
import { OFFLINE_FALLBACK_SERVERS, type ManageDraft, type PluginTab } from "../plugins";

export function useConnections() {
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

  return {
    inTauri, setServers, servers, loading,
    loadError, activeTab, setActiveTab, searchQuery,
    setSearchQuery, testingId, testResults, setManagingServer,
    managingServer, setDraft, draft, setModalTools,
    modalTools, setLoadingTools, loadingTools, setToolsError,
    toolsError, setSaving, saving, setSaveMessage,
    saveMessage, refreshServers, handleTestConnection,
  };
}
